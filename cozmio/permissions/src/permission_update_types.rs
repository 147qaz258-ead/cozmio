//! Permission update types.
//!
//! Defines the core types for permission updates: destinations, rule values,
//! behaviors, the `PermissionUpdate` discriminated union, and the
//! `ToolPermissionContext` struct.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::PermissionMode;
// Re-export canonical base types from permission_rule
pub use super::permission_rule::{PermissionBehavior, PermissionRuleSource, PermissionRuleValue};

// ---------------------------------------------------------------------------
// Permission update destination
// ---------------------------------------------------------------------------

/// Where a permission update should be saved to.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PermissionUpdateDestination {
    /// User settings (global).
    UserSettings,
    /// Project settings (shared per-directory).
    ProjectSettings,
    /// Local settings (gitignored).
    LocalSettings,
    /// In-memory for the current session only.
    Session,
    /// From the command line arguments.
    CliArg,
}

// ---------------------------------------------------------------------------
// External permission mode
// ---------------------------------------------------------------------------

/// External permission mode (subset of PermissionMode visible to SDK/settings).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExternalPermissionMode {
    Default,
    Plan,
    AcceptEdits,
    BypassPermissions,
    DontAsk,
}

// ---------------------------------------------------------------------------
// Permission update discriminated union
// ---------------------------------------------------------------------------

/// A single permission update to apply to the context.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum PermissionUpdate {
    /// Add permission rules.
    AddRules {
        rules: Vec<PermissionRuleValue>,
        behavior: PermissionBehavior,
        destination: PermissionUpdateDestination,
    },
    /// Replace all rules for a given behavior + destination.
    ReplaceRules {
        rules: Vec<PermissionRuleValue>,
        behavior: PermissionBehavior,
        destination: PermissionUpdateDestination,
    },
    /// Remove specific permission rules.
    RemoveRules {
        rules: Vec<PermissionRuleValue>,
        behavior: PermissionBehavior,
        destination: PermissionUpdateDestination,
    },
    /// Set the permission mode.
    SetMode {
        mode: ExternalPermissionMode,
        destination: PermissionUpdateDestination,
    },
    /// Add working directories.
    AddDirectories {
        directories: Vec<String>,
        destination: PermissionUpdateDestination,
    },
    /// Remove working directories.
    RemoveDirectories {
        directories: Vec<String>,
        destination: PermissionUpdateDestination,
    },
}

// ---------------------------------------------------------------------------
// Additional working directory
// ---------------------------------------------------------------------------

/// An additional working directory entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdditionalWorkingDirectory {
    pub path: String,
    pub source: PermissionUpdateDestination,
}

// ---------------------------------------------------------------------------
// Tool permission context
// ---------------------------------------------------------------------------

/// Rules organized by source, keyed by destination string.
pub type RulesBySource = HashMap<String, Vec<String>>;

/// Minimal permission context for applying updates.
#[derive(Debug, Clone)]
pub struct ToolPermissionContext {
    pub mode: PermissionMode,
    pub always_allow_rules: RulesBySource,
    pub always_deny_rules: RulesBySource,
    pub always_ask_rules: RulesBySource,
    pub additional_working_directories: HashMap<String, AdditionalWorkingDirectory>,
    pub is_bypass_permissions_mode_available: bool,
    pub is_auto_mode_available: bool,
    pub pre_plan_mode: Option<PermissionMode>,
    pub stripped_dangerous_rules: Option<RulesBySource>,
    pub should_avoid_permission_prompts: bool,
}

impl Default for ToolPermissionContext {
    fn default() -> Self {
        Self {
            mode: PermissionMode::Default,
            always_allow_rules: HashMap::new(),
            always_deny_rules: HashMap::new(),
            always_ask_rules: HashMap::new(),
            additional_working_directories: HashMap::new(),
            is_bypass_permissions_mode_available: false,
            is_auto_mode_available: false,
            pre_plan_mode: None,
            stripped_dangerous_rules: None,
            should_avoid_permission_prompts: false,
        }
    }
}
