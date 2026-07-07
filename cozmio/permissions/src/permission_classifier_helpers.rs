//! Permission classifier helpers: denial tracking, message builders, and
//! fast-path checks for the interactive permission pipeline.
//!
//! Split from `permission_interactive.rs` to keep file sizes manageable.

use super::permission_interactive::PermissionTool;
use super::permission_setup_modes::ToolPermissionContext;
use super::permission_types::{DenialTrackingState, PermissionDecision};

// ---------------------------------------------------------------------------
// Denial tracking helpers
// ---------------------------------------------------------------------------

/// Handle the case where the denial limit has been exceeded.
///
/// Returns a deny decision if the limit is exceeded and the context is
/// headless (should_avoid_permission_prompts), or None if the limit
/// has not been exceeded.
pub fn handle_denial_limit_exceeded(
    denial_state: &DenialTrackingState,
    context_msg: &str,
    tool_name: &str,
    should_avoid_permission_prompts: bool,
) -> Option<PermissionDecision> {
    if denial_state.should_fallback_to_prompting() {
        if should_avoid_permission_prompts {
            return Some(PermissionDecision::Deny(
                super::permission_types::PermissionDenyDecision {
                    message: format!(
                        "Agent aborted: too many classifier denials for {} ({})",
                        tool_name, context_msg
                    ),
                    decision_reason: super::permission_types::PermissionDecisionReason::AsyncAgent {
                        reason: format!(
                            "Denial limit exceeded (consecutive: {}, total: {}) and permission prompts are not available",
                            denial_state.consecutive_denials, denial_state.total_denials
                        ),
                    },
                    tool_use_id: None,
                },
            ));
        }
    }
    None
}

/// Persist denial state by updating the denial slot.
///
/// In the TypeScript reference this updates `context.localDenialTracking`.
/// In this Rust port, we update the mutable slot in place.
pub fn persist_denial_state(
    denial_slot: &mut Option<DenialTrackingState>,
    new_state: DenialTrackingState,
) {
    *denial_slot = Some(new_state);
}

// ---------------------------------------------------------------------------
// Message builders
// ---------------------------------------------------------------------------

/// Build a rejection message for auto-reject (headless agent) scenarios.
pub fn auto_reject_message(tool_name: &str) -> String {
    format!(
        "Permission to use {} was denied automatically (permission prompts are not available in this context)",
        tool_name
    )
}

/// Build a rejection message for dontAsk mode.
pub fn dont_ask_reject_message(tool_name: &str) -> String {
    format!(
        "Permission to use {} was denied (dontAsk mode does not allow permission prompts)",
        tool_name
    )
}

/// Build a message for when the classifier is unavailable.
pub fn build_classifier_unavailable_message(tool_name: &str, model: &str) -> String {
    format!(
        "Auto mode classifier is unavailable for {} (model: {}); falling back to permission prompt",
        tool_name, model
    )
}

/// Build a rejection message from the YOLO classifier.
pub fn build_yolo_rejection_message(reason: &str) -> String {
    format!("Action blocked by auto mode classifier: {}", reason)
}

// ---------------------------------------------------------------------------
// AcceptEdits fast-path
// ---------------------------------------------------------------------------

/// Try the acceptEdits fast-path: check whether the action would be allowed
/// under acceptEdits mode, avoiding an expensive classifier call.
///
/// Returns Some(PermissionDecision) if the fast-path produces a result,
/// or None if the classifier should be invoked.
pub async fn try_accept_edits_fast_path(
    _tool: &dyn PermissionTool,
    _input: &serde_json::Value,
    _context: &ToolPermissionContext,
    _denial_state: &DenialTrackingState,
    _denial_state_slot: &mut Option<DenialTrackingState>,
) -> Option<PermissionDecision> {
    // TODO: implement acceptEdits fast-path logic
    // For now, always fall through to the classifier
    None
}
