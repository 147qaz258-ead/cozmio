//! Types for shadowed-rule detection.
//!
//! Defines the data types used by `shadowedRuleDetection.rs`: rule sources,
//! behaviours, rule values, shadow types, and the context container.

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Permission rule source
// ---------------------------------------------------------------------------

/// Where a permission rule originates from.
///
/// Shared sources (visible to other users):
/// - `ProjectSettings`: committed to git, shared with team
/// - `PolicySettings`: enterprise-managed, pushed to all users
/// - `Command`: from slash command frontmatter, potentially shared
///
/// Personal sources:
/// - `UserSettings`: user's global settings
/// - `LocalSettings`: gitignored per-project settings
/// - `CliArg`: runtime CLI arguments
/// - `Session`: in-memory session rules
/// - `FlagSettings`: from `--settings` flag (runtime)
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
    /// Human-readable display string (lowercase, for inline use in warnings).
    pub fn display_string(&self) -> String {
        match self {
            Self::UserSettings => "user settings",
            Self::ProjectSettings => "shared project settings",
            Self::LocalSettings => "project local settings",
            Self::Session => "current session",
            Self::CliArg => "CLI argument",
            Self::FlagSettings => "command line arguments",
            Self::PolicySettings => "enterprise managed settings",
            Self::Command => "command configuration",
        }
        .to_string()
    }
}

// ---------------------------------------------------------------------------
// Permission behaviour & rule value
// ---------------------------------------------------------------------------

/// Behaviour associated with a permission rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PermissionBehavior {
    Allow,
    Deny,
    Ask,
}

/// The content of a permission rule: a tool name and optional content.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionRuleValue {
    pub tool_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule_content: Option<String>,
}

// ---------------------------------------------------------------------------
// Shadow type & shadow permission rule
// ---------------------------------------------------------------------------

/// Kind of shadowing that makes a rule unreachable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShadowType {
    Ask,
    Deny,
}

/// A permission rule used for shadow detection. Named `ShadowPermissionRule`
/// to avoid colliding with the `PermissionRule` in `mod.rs`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShadowPermissionRule {
    pub rule_value: PermissionRuleValue,
    pub source: PermissionRuleSource,
    pub rule_behavior: PermissionBehavior,
}

// ---------------------------------------------------------------------------
// Unreachable rule & detection options
// ---------------------------------------------------------------------------

/// An unreachable permission rule with explanation and fix suggestion.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnreachableRule {
    pub rule: ShadowPermissionRule,
    pub reason: String,
    pub shadowed_by: ShadowPermissionRule,
    pub shadow_type: ShadowType,
    pub fix: String,
}

/// Options controlling shadow-detection behaviour.
#[derive(Debug, Clone)]
pub struct DetectUnreachableRulesOptions {
    /// When true, tool-wide Bash ask rules from personal settings don't shadow
    /// specific Bash allow rules because sandboxed commands are auto-allowed.
    pub sandbox_auto_allow_enabled: bool,
}

// ---------------------------------------------------------------------------
// Tool permission context
// ---------------------------------------------------------------------------

/// Minimal context holding all rules for shadow detection.
#[derive(Debug, Clone, Default)]
pub struct ToolPermissionContext {
    rules: Vec<ShadowPermissionRule>,
}

impl ToolPermissionContext {
    /// Create an empty context.
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a context from a pre-built rule list.
    pub fn from_rules(rules: Vec<ShadowPermissionRule>) -> Self {
        Self { rules }
    }

    /// Return all allow rules.
    pub fn get_allow_rules(&self) -> Vec<&ShadowPermissionRule> {
        self.rules
            .iter()
            .filter(|r| r.rule_behavior == PermissionBehavior::Allow)
            .collect()
    }

    /// Return all ask rules.
    pub fn get_ask_rules(&self) -> Vec<&ShadowPermissionRule> {
        self.rules
            .iter()
            .filter(|r| r.rule_behavior == PermissionBehavior::Ask)
            .collect()
    }

    /// Return all deny rules.
    pub fn get_deny_rules(&self) -> Vec<&ShadowPermissionRule> {
        self.rules
            .iter()
            .filter(|r| r.rule_behavior == PermissionBehavior::Deny)
            .collect()
    }
}
