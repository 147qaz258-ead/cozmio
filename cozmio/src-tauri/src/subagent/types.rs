//! Subagent types — mechanical facts for subagent lifecycle.
//!
//! No business semantic fields. Only verifiable mechanical facts:
//! agent id, parent session id, directive text, tool allowlist,
//! cwd, max turns, timestamps, event kinds.

use serde::{Deserialize, Serialize};

/// Configuration for spawning a subagent.
///
/// All fields are mechanical — no semantic intent, no task classification.
/// The model decides *why* to spawn; this struct only carries *what*.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubagentConfig {
    /// Unique agent id (ULID or similar).
    pub agent_id: String,
    /// Parent session id for transcript path derivation.
    pub parent_session_id: String,
    /// The directive text (what the subagent should do).
    pub directive: String,
    /// Which tools the subagent may use (subset of ALLOWED_TOOLS).
    pub allowed_tools: Vec<String>,
    /// Working directory root for the subagent.
    pub cwd: String,
    /// Maximum number of ReAct steps before forced stop.
    pub max_turns: u32,
}

/// A single event in a subagent's transcript.
///
/// Appended to `agents/subagents/<parent-session-id>/agent-<agent-id>.jsonl`.
/// Each variant is a mechanical fact about what happened — not a semantic
/// interpretation.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SubagentEvent {
    /// The directive was received.
    Directive {
        ts_ms: i64,
        text: String,
        allowed_tools: Vec<String>,
        max_turns: u32,
    },
    /// The model produced content.
    AssistantMessage {
        ts_ms: i64,
        step: u32,
        content: String,
    },
    /// The model requested a tool call.
    ToolCall {
        ts_ms: i64,
        step: u32,
        tool_name: String,
        arguments: serde_json::Value,
    },
    /// A tool returned a result.
    ToolResult {
        ts_ms: i64,
        step: u32,
        tool_name: String,
        ok: bool,
        duration_ms: u32,
        error: Option<String>,
    },
    /// An error occurred.
    Error {
        ts_ms: i64,
        step: u32,
        message: String,
    },
    /// The subagent completed with a final text.
    FinalResult {
        ts_ms: i64,
        steps_used: u32,
        final_text: String,
        output_path: Option<String>,
    },
}

/// The result returned to the parent agent after subagent completion.
///
/// Only mechanical facts: the final text, an optional output file path,
/// and how many steps were used. No semantic classification.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubagentResult {
    pub agent_id: String,
    pub final_text: String,
    pub output_path: Option<String>,
    pub steps_used: u32,
    pub success: bool,
    pub error: Option<String>,
}
