//! ReactorContext refactor (RP-4) — bundle the 14-parameter `run_react` into
//! structured types.
//!
//! Three categories:
//! - `ReactorContext`: the full execution context (immutable deps + mutable
//!   state + config). Passed by `&mut` into `run_react`.
//! - `ReactorConfig`: immutable loop configuration (max turns, timeout, model,
//!   permission mode). Extracted from `ReactorContext` at loop start.
//! - `LoopState`: mutable state carried across loop iterations (messages,
//!   turn count, continuation flag, last tool result).
//!
//! Also defines `ContextModifier` and the updated `ToolResult` with an optional
//! `context_modifier` field so tools can request mid-loop context changes
//! (compact, model switch, permission grant) without the reactor needing to
//! inspect tool output strings.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// ContextModifier — mid-loop context change requested by a tool
// ---------------------------------------------------------------------------

/// A tool can request a context change mid-loop. The reactor applies these
/// after the tool result is injected into the message list.
///
/// This is a *request*, not a command — the reactor may ignore it if the
/// change is not applicable (e.g. switching to a model that doesn't exist).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ContextModifier {
    /// Compact the conversation context, replacing older messages with a
    /// summary. The summary text is provided by the tool (typically a
    /// compaction tool that has already computed it).
    CompactContext { summary: String },
    /// Switch the model for subsequent turns. The reactor should validate
    /// the model name against available providers before applying.
    SwitchModel { model: String },
    /// Add a permission rule for the remainder of this session. The rule
    /// string follows the existing permission rule format.
    AddPermission { rule: String },
}

// ---------------------------------------------------------------------------
// ToolResult — updated with context_modifier
// ---------------------------------------------------------------------------

/// Result from a tool execution, now with an optional `context_modifier`.
///
/// The `output` and `is_error` fields are the same as before. The
/// `context_modifier` field is `None` for the vast majority of tool calls;
/// only tools that explicitly request a context change set it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolResult {
    /// The tool's output (JSON-serialized body or error text).
    pub output: String,
    /// Whether the tool execution resulted in an error.
    pub is_error: bool,
    /// Optional mid-loop context change requested by the tool.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_modifier: Option<ContextModifier>,
}

impl ToolResult {
    /// Create a successful tool result with no context modifier.
    pub fn ok(output: String) -> Self {
        Self {
            output,
            is_error: false,
            context_modifier: None,
        }
    }

    /// Create an error tool result.
    pub fn err(output: String) -> Self {
        Self {
            output,
            is_error: true,
            context_modifier: None,
        }
    }

    /// Create a successful tool result with a context modifier.
    pub fn ok_with_modifier(output: String, modifier: ContextModifier) -> Self {
        Self {
            output,
            is_error: false,
            context_modifier: Some(modifier),
        }
    }
}

// ---------------------------------------------------------------------------
// ReactorConfig — immutable loop configuration (snapshot at entry)
// ---------------------------------------------------------------------------

/// Immutable configuration for the reactor loop, captured at entry.
///
/// These values are extracted from `ReactorContext` once at loop start and
/// never mutated. They control loop termination and session identity.
#[derive(Debug, Clone)]
pub struct ReactorConfig {
    /// Unique session identifier.
    pub session_id: String,
    /// Gate flags (permission gates, stop hooks, etc.).
    pub gates: GateConfig,
}

/// Gate configuration for the reactor loop.
#[derive(Debug, Clone, Default)]
pub struct GateConfig {
    /// Whether stop hooks are enabled.
    pub stop_hooks_enabled: bool,
    /// Permission mode (e.g. "auto", "ask", "bypass").
    pub permission_mode: String,
}

impl Default for ReactorConfig {
    fn default() -> Self {
        Self {
            session_id: String::new(),
            gates: GateConfig::default(),
        }
    }
}

// ---------------------------------------------------------------------------
// LoopState — mutable state carried across loop iterations
// ---------------------------------------------------------------------------

/// Mutable state carried across reactor loop iterations.
///
/// This is the "scratchpad" that the reactor mutates as it processes each
/// turn: appending messages, incrementing the turn counter, and tracking
/// compaction state.
#[derive(Debug)]
pub struct LoopState {
    /// Conversation messages (system + user + assistant + tool results).
    pub messages: Vec<crate::provider::ChatMessage>,
    /// Current turn count (incremented after each tool-use turn).
    pub turn_count: u32,
    /// Tracking state for auto-compaction.
    pub auto_compact_tracking: AutoCompactTracking,
    /// Recovery count for max_output_tokens exceeded.
    pub max_output_tokens_recovery_count: u32,
    /// Whether reactive compact has been attempted for this turn.
    pub has_attempted_reactive_compact: bool,
    /// Summary of pending tool use (for compaction).
    pub pending_tool_use_summary: Option<String>,
    /// Whether a stop hook is currently active.
    pub stop_hook_active: bool,
    /// Context patch requested by a typed tool result and carried into the
    /// next loop iteration.
    pub pending_context_patch: Option<cozmio_tools::ContextPatch>,
}

/// Tracking state for auto-compaction decisions.
#[derive(Debug, Clone, Default)]
pub struct AutoCompactTracking {
    /// Token count at last compaction check.
    pub last_check_tokens: u64,
    /// Number of compactions performed.
    pub compact_count: u32,
}

impl LoopState {
    /// Create initial loop state with the given message list.
    pub fn new(messages: Vec<crate::provider::ChatMessage>) -> Self {
        Self {
            messages,
            turn_count: 0,
            auto_compact_tracking: AutoCompactTracking::default(),
            max_output_tokens_recovery_count: 0,
            has_attempted_reactive_compact: false,
            pending_tool_use_summary: None,
            stop_hook_active: false,
            pending_context_patch: None,
        }
    }
}

// ---------------------------------------------------------------------------
// ReactorContext — the full execution context
// ---------------------------------------------------------------------------

/// The full execution context for the reactor loop.
///
/// Bundles all 14 parameters that were previously passed individually to
/// `run_react`. The reactor receives `&mut ReactorContext` and can:
/// - Read immutable deps through the reference fields
/// - Mutate `state` (messages, turn count, tracking)
/// - Read `config` for session identity
/// - Access cancellation flag
///
/// Construction is done via `ReactorContextBuilder` to avoid a 14-field
/// struct literal at every call site.
pub struct ReactorContext<'a> {
    // --- Mutable state ---
    /// Loop state (messages, turn count, tracking).
    pub state: LoopState,

    // --- Immutable dependencies (references) ---
    /// Tool client for executing HTTP tool calls.
    pub tool_client: &'a mut crate::tool_client::RecallToolClient,
    /// Model provider (Ollama, OpenAI-compatible, etc.).
    pub provider: &'a dyn crate::provider::ChatProvider,
    /// Progress sink for UI event streaming.
    pub progress: &'a dyn super::reactor::ProgressSink,

    // --- Writers (mutable references) ---
    /// Trace writer for JSONL diagnostic trace.
    pub trace: &'a mut crate::trace::TraceWriter,
    /// Model run trace writer (optional).
    pub model_run_trace: &'a mut Option<cozmio_context::model_trace::ModelRunTraceWriter>,

    // --- Paths ---
    /// Cache directory for screenshot frames and temporary files.
    pub cache_dir: PathBuf,
    /// Application data directory.
    pub data_dir: PathBuf,
    /// Shared tool invocation context for in-process tools and middleware.
    pub tool_context: cozmio_tools::ToolContext,

    // --- Identifiers ---
    /// Area identifier (e.g. "recall_agent", "curator").
    pub area: String,
    /// Run identifier for this specific query.
    pub run_id: String,
    /// Request identifier for structured events.
    pub request_id: String,
    /// Turn identifier for structured events.
    pub turn_id: String,

    // --- Loop control ---
    /// Configuration snapshot (session_id, gates).
    pub config: ReactorConfig,
    /// Cancellation flag (optional, checked at step boundaries).
    pub cancelled: Option<&'a AtomicBool>,
}

// ---------------------------------------------------------------------------
// ReactorContextBuilder — fluent construction
// ---------------------------------------------------------------------------

/// Builder for `ReactorContext`.
///
/// Required fields are set in the constructor; optional fields have defaults.
/// This avoids the 14-field struct literal at every call site.
pub struct ReactorContextBuilder<'a> {
    state: LoopState,
    tool_client: &'a mut crate::tool_client::RecallToolClient,
    provider: &'a dyn crate::provider::ChatProvider,
    progress: &'a dyn super::reactor::ProgressSink,
    trace: &'a mut crate::trace::TraceWriter,
    model_run_trace: &'a mut Option<cozmio_context::model_trace::ModelRunTraceWriter>,
    cache_dir: PathBuf,
    data_dir: PathBuf,
    tool_app_state: Option<Arc<cozmio_tools::AppState>>,
    tool_skill_lookup: Option<Arc<dyn cozmio_tools::SkillLookup>>,
    tool_skill_usage_recorder: Option<Arc<dyn cozmio_tools::SkillUsageRecorder>>,
    area: String,
    run_id: String,
    request_id: String,
    turn_id: String,
    session_id: String,
    cancelled: Option<&'a AtomicBool>,
    gates: GateConfig,
}

impl<'a> ReactorContextBuilder<'a> {
    /// Create a builder with all required fields.
    pub fn new(
        messages: Vec<crate::provider::ChatMessage>,
        tool_client: &'a mut crate::tool_client::RecallToolClient,
        provider: &'a dyn crate::provider::ChatProvider,
        trace: &'a mut crate::trace::TraceWriter,
        cache_dir: PathBuf,
        progress: &'a dyn super::reactor::ProgressSink,
        model_run_trace: &'a mut Option<cozmio_context::model_trace::ModelRunTraceWriter>,
        area: String,
        run_id: String,
        session_id: String,
        request_id: String,
        turn_id: String,
        data_dir: PathBuf,
    ) -> Self {
        Self {
            state: LoopState::new(messages),
            tool_client,
            provider,
            progress,
            trace,
            model_run_trace,
            cache_dir,
            data_dir,
            area,
            run_id,
            request_id,
            turn_id,
            session_id,
            cancelled: None,
            gates: GateConfig::default(),
            tool_app_state: None,
            tool_skill_lookup: None,
            tool_skill_usage_recorder: None,
        }
    }

    pub fn cancelled(mut self, v: &'a AtomicBool) -> Self {
        self.cancelled = Some(v);
        self
    }

    pub fn gates(mut self, v: GateConfig) -> Self {
        self.gates = v;
        self
    }

    pub fn tool_app_state(mut self, v: Arc<cozmio_tools::AppState>) -> Self {
        self.tool_app_state = Some(v);
        self
    }

    pub fn tool_skill_lookup(mut self, v: Arc<dyn cozmio_tools::SkillLookup>) -> Self {
        self.tool_skill_lookup = Some(v);
        self
    }

    pub fn tool_skill_usage_recorder(
        mut self,
        v: Arc<dyn cozmio_tools::SkillUsageRecorder>,
    ) -> Self {
        self.tool_skill_usage_recorder = Some(v);
        self
    }

    pub fn build(self) -> ReactorContext<'a> {
        let mut tool_context = cozmio_tools::ToolContext::from_data_dir(self.data_dir.clone());
        tool_context.session_id = Some(self.session_id.clone());
        tool_context.run_id = Some(self.run_id.clone());
        tool_context.cwd = std::env::current_dir().ok();
        tool_context.app_state = self.tool_app_state;
        tool_context.skill_lookup = self.tool_skill_lookup;
        tool_context.skill_usage_recorder = self.tool_skill_usage_recorder;
        ReactorContext {
            state: self.state,
            tool_client: self.tool_client,
            provider: self.provider,
            progress: self.progress,
            trace: self.trace,
            model_run_trace: self.model_run_trace,
            cache_dir: self.cache_dir,
            data_dir: self.data_dir,
            tool_context,
            area: self.area,
            run_id: self.run_id,
            request_id: self.request_id,
            turn_id: self.turn_id,
            config: ReactorConfig {
                session_id: self.session_id,
                gates: self.gates,
            },
            cancelled: self.cancelled,
        }
    }
}
