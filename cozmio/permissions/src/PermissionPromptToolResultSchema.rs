//! Schema for permission prompt tool results.
//!
//! Defines the input/output schemas for the MCP permission prompt tool,
//! and the function to normalize a prompt result into a `PermissionDecision`.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// ---------------------------------------------------------------------------
// Decision classification
// ---------------------------------------------------------------------------

/// How the user classified their permission decision.
/// Used for analytics and UX research. Malformed values fall through
/// to `None` (same pattern as `updated_permissions`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionClassification {
    UserTemporary,
    UserPermanent,
    UserReject,
}

// ---------------------------------------------------------------------------
// Permission prompt input
// ---------------------------------------------------------------------------

/// Input for the permission prompt tool.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionPromptInput {
    /// The name of the tool requesting permission.
    pub tool_name: String,
    /// The input for the tool.
    pub input: HashMap<String, serde_json::Value>,
    /// The unique tool use request ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_use_id: Option<String>,
}

// ---------------------------------------------------------------------------
// Permission prompt output (allow or deny)
// ---------------------------------------------------------------------------

/// Result of a permission prompt tool call.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "behavior", rename_all = "lowercase")]
pub enum PermissionPromptOutput {
    /// The tool call is allowed.
    Allow {
        /// The (possibly modified) input to pass to the tool.
        updated_input: HashMap<String, serde_json::Value>,
        /// Optional permission updates from the SDK host.
        /// Malformed entries are silently ignored rather than rejecting the
        /// entire allow decision.
        #[serde(skip_serializing_if = "Option::is_none")]
        updated_permissions: Option<Vec<serde_json::Value>>,
        /// The tool use ID this decision applies to.
        #[serde(skip_serializing_if = "Option::is_none")]
        tool_use_id: Option<String>,
        /// How the user classified this decision.
        #[serde(skip_serializing_if = "Option::is_none")]
        decision_classification: Option<DecisionClassification>,
    },
    /// The tool call is denied.
    Deny {
        /// Human-readable reason for denial.
        message: String,
        /// Whether to interrupt the agent loop.
        #[serde(skip_serializing_if = "Option::is_none")]
        interrupt: Option<bool>,
        /// The tool use ID this decision applies to.
        #[serde(skip_serializing_if = "Option::is_none")]
        tool_use_id: Option<String>,
        /// How the user classified this decision.
        #[serde(skip_serializing_if = "Option::is_none")]
        decision_classification: Option<DecisionClassification>,
    },
}

// ---------------------------------------------------------------------------
// Permission decision (normalized result)
// ---------------------------------------------------------------------------

/// The reason a permission decision was made.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionDecisionReason {
    /// The source of the decision.
    pub r#type: String,
    /// Name of the permission prompt tool that produced this decision.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permission_prompt_tool_name: Option<String>,
    /// The raw tool result that produced this decision.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_result: Option<PermissionPromptOutput>,
}

/// A normalized permission decision combining the prompt output with
/// the decision reason.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionDecision {
    /// The decision behavior (allow or deny).
    pub behavior: String,
    /// The (possibly modified) input — present for allow decisions.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_input: Option<HashMap<String, serde_json::Value>>,
    /// Denial message — present for deny decisions.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// Whether to interrupt — present for deny decisions.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interrupt: Option<bool>,
    /// Tool use ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_use_id: Option<String>,
    /// Decision classification.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decision_classification: Option<DecisionClassification>,
    /// Reason for the decision.
    pub decision_reason: PermissionDecisionReason,
}

// ---------------------------------------------------------------------------
// Normalization: prompt output -> decision
// ---------------------------------------------------------------------------

/// Normalizes the result of a permission prompt tool to a `PermissionDecision`.
///
/// For allow decisions:
/// - If `updated_permissions` is present, the caller should apply and persist them.
///   (The caller is responsible for this; this function returns the decision only.)
/// - If `updated_input` is empty (e.g., mobile client push notification), the
///   original input is used instead so the tool doesn't run with no args.
///
/// For deny decisions with `interrupt` set, the caller should abort the agent loop.
pub fn permission_prompt_tool_result_to_permission_decision(
    result: &PermissionPromptOutput,
    tool_name: &str,
    input: &HashMap<String, serde_json::Value>,
) -> PermissionDecision {
    let decision_reason = PermissionDecisionReason {
        r#type: "permissionPromptTool".to_string(),
        permission_prompt_tool_name: Some(tool_name.to_string()),
        tool_result: Some(result.clone()),
    };

    match result {
        PermissionPromptOutput::Allow {
            updated_input,
            updated_permissions: _,
            tool_use_id,
            decision_classification,
        } => {
            // Mobile clients responding from a push notification don't have the
            // original tool input, so they send `{}` to satisfy the schema.
            // Treat an empty object as "use original" so the tool doesn't run
            // with no args.
            let effective_input = if updated_input.is_empty() {
                input.clone()
            } else {
                updated_input.clone()
            };

            PermissionDecision {
                behavior: "allow".to_string(),
                updated_input: Some(effective_input),
                message: None,
                interrupt: None,
                tool_use_id: tool_use_id.clone(),
                decision_classification: *decision_classification,
                decision_reason,
            }
        }
        PermissionPromptOutput::Deny {
            message,
            interrupt,
            tool_use_id,
            decision_classification,
        } => PermissionDecision {
            behavior: "deny".to_string(),
            updated_input: None,
            message: Some(message.clone()),
            interrupt: *interrupt,
            tool_use_id: tool_use_id.clone(),
            decision_classification: *decision_classification,
            decision_reason,
        },
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn make_input() -> HashMap<String, serde_json::Value> {
        let mut m = HashMap::new();
        m.insert("command".to_string(), serde_json::json!("ls -la"));
        m
    }

    #[test]
    fn test_allow_decision_preserves_input() {
        let mut updated = HashMap::new();
        updated.insert("command".to_string(), serde_json::json!("ls"));

        let result = PermissionPromptOutput::Allow {
            updated_input: updated,
            updated_permissions: None,
            tool_use_id: Some("id_123".into()),
            decision_classification: Some(DecisionClassification::UserTemporary),
        };

        let decision = permission_prompt_tool_result_to_permission_decision(
            &result,
            "TestTool",
            &make_input(),
        );

        assert_eq!(decision.behavior, "allow");
        assert!(decision.updated_input.is_some());
        assert_eq!(
            decision.updated_input.unwrap().get("command").unwrap(),
            &serde_json::json!("ls")
        );
        assert_eq!(decision.tool_use_id, Some("id_123".to_string()));
        assert_eq!(
            decision.decision_classification,
            Some(DecisionClassification::UserTemporary)
        );
    }

    #[test]
    fn test_allow_empty_input_falls_back_to_original() {
        let result = PermissionPromptOutput::Allow {
            updated_input: HashMap::new(),
            updated_permissions: None,
            tool_use_id: None,
            decision_classification: None,
        };

        let original = make_input();
        let decision =
            permission_prompt_tool_result_to_permission_decision(&result, "TestTool", &original);

        assert_eq!(decision.behavior, "allow");
        let effective = decision.updated_input.unwrap();
        assert_eq!(
            effective.get("command").unwrap(),
            &serde_json::json!("ls -la")
        );
    }

    #[test]
    fn test_deny_decision() {
        let result = PermissionPromptOutput::Deny {
            message: "User rejected".into(),
            interrupt: Some(true),
            tool_use_id: Some("id_456".into()),
            decision_classification: Some(DecisionClassification::UserReject),
        };

        let decision = permission_prompt_tool_result_to_permission_decision(
            &result,
            "TestTool",
            &make_input(),
        );

        assert_eq!(decision.behavior, "deny");
        assert_eq!(decision.message, Some("User rejected".to_string()));
        assert_eq!(decision.interrupt, Some(true));
        assert_eq!(
            decision.decision_classification,
            Some(DecisionClassification::UserReject)
        );
    }

    #[test]
    fn test_deny_without_interrupt() {
        let result = PermissionPromptOutput::Deny {
            message: "Not now".into(),
            interrupt: None,
            tool_use_id: None,
            decision_classification: None,
        };

        let decision = permission_prompt_tool_result_to_permission_decision(
            &result,
            "TestTool",
            &make_input(),
        );

        assert_eq!(decision.behavior, "deny");
        assert_eq!(decision.interrupt, None);
    }

    #[test]
    fn test_decision_reason_populated() {
        let result = PermissionPromptOutput::Allow {
            updated_input: HashMap::new(),
            updated_permissions: None,
            tool_use_id: None,
            decision_classification: None,
        };

        let decision =
            permission_prompt_tool_result_to_permission_decision(&result, "MyTool", &make_input());

        assert_eq!(decision.decision_reason.r#type, "permissionPromptTool");
        assert_eq!(
            decision.decision_reason.permission_prompt_tool_name,
            Some("MyTool".to_string())
        );
        assert!(decision.decision_reason.tool_result.is_some());
    }
}
