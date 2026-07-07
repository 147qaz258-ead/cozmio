//! Classifier execution and result handling for the auto-mode permission
//! pipeline.
//!
//! Contains `run_classifier` (invokes the YOLO classifier) and
//! `handle_classifier_result` (processes the classifier output, updating
//! denial state and applying iron-gate logic).

use super::permission_classifier_helpers::{
    build_classifier_unavailable_message, build_yolo_rejection_message,
    handle_denial_limit_exceeded, persist_denial_state,
};
use super::permission_interactive::{AbortError, ClassifierContext, IronGateFlag, PermissionTool};
use super::permission_setup_modes::ToolPermissionContext;
use super::permission_types::{
    DenialTrackingState, PermissionAllowDecision, PermissionAskDecision, PermissionDecision,
    PermissionDecisionReason, PermissionDenyDecision,
};
use super::yolo_classifier::{
    classify_yolo_action, TranscriptBlock, TranscriptEntry, TranscriptRole, YoloClassifierResult,
};

// ---------------------------------------------------------------------------
// Classifier execution
// ---------------------------------------------------------------------------

/// Run the YOLO classifier and return the raw result.
pub(super) async fn run_classifier(
    tool: &dyn PermissionTool,
    input: &serde_json::Value,
    cls_ctx: &ClassifierContext<'_>,
) -> YoloClassifierResult {
    // Format the action for the classifier.
    let action_input = tool.to_auto_classifier_input(input);

    // Build the TranscriptEntry for the classifier.
    let action_entry = TranscriptEntry {
        role: TranscriptRole::Assistant,
        content: vec![TranscriptBlock::ToolUse {
            name: tool.name().to_string(),
            input: match action_input {
                Some(ref val) => val.clone(),
                None => input.clone(),
            },
        }],
    };

    classify_yolo_action(
        cls_ctx.api,
        cls_ctx.messages,
        &action_entry,
        cls_ctx.tool_lookup,
        cls_ctx.config,
        cls_ctx.auto_mode_rules,
        cls_ctx.main_loop_model,
        cls_ctx.always_on_thinking,
        cls_ctx.include_bash_prompt_rules,
        cls_ctx.include_powershell_guidance,
        cls_ctx.bash_allow_descriptions,
        cls_ctx.bash_deny_descriptions,
        cls_ctx.claude_md_content,
        cls_ctx.session_id,
    )
    .await
}

// ---------------------------------------------------------------------------
// Classifier result handling
// ---------------------------------------------------------------------------

/// Process the classifier result, updating denial state and applying
/// iron-gate logic.
pub(super) async fn handle_classifier_result(
    classifier_result: YoloClassifierResult,
    tool: &dyn PermissionTool,
    input: &serde_json::Value,
    context: &ToolPermissionContext,
    denial_state: &DenialTrackingState,
    denial_slot: &mut Option<DenialTrackingState>,
    iron_gate: Option<&dyn IronGateFlag>,
    original_result: PermissionDecision,
) -> Result<PermissionDecision, AbortError> {
    // Extract message from original_result for fallback
    let original_message = match &original_result {
        PermissionDecision::Ask(ask) => ask.message.clone(),
        PermissionDecision::Deny(deny) => deny.message.clone(),
        PermissionDecision::Allow(allow) => allow
            .updated_input
            .as_ref()
            .map_or_else(|| "".to_string(), |_| "allowed".to_string()),
    };

    // Notify when classifier error dumped prompts (for ant users).
    if context.user_type.as_deref() == Some("ant") {
        tracing::debug!(
            "Auto mode classifier completed for {} (should_block={})",
            tool.name(),
            classifier_result.should_block,
        );
    }

    if classifier_result.should_block {
        // Transcript too long: deterministic error, fall back to prompting.
        if classifier_result.transcript_too_long.unwrap_or(false) {
            if context.should_avoid_permission_prompts {
                // Permanent condition -- deny-retry-deny wastes tokens.
                return Err(AbortError(
                    "Agent aborted: auto mode classifier transcript exceeded \
                     context window in headless mode"
                        .to_string(),
                ));
            }
            tracing::warn!(
                "Auto mode classifier transcript too long, falling back to normal permission handling"
            );
            return Ok(PermissionDecision::Ask(PermissionAskDecision {
                message: original_message,
                decision_reason: Some(PermissionDecisionReason::Other {
                    reason: "Auto mode classifier transcript exceeded context window \
                             -- falling back to manual approval"
                        .to_string(),
                }),
                ..Default::default()
            }));
        }

        // Classifier unavailable: behavior depends on iron-gate flag.
        if classifier_result.unavailable.unwrap_or(false) {
            let fail_closed = iron_gate.map(|ig| ig.is_iron_gate_closed()).unwrap_or(true); // default: fail closed

            if fail_closed {
                tracing::warn!(
                    "Auto mode classifier unavailable, denying with retry guidance (fail closed)"
                );
                return Ok(PermissionDecision::Deny(PermissionDenyDecision {
                    message: build_classifier_unavailable_message(
                        tool.name(),
                        &classifier_result.model,
                    ),
                    decision_reason: PermissionDecisionReason::Classifier {
                        classifier: "auto-mode".to_string(),
                        reason: "Classifier unavailable".to_string(),
                    },
                    tool_use_id: None,
                }));
            }
            // Fail open: fall back to normal permission handling.
            tracing::warn!(
                "Auto mode classifier unavailable, falling back to normal permission handling (fail open)"
            );
            return Ok(original_result);
        }

        // Classifier blocked the action.
        let new_ds = denial_state.record_denial();
        persist_denial_state(denial_slot, new_ds.clone());

        tracing::warn!(
            "Auto mode classifier blocked action: {}",
            classifier_result.reason
        );

        // Check denial limits.
        if let Some(fallback) = handle_denial_limit_exceeded(
            &new_ds,
            &classifier_result.reason,
            tool.name(),
            context.should_avoid_permission_prompts,
        ) {
            return Ok(fallback);
        }

        // Headless + denial limit: hard abort.
        if context.should_avoid_permission_prompts && new_ds.should_fallback_to_prompting() {
            return Err(AbortError(
                "Agent aborted: too many classifier denials in headless mode".to_string(),
            ));
        }

        return Ok(PermissionDecision::Deny(PermissionDenyDecision {
            message: build_yolo_rejection_message(&classifier_result.reason),
            decision_reason: PermissionDecisionReason::Classifier {
                classifier: "auto-mode".to_string(),
                reason: classifier_result.reason,
            },
            tool_use_id: None,
        }));
    }

    // Classifier allowed the action.
    let new_ds = denial_state.record_success();
    persist_denial_state(denial_slot, new_ds);

    Ok(PermissionDecision::Allow(PermissionAllowDecision {
        updated_input: Some(input.clone()),
        decision_reason: Some(PermissionDecisionReason::Classifier {
            classifier: "auto-mode".to_string(),
            reason: classifier_result.reason,
        }),
        ..Default::default()
    }))
}
