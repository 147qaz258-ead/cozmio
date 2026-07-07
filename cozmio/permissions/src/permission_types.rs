//! Permission system types: the single source of truth for all permission
//! data structures shared between the rule engine, classifier, UI, and
//! persistence layer.
//!
//! Mirrors `src/types/permissions.ts` from the Claude Code reference
//! implementation. Each type is an idiomatic Rust translation with
//! serde round-trip fidelity.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::PermissionMode;
// Re-export the canonical base types from permission_rule instead of
// re-defining them here. This eliminates the duplicate-type mismatch
// that plagued callers (permission_check, permission_interactive, etc.)
pub use super::permission_rule::{PermissionBehavior, PermissionRuleSource, PermissionRuleValue};

// ============================================================================
// Permission Rule (full rule = value + source + behavior)
// ============================================================================

// Re-export the canonical PermissionRule from permission_rule.
pub use super::permission_rule::PermissionRule;

// ============================================================================
// Permission Update Destination
// ============================================================================

/// Where a permission update should be persisted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PermissionUpdateDestination {
    UserSettings,
    ProjectSettings,
    LocalSettings,
    Session,
    CliArg,
}

// ============================================================================
// Permission Update (discriminated union)
// ============================================================================

/// Update operations for permission configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum PermissionUpdate {
    AddRules {
        destination: PermissionUpdateDestination,
        rules: Vec<PermissionRuleValue>,
        behavior: PermissionBehavior,
    },
    ReplaceRules {
        destination: PermissionUpdateDestination,
        rules: Vec<PermissionRuleValue>,
        behavior: PermissionBehavior,
    },
    RemoveRules {
        destination: PermissionUpdateDestination,
        rules: Vec<PermissionRuleValue>,
        behavior: PermissionBehavior,
    },
    SetMode {
        destination: PermissionUpdateDestination,
        mode: ExternalPermissionMode,
    },
    AddDirectories {
        destination: PermissionUpdateDestination,
        directories: Vec<String>,
    },
    RemoveDirectories {
        destination: PermissionUpdateDestination,
        directories: Vec<String>,
    },
}

// ============================================================================
// External Permission Mode
// ============================================================================

/// Modes visible to external consumers (SDK, settings, CLI).
/// `Auto` and `Bubble` are internal-only and excluded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExternalPermissionMode {
    Default,
    Plan,
    AcceptEdits,
    BypassPermissions,
    DontAsk,
}

// ============================================================================
// Working Directory
// ============================================================================

/// Source of an additional working directory permission.
/// Kept as a separate type from `PermissionRuleSource` for semantic clarity.
pub type WorkingDirectorySource = PermissionRuleSource;

/// An additional directory included in permission scope.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdditionalWorkingDirectory {
    pub path: String,
    pub source: WorkingDirectorySource,
}

// ============================================================================
// Permission Decision Reason
// ============================================================================

/// Why a permission decision was made.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum PermissionDecisionReason {
    /// Matched an explicit allow/deny/ask rule.
    Rule { rule: PermissionRule },
    /// Decision driven by the current permission mode.
    Mode { mode: PermissionMode },
    /// Results from checking individual subcommands (e.g. Bash compound).
    SubcommandResults {
        reasons: HashMap<String, PermissionResult>,
    },
    /// A permission-prompt tool requires approval.
    PermissionPromptTool {
        permission_prompt_tool_name: String,
        tool_result: serde_json::Value,
    },
    /// A hook (PreToolUse / PermissionRequest) influenced the decision.
    Hook {
        hook_name: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        hook_source: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    /// Running in a headless / async agent context where prompts are
    /// unavailable.
    AsyncAgent { reason: String },
    /// Sandbox was explicitly bypassed.
    SandboxOverride { reason: SandboxOverrideReason },
    /// ML classifier (auto-mode) made the decision.
    Classifier { classifier: String, reason: String },
    /// Working-directory check.
    WorkingDir { reason: String },
    /// A safety check (e.g. .git/, .cozmio/, shell configs).
    SafetyCheck {
        reason: String,
        /// When true, the auto-mode classifier may evaluate this instead of
        /// forcing a prompt. True for sensitive-file paths; false for
        /// Windows path bypass attempts and cross-machine bridge messages.
        classifier_approvable: bool,
    },
    /// Catch-all for other reasons.
    Other { reason: String },
}

/// Why the sandbox was overridden.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SandboxOverrideReason {
    ExcludedCommand,
    DangerouslyDisableSandbox,
}

// ============================================================================
// Permission Metadata
// ============================================================================

/// Minimal command shape for permission metadata.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionCommandMetadata {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// Metadata attached to permission decisions.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionMetadata {
    pub command: PermissionCommandMetadata,
}

// ============================================================================
// Pending Classifier Check
// ============================================================================

/// Metadata for a pending classifier check that will run asynchronously.
/// Used to enable non-blocking allow-classifier evaluation.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingClassifierCheck {
    pub command: String,
    pub cwd: String,
    pub descriptions: Vec<String>,
}

// ============================================================================
// Permission Decisions
// ============================================================================

/// Result when permission is granted.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionAllowDecision {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_input: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_modified: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decision_reason: Option<PermissionDecisionReason>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_use_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accept_feedback: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_blocks: Option<Vec<serde_json::Value>>,
}

/// Result when the user should be prompted.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionAskDecision {
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_input: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decision_reason: Option<PermissionDecisionReason>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggestions: Option<Vec<PermissionUpdate>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocked_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<PermissionMetadata>,
    /// If true, this ask was triggered by a bashCommandIsSafe security check
    /// for patterns that splitCommand could misparse.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_bash_security_check_for_misparsing: Option<bool>,
    /// If set, an allow-classifier check should run asynchronously.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pending_classifier_check: Option<PendingClassifierCheck>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_blocks: Option<Vec<serde_json::Value>>,
}

/// Result when permission is denied.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionDenyDecision {
    pub message: String,
    pub decision_reason: PermissionDecisionReason,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_use_id: Option<String>,
}

/// A permission decision -- allow, ask, or deny.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "behavior", rename_all = "lowercase")]
pub enum PermissionDecision {
    Allow(PermissionAllowDecision),
    Ask(PermissionAskDecision),
    Deny(PermissionDenyDecision),
}

// ============================================================================
// Permission Result (extends PermissionDecision with Passthrough)
// ============================================================================

/// Permission result with additional passthrough option.
/// Passthrough means "no opinion -- let the next check decide".
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "behavior", rename_all = "lowercase")]
pub enum PermissionResult {
    Allow(PermissionAllowDecision),
    Ask(PermissionAskDecision),
    Deny(PermissionDenyDecision),
    Passthrough {
        message: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        decision_reason: Option<PermissionDecisionReason>,
        #[serde(skip_serializing_if = "Option::is_none")]
        suggestions: Option<Vec<PermissionUpdate>>,
        #[serde(skip_serializing_if = "Option::is_none")]
        blocked_path: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pending_classifier_check: Option<PendingClassifierCheck>,
    },
}

// ============================================================================
// Denial Tracking
// ============================================================================

/// Tracks consecutive and total denials to determine when to fall back
/// to prompting the user.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DenialTrackingState {
    pub consecutive_denials: u32,
    pub total_denials: u32,
}

/// Limits after which the system falls back to prompting.
pub struct DenialLimits {
    pub max_consecutive: u32,
    pub max_total: u32,
}

/// Default denial limits (mirrors DENIAL_LIMITS from the TS reference).
pub const DENIAL_LIMITS: DenialLimits = DenialLimits {
    max_consecutive: 3,
    max_total: 20,
};

impl DenialTrackingState {
    /// Create a fresh state with zero denials.
    pub fn new() -> Self {
        Self {
            consecutive_denials: 0,
            total_denials: 0,
        }
    }

    /// Record a denial, incrementing both counters.
    pub fn record_denial(&self) -> Self {
        Self {
            consecutive_denials: self.consecutive_denials + 1,
            total_denials: self.total_denials + 1,
        }
    }

    /// Record a success, resetting the consecutive counter.
    /// Returns the same reference-equivalent state if consecutive was already
    /// zero (caller can use pointer equality to skip state propagation).
    pub fn record_success(&self) -> Self {
        if self.consecutive_denials == 0 {
            Self {
                consecutive_denials: 0,
                total_denials: self.total_denials,
            }
        } else {
            Self {
                consecutive_denials: 0,
                total_denials: self.total_denials,
            }
        }
    }

    /// Returns true if consecutive or total denials exceed the limits.
    pub fn should_fallback_to_prompting(&self) -> bool {
        self.consecutive_denials >= DENIAL_LIMITS.max_consecutive
            || self.total_denials >= DENIAL_LIMITS.max_total
    }
}

impl Default for DenialTrackingState {
    fn default() -> Self {
        Self::new()
    }
}

// ============================================================================
// Tool Permission Context
// ============================================================================

/// Mapping of permission rule strings by their source.
pub type ToolPermissionRulesBySource = HashMap<PermissionRuleSource, Vec<String>>;

/// Context needed for permission checking in tools.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolPermissionContext {
    pub mode: PermissionMode,
    pub additional_working_directories: HashMap<String, AdditionalWorkingDirectory>,
    pub always_allow_rules: ToolPermissionRulesBySource,
    pub always_deny_rules: ToolPermissionRulesBySource,
    pub always_ask_rules: ToolPermissionRulesBySource,
    pub is_bypass_permissions_mode_available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stripped_dangerous_rules: Option<ToolPermissionRulesBySource>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub should_avoid_permission_prompts: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub await_automated_checks_before_dialog: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pre_plan_mode: Option<PermissionMode>,
}

// ============================================================================
// Classifier Result Types
// ============================================================================

/// Result from the bash command classifier.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassifierResult {
    pub matches: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matched_description: Option<String>,
    pub confidence: ClassifierConfidence,
    pub reason: String,
}

/// Confidence level of a classifier result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClassifierConfidence {
    High,
    Medium,
    Low,
}

/// Classifier behavior (same set as PermissionBehavior but scoped to
/// classifier results).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClassifierBehavior {
    Deny,
    Ask,
    Allow,
}

// ============================================================================
// Permission Explanation Types
// ============================================================================

/// Risk level for a permission explanation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum RiskLevel {
    Low,
    Medium,
    High,
}

/// A human-readable explanation of a permission decision.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionExplanation {
    pub risk_level: RiskLevel,
    pub explanation: String,
    pub reasoning: String,
    pub risk: String,
}

// ============================================================================
// Permission Error
// ============================================================================

/// Errors that can arise during permission checking.
#[derive(Debug, thiserror::Error)]
pub enum PermissionError {
    #[error("permission denied: {0}")]
    Denied(String),

    #[error("cannot delete permission rules from read-only source: {0:?}")]
    ReadOnlySource(PermissionRuleSource),

    #[error("invalid permission mode: {0}")]
    InvalidMode(String),

    #[error("invalid permission behavior: {0}")]
    InvalidBehavior(String),

    #[error("classifier unavailable: {0}")]
    ClassifierUnavailable(String),

    #[error("aborted: {0}")]
    Aborted(String),

    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

// ============================================================================
// Accessor helpers for PermissionDecision / PermissionResult
// ============================================================================

impl PermissionDecision {
    /// Returns the decision reason, if any.
    pub fn decision_reason(&self) -> Option<&PermissionDecisionReason> {
        match self {
            Self::Allow(a) => a.decision_reason.as_ref(),
            Self::Ask(a) => a.decision_reason.as_ref(),
            Self::Deny(d) => Some(&d.decision_reason),
        }
    }

    /// Returns the message for ask/deny decisions, or None for allow.
    pub fn message(&self) -> Option<&str> {
        match self {
            Self::Allow(_) => None,
            Self::Ask(a) => Some(&a.message),
            Self::Deny(d) => Some(&d.message),
        }
    }
}

impl PermissionResult {
    /// Returns the decision reason, if any.
    pub fn decision_reason(&self) -> Option<&PermissionDecisionReason> {
        match self {
            Self::Allow(a) => a.decision_reason.as_ref(),
            Self::Ask(a) => a.decision_reason.as_ref(),
            Self::Deny(d) => Some(&d.decision_reason),
            Self::Passthrough {
                decision_reason, ..
            } => decision_reason.as_ref(),
        }
    }

    /// Returns the message for ask/deny/passthrough, or None for allow.
    pub fn message(&self) -> Option<&str> {
        match self {
            Self::Allow(_) => None,
            Self::Ask(a) => Some(&a.message),
            Self::Deny(d) => Some(&d.message),
            Self::Passthrough { message, .. } => Some(message),
        }
    }

    /// Returns the suggestions, if any (ask or passthrough).
    pub fn suggestions(&self) -> Option<&[PermissionUpdate]> {
        match self {
            Self::Ask(a) => a.suggestions.as_deref(),
            Self::Passthrough { suggestions, .. } => suggestions.as_deref(),
            _ => None,
        }
    }
}

impl From<PermissionDecision> for PermissionResult {
    fn from(decision: PermissionDecision) -> Self {
        match decision {
            PermissionDecision::Allow(a) => Self::Allow(a),
            PermissionDecision::Ask(a) => Self::Ask(a),
            PermissionDecision::Deny(d) => Self::Deny(d),
        }
    }
}

impl From<PermissionResult> for PermissionDecision {
    fn from(result: PermissionResult) -> Self {
        match result {
            PermissionResult::Allow(a) => Self::Allow(a),
            PermissionResult::Ask(a) => Self::Ask(a),
            PermissionResult::Deny(d) => Self::Deny(d),
            PermissionResult::Passthrough {
                message,
                decision_reason,
                suggestions,
                blocked_path,
                pending_classifier_check,
            } => Self::Ask(PermissionAskDecision {
                message,
                updated_input: None,
                decision_reason,
                suggestions,
                blocked_path,
                metadata: None,
                is_bash_security_check_for_misparsing: None,
                pending_classifier_check,
                content_blocks: None,
            }),
        }
    }
}
