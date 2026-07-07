//! Permission rule data types and schemas.
//!
//! Defines the core types for permission rules: behavior (allow/deny/ask),
//! rule values (tool name + optional content), and rule sources.

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Permission behavior
// ---------------------------------------------------------------------------

/// Behavior associated with a permission rule.
///
/// - `Allow`: the rule allows the tool to run.
/// - `Deny`: the rule denies the tool from running.
/// - `Ask`: the rule forces a prompt to be shown to the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PermissionBehavior {
    Allow,
    Deny,
    Ask,
}

// ---------------------------------------------------------------------------
// Permission rule value
// ---------------------------------------------------------------------------

/// The content of a permission rule.
///
/// - `tool_name`: the name of the tool this rule applies to.
/// - `rule_content`: optional content of the rule. Each tool may implement
///   custom handling in `check_permissions()`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionRuleValue {
    pub tool_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule_content: Option<String>,
}

// ---------------------------------------------------------------------------
// Permission rule source
// ---------------------------------------------------------------------------

/// Where a permission rule originates from.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PermissionRuleSource {
    UserSettings,
    ProjectSettings,
    LocalSettings,
    Session,
    CliArg,
    FlagSettings,
    PolicySettings,
    Command,
}

impl PermissionRuleSource {
    /// Return a human-readable display string for this source (lowercase,
    /// suitable for inline use in warning messages).
    pub fn display_string(&self) -> String {
        match self {
            PermissionRuleSource::UserSettings => "user settings".to_string(),
            PermissionRuleSource::ProjectSettings => "shared project settings".to_string(),
            PermissionRuleSource::LocalSettings => "project local settings".to_string(),
            PermissionRuleSource::Session => "current session".to_string(),
            PermissionRuleSource::CliArg => "CLI argument".to_string(),
            PermissionRuleSource::FlagSettings => "command line arguments".to_string(),
            PermissionRuleSource::PolicySettings => "enterprise managed settings".to_string(),
            PermissionRuleSource::Command => "command configuration".to_string(),
        }
    }
}

// ---------------------------------------------------------------------------
// Full permission rule (value + source + behavior)
// ---------------------------------------------------------------------------

/// A single permission rule with its source and behavior.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionRule {
    pub rule_value: PermissionRuleValue,
    pub source: PermissionRuleSource,
    pub rule_behavior: PermissionBehavior,
}
