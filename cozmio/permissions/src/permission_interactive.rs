//! Interactive permission checking: the full `has_permissions_to_use_tool`
//! pipeline including auto-mode classifier, denial tracking, dontAsk mode,
//! acceptEdits fast-path, allowlist fast-path, and asyncAgent fallback.
//!
//! Translated from `permissions.ts` (the `hasPermissionsToUseTool` function
//! and related logic). The pure rule-based pipeline lives in
//! `permission_check.rs`.
//!
//! This module contains types, traits, constants, context, and the main
//! entry point. The inner pipeline is in `permission_interactive_inner.rs`,
//! the classifier execution in `permission_classifier.rs`, and denial
//! tracking / message builders / tests in `permission_classifier_helpers.rs`.

use std::future::Future;
use std::pin::Pin;

use super::permission_classifier::{handle_classifier_result, run_classifier};
use super::permission_classifier_helpers::{
    auto_reject_message, dont_ask_reject_message, handle_denial_limit_exceeded,
    try_accept_edits_fast_path,
};
use super::permission_interactive_inner::has_permissions_to_use_tool_inner;
use super::permission_setup_modes::ToolPermissionContext;
use super::permission_types::{
    DenialTrackingState, PermissionAllowDecision, PermissionAskDecision, PermissionDecision,
    PermissionDecisionReason, PermissionDenyDecision, PermissionResult, PermissionUpdate,
};
use crate::PermissionMode;

// Re-import constants from inner module so they are available to siblings.
pub(super) use super::permission_interactive_inner::{
    AGENT_TOOL_NAME, POWERSHELL_TOOL_NAME, REPL_TOOL_NAME,
};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// How long the iron-gate-closed feature flag cache is valid (30 minutes).
#[allow(dead_code)]
const CLASSIFIER_FAIL_CLOSED_REFRESH_MS: u64 = 30 * 60 * 1000;

// ---------------------------------------------------------------------------
// Abort error
// ---------------------------------------------------------------------------

/// Error signalling that the operation was aborted (e.g. headless agent hit
/// the denial limit, or the abort signal was set).
#[derive(Debug, thiserror::Error)]
#[error("aborted: {0}")]
pub struct AbortError(pub String);

// ---------------------------------------------------------------------------
// Default impls for decision types
// ---------------------------------------------------------------------------

impl Default for PermissionAskDecision {
    fn default() -> Self {
        Self {
            message: String::new(),
            updated_input: None,
            decision_reason: None,
            suggestions: None,
            blocked_path: None,
            metadata: None,
            is_bash_security_check_for_misparsing: None,
            pending_classifier_check: None,
            content_blocks: None,
        }
    }
}

impl Default for PermissionAllowDecision {
    fn default() -> Self {
        Self {
            updated_input: None,
            user_modified: None,
            decision_reason: None,
            tool_use_id: None,
            accept_feedback: None,
            content_blocks: None,
        }
    }
}

// ---------------------------------------------------------------------------
// Tool trait
// ---------------------------------------------------------------------------

/// Abstraction over a tool for permission checking.
///
/// Provides the hooks that `has_permissions_to_use_tool` needs: rule matching,
/// tool-specific permission checks, classifier input formatting, and input
/// schema parsing.
pub trait PermissionTool: Send + Sync + super::permission_check::PermissionCheckTool {
    /// Whether this tool requires user interaction even in bypass mode.
    fn requires_user_interaction(&self) -> bool {
        false
    }
    /// Check tool-specific permissions (e.g. bash subcommand rules).
    fn check_permissions(
        &self,
        input: &serde_json::Value,
        context: &ToolPermissionContext,
    ) -> Pin<Box<dyn Future<Output = PermissionResult> + Send + '_>>;
    /// Project tool input for the auto-mode classifier.
    fn to_auto_classifier_input(&self, input: &serde_json::Value) -> Option<serde_json::Value>;
    /// Parse / validate the raw input through the tool's input schema.
    /// Returns `None` if parsing fails (caller should fall through).
    fn input_schema_parse(&self, input: &serde_json::Value) -> Option<serde_json::Value>;
}

// ---------------------------------------------------------------------------
// Hook execution trait
// ---------------------------------------------------------------------------

/// Abstraction over permission-request hook execution for headless agents.
///
/// In the TypeScript reference this calls `executePermissionRequestHooks`.
/// The trait allows the interactive layer to remain agnostic about the
/// concrete hook runtime.
#[async_trait::async_trait]
pub trait PermissionHookRunner: Send + Sync {
    /// Run permission-request hooks for a tool invocation.
    ///
    /// Returns a `PermissionDecision` if a hook provided one, or `None` if
    /// no hook produced a decision (caller should proceed to auto-deny).
    async fn run_permission_request_hooks(
        &self,
        tool_name: &str,
        tool_use_id: &str,
        input: &serde_json::Value,
        permission_mode: &PermissionMode,
        suggestions: Option<&[PermissionUpdate]>,
    ) -> Option<PermissionDecision>;
}

// ---------------------------------------------------------------------------
// Allowlist check trait
// ---------------------------------------------------------------------------

/// Abstraction over the auto-mode safe-tool allowlist.
///
/// In the TypeScript reference this calls
/// `classifierDecision.isAutoModeAllowlistedTool`. The trait keeps the
/// interactive layer independent of the classifier decision module.
pub trait AutoModeAllowlist: Send + Sync {
    /// Returns true if the tool is on the auto-mode safe allowlist.
    fn is_auto_mode_allowlisted_tool(&self, tool_name: &str) -> bool;
}

// ---------------------------------------------------------------------------
// Iron-gate feature flag trait
// ---------------------------------------------------------------------------

/// Abstraction over the "iron gate closed" feature flag.
///
/// In the TypeScript reference this calls
/// `getFeatureValue_CACHED_WITH_REFRESH('tengu_iron_gate_closed', ...)`.
/// The trait decouples the permission system from the analytics / feature-flag
/// runtime.
pub trait IronGateFlag: Send + Sync {
    /// Returns true if the iron gate is closed (fail-closed on classifier
    /// unavailability).
    fn is_iron_gate_closed(&self) -> bool;
}

// ---------------------------------------------------------------------------
// Classifier context
// ---------------------------------------------------------------------------

/// Everything the interactive permission layer needs to call the YOLO
/// classifier. Collected into one struct so the main entry point signature
/// stays manageable.
pub struct ClassifierContext<'a> {
    /// The classifier API (side-query in TS).
    pub api: &'a dyn super::yolo_classifier::ClassifierApi,
    /// Conversation messages for the classifier transcript.
    pub messages: &'a [super::yolo_classifier::ClassifierMessage],
    /// Tool lookup for compact formatting.
    pub tool_lookup:
        &'a std::collections::HashMap<String, &'a dyn super::yolo_classifier::YoloClassifierTool>,
    /// Auto mode configuration.
    pub config: &'a super::yolo_classifier::AutoModeConfig,
    /// User-customisable auto-mode rules.
    pub auto_mode_rules: &'a super::yolo_classifier::AutoModeRules,
    /// Model to use if the config does not specify one.
    pub main_loop_model: &'a str,
    /// Whether the main-loop model always uses thinking.
    pub always_on_thinking: bool,
    /// Whether to include bash prompt rules in the classifier system prompt.
    pub include_bash_prompt_rules: bool,
    /// Whether to include PowerShell deny guidance.
    pub include_powershell_guidance: bool,
    /// Bash allow descriptions (from user settings).
    pub bash_allow_descriptions: &'a [String],
    /// Bash deny descriptions (from user settings).
    pub bash_deny_descriptions: &'a [String],
    /// Content of CLAUDE.md for the classifier.
    pub claude_md_content: Option<&'a str>,
    /// Session identifier.
    pub session_id: &'a str,
}

// ---------------------------------------------------------------------------
// has_permissions_to_use_tool
// ---------------------------------------------------------------------------

/// The main permission-check entry point.
///
/// Runs the full pipeline:
/// 1. Deny rules -> ask rules -> tool-specific checks -> safety checks
/// 2. Bypass mode / always-allowed rules
/// 3. Convert passthrough -> ask
/// 4. Mode-based transforms: dontAsk (ask->deny), auto (classifier),
///    asyncAgent (hooks or auto-deny)
///
/// The `denial_state` slot is updated in place (like the TS
/// `context.localDenialTracking` / `context.setAppState` pattern).
pub async fn has_permissions_to_use_tool(
    tool: &dyn PermissionTool,
    input: &serde_json::Value,
    context: &ToolPermissionContext,
    denial_state: &mut Option<DenialTrackingState>,
    classifier_ctx: Option<&ClassifierContext<'_>>,
    hook_runner: Option<&dyn PermissionHookRunner>,
    allowlist: Option<&dyn AutoModeAllowlist>,
    iron_gate: Option<&dyn IronGateFlag>,
) -> Result<PermissionDecision, AbortError> {
    // Step 1 + 2 + 3: inner pipeline (rule-based + bypass + passthrough->ask)
    let result = has_permissions_to_use_tool_inner(tool, input, context).await?;

    // If allowed, reset consecutive denials in auto mode.
    if matches!(result, PermissionDecision::Allow(_)) {
        if context.mode == PermissionMode::Auto {
            if let Some(ref mut ds) = denial_state {
                if ds.consecutive_denials > 0 {
                    *ds = ds.record_success();
                }
            }
        }
        return Ok(result);
    }

    // Apply mode-based transforms for ask decisions.
    if let PermissionDecision::Ask(ref ask) = result {
        // dontAsk mode: convert ask -> deny
        if context.mode == PermissionMode::DontAsk {
            return Ok(PermissionDecision::Deny(PermissionDenyDecision {
                message: dont_ask_reject_message(tool.name()),
                decision_reason: PermissionDecisionReason::Mode {
                    mode: PermissionMode::DontAsk,
                },
                tool_use_id: None,
            }));
        }

        // Auto mode: use classifier instead of prompting.
        let in_auto_mode = context.mode == PermissionMode::Auto
            || (context.mode == PermissionMode::Plan
                && context.pre_plan_mode == Some(PermissionMode::Auto));

        if in_auto_mode {
            // Non-classifier-approvable safety checks stay immune to ALL
            // auto-approve paths.
            if let Some(ref reason) = ask.decision_reason {
                if let PermissionDecisionReason::SafetyCheck {
                    classifier_approvable,
                    ..
                } = reason
                {
                    if !classifier_approvable {
                        if context.should_avoid_permission_prompts {
                            return Ok(PermissionDecision::Deny(PermissionDenyDecision {
                                message: ask.message.clone(),
                                decision_reason: PermissionDecisionReason::AsyncAgent {
                                    reason: "Safety check requires interactive approval and \
                                             permission prompts are not available in this context"
                                        .to_string(),
                                },
                                tool_use_id: None,
                            }));
                        }
                        return Ok(result);
                    }
                }
            }

            // Tools requiring user interaction skip the classifier.
            if tool.requires_user_interaction() {
                if context.should_avoid_permission_prompts {
                    return Ok(PermissionDecision::Deny(PermissionDenyDecision {
                        message: format!("{} tool requires interactive approval", tool.name()),
                        decision_reason: PermissionDecisionReason::AsyncAgent {
                            reason: format!(
                                "{} tool requires interactive approval and permission \
                                 prompts are not available in this context",
                                tool.name()
                            ),
                        },
                        tool_use_id: None,
                    }));
                }
                return Ok(result);
            }

            // PowerShell requires explicit user permission in auto mode unless
            // POWERSHELL_AUTO_MODE is enabled.
            if tool.name() == POWERSHELL_TOOL_NAME
                && !super::permission_interactive_inner::is_powershell_auto_mode_enabled()
            {
                if context.should_avoid_permission_prompts {
                    return Ok(PermissionDecision::Deny(PermissionDenyDecision {
                        message: "PowerShell tool requires interactive approval".to_string(),
                        decision_reason: PermissionDecisionReason::AsyncAgent {
                            reason: "PowerShell tool requires interactive approval and \
                                     permission prompts are not available in this context"
                                .to_string(),
                        },
                        tool_use_id: None,
                    }));
                }
                tracing::debug!(
                    "Skipping auto mode classifier for {}: tool requires explicit user permission",
                    tool.name()
                );
                return Ok(result);
            }

            let ds = denial_state
                .as_ref()
                .cloned()
                .unwrap_or_else(DenialTrackingState::new);

            // acceptEdits fast-path: check whether the action would be allowed
            // under acceptEdits mode, avoiding an expensive classifier call.
            // Skip for Agent and REPL -- their checkPermissions returns 'allow'
            // for acceptEdits, which would silently bypass the classifier.
            if tool.name() != AGENT_TOOL_NAME && tool.name() != REPL_TOOL_NAME {
                if let Some(fast_result) =
                    try_accept_edits_fast_path(tool, input, context, &ds, denial_state).await
                {
                    return Ok(fast_result);
                }
            }

            // Allowlisted tools are safe and don't need YOLO classification.
            if let Some(ref al) = allowlist {
                if al.is_auto_mode_allowlisted_tool(tool.name()) {
                    let new_ds = ds.record_success();
                    *denial_state = Some(new_ds);
                    tracing::debug!(
                        "Skipping auto mode classifier for {}: tool is on the safe allowlist",
                        tool.name()
                    );
                    return Ok(PermissionDecision::Allow(PermissionAllowDecision {
                        updated_input: Some(input.clone()),
                        decision_reason: Some(PermissionDecisionReason::Mode {
                            mode: PermissionMode::Auto,
                        }),
                        ..Default::default()
                    }));
                }
            }

            // Run the auto mode classifier.
            if let Some(cls_ctx) = classifier_ctx {
                let classifier_result = run_classifier(tool, input, cls_ctx).await;

                return handle_classifier_result(
                    classifier_result,
                    tool,
                    input,
                    context,
                    &ds,
                    denial_state,
                    iron_gate,
                    result,
                )
                .await;
            }

            // No classifier available: record denial and block.
            let new_ds = ds.record_denial();
            *denial_state = Some(new_ds.clone());

            if context.should_avoid_permission_prompts && new_ds.should_fallback_to_prompting() {
                return Err(AbortError(
                    "Agent aborted: too many classifier denials in headless mode".to_string(),
                ));
            }

            if let Some(fallback) = handle_denial_limit_exceeded(
                &new_ds,
                "Auto mode classifier not available",
                tool.name(),
                context.should_avoid_permission_prompts,
            ) {
                return Ok(fallback);
            }

            return Ok(PermissionDecision::Deny(PermissionDenyDecision {
                message: format!("Action blocked by auto mode: {}", ask.message),
                decision_reason: PermissionDecisionReason::Classifier {
                    classifier: "auto-mode".to_string(),
                    reason: "Auto mode classifier not available".to_string(),
                },
                tool_use_id: None,
            }));
        }

        // asyncAgent: when permission prompts should be avoided, run hooks
        // first then auto-deny if no hook provides a decision.
        if context.should_avoid_permission_prompts {
            if let Some(ref hooks) = hook_runner {
                if let Some(hook_decision) = hooks
                    .run_permission_request_hooks(
                        tool.name(),
                        "", // tool_use_id not available in this scope
                        input,
                        &context.mode,
                        ask.suggestions.as_deref(),
                    )
                    .await
                {
                    return Ok(hook_decision);
                }
            }
            return Ok(PermissionDecision::Deny(PermissionDenyDecision {
                message: auto_reject_message(tool.name()),
                decision_reason: PermissionDecisionReason::AsyncAgent {
                    reason: "Permission prompts are not available in this context".to_string(),
                },
                tool_use_id: None,
            }));
        }
    }

    Ok(result)
}
