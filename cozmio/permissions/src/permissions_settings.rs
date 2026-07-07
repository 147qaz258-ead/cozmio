//! Settings provider trait and managed-only check.
//!
//! Split from `permissions_loader.rs` to stay under 300 lines.

use super::permission_types::PermissionRuleSource;

// ---------------------------------------------------------------------------
// Settings provider trait
// ---------------------------------------------------------------------------

/// Abstraction over settings file I/O, decoupled from the filesystem.
pub trait SettingsProvider: Send + Sync {
    /// Return the JSON file path for a settings source, if it exists.
    fn file_path_for_source(&self, source: &PermissionRuleSource) -> Option<String>;

    /// Read settings for a source (with full schema validation).
    fn settings_for_source(&self, source: &PermissionRuleSource) -> Option<serde_json::Value>;

    /// Read settings for a source leniently (no validation; for editing only).
    fn settings_for_source_lenient(
        &self,
        source: &PermissionRuleSource,
    ) -> Option<serde_json::Value>;

    /// Write updated settings for a source. Returns an error message on failure.
    fn update_settings(
        &self,
        source: &PermissionRuleSource,
        data: &serde_json::Value,
    ) -> Result<(), String>;

    /// Return the list of enabled settings sources.
    fn enabled_sources(&self) -> Vec<PermissionRuleSource>;

    /// Whether managed-only permission rules are enforced.
    fn allow_managed_permission_rules_only(&self) -> bool {
        false
    }
}

// ---------------------------------------------------------------------------
// Managed-only check
// ---------------------------------------------------------------------------

/// Returns true if `allowManagedPermissionRulesOnly` is enabled in policy
/// settings. When enabled, only permission rules from managed settings are
/// respected.
pub fn should_allow_managed_permission_rules_only(provider: &dyn SettingsProvider) -> bool {
    provider.allow_managed_permission_rules_only()
}

/// Returns true if "always allow" options should be shown in permission
/// prompts. When managed-only is enabled, these options are hidden.
pub fn should_show_always_allow_options(provider: &dyn SettingsProvider) -> bool {
    !should_allow_managed_permission_rules_only(provider)
}

// ---------------------------------------------------------------------------
// Editable sources
// ---------------------------------------------------------------------------

/// Sources that can be modified (excludes PolicySettings, FlagSettings,
/// Command).
pub const EDITABLE_SOURCES: [PermissionRuleSource; 3] = [
    PermissionRuleSource::UserSettings,
    PermissionRuleSource::ProjectSettings,
    PermissionRuleSource::LocalSettings,
];

/// A permission rule that originates from an editable settings source.
pub type PermissionRuleFromEditableSettings = super::permission_types::PermissionRule;
