//! Load permission rules from disk, add/delete rules from settings.
//!
//! Rust translation of `permissionsLoader.ts`. All I/O is funnelled through
//! the [`SettingsProvider`] trait so the module stays testable and free of
//! global state.

use std::collections::HashSet;

use super::permission_rule::{
    PermissionBehavior, PermissionRule, PermissionRuleSource, PermissionRuleValue,
};
use super::permission_rule_parser::{
    permission_rule_value_from_string, permission_rule_value_to_string,
};

// ---------------------------------------------------------------------------
// Settings provider trait
// ---------------------------------------------------------------------------

/// Abstraction over settings file I/O, decoupled from the filesystem.
///
/// Every method mirrors a global-function call in the TypeScript original;
/// the concrete implementation typically reads/writes JSON files on disk.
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
// Supported rule behaviors
// ---------------------------------------------------------------------------

const SUPPORTED_RULE_BEHAVIORS: [PermissionBehavior; 3] = [
    PermissionBehavior::Allow,
    PermissionBehavior::Deny,
    PermissionBehavior::Ask,
];

/// Return the JSON key string for a behaviour variant.
fn behavior_key(behavior: PermissionBehavior) -> &'static str {
    match behavior {
        PermissionBehavior::Allow => "allow",
        PermissionBehavior::Deny => "deny",
        PermissionBehavior::Ask => "ask",
    }
}

// ---------------------------------------------------------------------------
// Editable sources
// ---------------------------------------------------------------------------

/// Sources that can be modified (excludes PolicySettings, FlagSettings,
/// Command, CliArg, Session).
const EDITABLE_SOURCES: [PermissionRuleSource; 3] = [
    PermissionRuleSource::UserSettings,
    PermissionRuleSource::ProjectSettings,
    PermissionRuleSource::LocalSettings,
];

/// A permission rule whose source is guaranteed to be editable.
///
/// In the TypeScript original this is an intersection type
/// (`PermissionRule & { source: EditableSettingSource }`); here we wrap the
/// rule and validate the source at construction time.
#[derive(Debug, Clone)]
pub struct PermissionRuleFromEditableSettings {
    pub inner: PermissionRule,
}

impl PermissionRuleFromEditableSettings {
    /// Attempt to wrap a [`PermissionRule`] as editable.
    /// Returns `None` if the source is not one of the editable sources.
    pub fn new(rule: PermissionRule) -> Option<Self> {
        if EDITABLE_SOURCES.contains(&rule.source) {
            Some(Self { inner: rule })
        } else {
            None
        }
    }
}

// ---------------------------------------------------------------------------
// Managed-only gate
// ---------------------------------------------------------------------------

/// Returns `true` if `allowManagedPermissionRulesOnly` is enabled in policy
/// settings. When enabled, only permission rules from managed settings are
/// respected.
pub fn should_allow_managed_permission_rules_only(provider: &dyn SettingsProvider) -> bool {
    provider.allow_managed_permission_rules_only()
}

/// Returns `true` if "always allow" options should be shown in permission
/// prompts. Hidden when managed-only mode is active.
pub fn should_show_always_allow_options(provider: &dyn SettingsProvider) -> bool {
    !should_allow_managed_permission_rules_only(provider)
}

// ---------------------------------------------------------------------------
// JSON -> rules conversion
// ---------------------------------------------------------------------------

/// Convert a parsed settings JSON value into an array of [`PermissionRule`].
///
/// The `permissions` key is expected to contain `"allow"`, `"deny"`, and
/// `"ask"` arrays of rule strings.
fn settings_json_to_rules(
    data: Option<&serde_json::Value>,
    source: &PermissionRuleSource,
) -> Vec<PermissionRule> {
    let data = match data {
        Some(d) => d,
        None => return Vec::new(),
    };
    let permissions = match data.get("permissions").and_then(|v| v.as_object()) {
        Some(obj) => obj,
        None => return Vec::new(),
    };

    let mut rules = Vec::new();
    for &behavior in &SUPPORTED_RULE_BEHAVIORS {
        let key = behavior_key(behavior);
        if let Some(arr) = permissions.get(key).and_then(|v| v.as_array()) {
            for rule_string in arr {
                if let Some(s) = rule_string.as_str() {
                    rules.push(PermissionRule {
                        source: source.clone(),
                        rule_behavior: behavior,
                        rule_value: permission_rule_value_from_string(s),
                    });
                }
            }
        }
    }
    rules
}

// ---------------------------------------------------------------------------
// Load all rules from disk
// ---------------------------------------------------------------------------

/// Load all permission rules from all relevant sources (managed and project
/// settings). If `allowManagedPermissionRulesOnly` is set, only policy
/// settings rules are returned.
pub fn load_all_permission_rules_from_disk(provider: &dyn SettingsProvider) -> Vec<PermissionRule> {
    if should_allow_managed_permission_rules_only(provider) {
        return get_permission_rules_for_source(provider, &PermissionRuleSource::PolicySettings);
    }
    let mut rules = Vec::new();
    for source in provider.enabled_sources() {
        rules.extend(get_permission_rules_for_source(provider, &source));
    }
    rules
}

/// Load permission rules from a single source.
pub fn get_permission_rules_for_source(
    provider: &dyn SettingsProvider,
    source: &PermissionRuleSource,
) -> Vec<PermissionRule> {
    let data = provider.settings_for_source(source);
    settings_json_to_rules(data.as_ref(), source)
}

// ---------------------------------------------------------------------------
// Delete rule from settings
// ---------------------------------------------------------------------------

/// Delete a rule from the appropriate settings file.
///
/// Normalizes raw settings entries via roundtrip parse-serialize so legacy
/// names (e.g. `"KillShell"`) match their canonical form (`"TaskStop"`).
///
/// Returns `true` on success, `false` if the rule was not found, the source
/// is not editable, or the update failed.
pub fn delete_permission_rule_from_settings(
    provider: &dyn SettingsProvider,
    rule: &PermissionRuleFromEditableSettings,
) -> bool {
    let inner = &rule.inner;

    // Runtime guard: source must be editable
    if !EDITABLE_SOURCES.contains(&inner.source) {
        return false;
    }

    let rule_string = permission_rule_value_to_string(&inner.rule_value);
    let settings_data = match provider.settings_for_source(&inner.source) {
        Some(d) => d,
        None => return false,
    };

    let permissions = match settings_data.get("permissions").and_then(|v| v.as_object()) {
        Some(obj) => obj.clone(),
        None => return false,
    };

    let bkey = behavior_key(inner.rule_behavior);
    let behavior_array = match permissions.get(bkey).and_then(|v| v.as_array()) {
        Some(arr) => arr.clone(),
        None => return false,
    };

    // Normalize a raw settings entry through roundtrip parse -> serialize
    // so that legacy names resolve to their canonical form.
    let normalize_entry = |raw: &str| -> String {
        permission_rule_value_to_string(&permission_rule_value_from_string(raw))
    };

    // Check that the rule actually exists in the array
    if !behavior_array.iter().any(|item| {
        item.as_str()
            .map(|s| normalize_entry(s) == rule_string)
            .unwrap_or(false)
    }) {
        return false;
    }

    // Build the updated array with the matching entry removed
    let filtered: Vec<serde_json::Value> = behavior_array
        .iter()
        .filter(|item| {
            item.as_str()
                .map(|s| normalize_entry(s) != rule_string)
                .unwrap_or(true)
        })
        .cloned()
        .collect();

    // Reconstruct the full permissions object, preserving unrecognized keys
    let filtered_value = serde_json::Value::Array(filtered);
    let mut updated_permissions = serde_json::Map::new();
    for (k, v) in &permissions {
        if k == bkey {
            updated_permissions.insert(k.clone(), filtered_value.clone());
        } else {
            updated_permissions.insert(k.clone(), v.clone());
        }
    }

    // Reconstruct the full settings object, preserving keys outside "permissions"
    let mut updated_settings = match settings_data.as_object() {
        Some(obj) => obj.clone(),
        None => serde_json::Map::new(),
    };
    updated_settings.insert(
        "permissions".to_string(),
        serde_json::Value::Object(updated_permissions),
    );

    provider
        .update_settings(&inner.source, &serde_json::Value::Object(updated_settings))
        .is_ok()
}

// ---------------------------------------------------------------------------
// Add rules to settings
// ---------------------------------------------------------------------------

/// Return an empty settings JSON with just a `permissions` object.
fn empty_permission_settings_json() -> serde_json::Value {
    serde_json::json!({ "permissions": {} })
}

/// Add new permission rules to the settings for the given editable source.
///
/// If `allowManagedPermissionRulesOnly` is enabled, does not persist new
/// permission rules. Returns `true` on success (including when all rules are
/// duplicates and nothing needs to be written). Returns `false` if the source
/// is not editable or the write failed.
pub fn add_permission_rules_to_settings(
    provider: &dyn SettingsProvider,
    rule_values: &[PermissionRuleValue],
    rule_behavior: PermissionBehavior,
    source: &PermissionRuleSource,
) -> bool {
    // When managed-only mode is active, refuse to persist new rules
    if should_allow_managed_permission_rules_only(provider) {
        return false;
    }

    // Nothing to add
    if rule_values.is_empty() {
        return true;
    }

    // Only editable sources may be written
    if !EDITABLE_SOURCES.contains(source) {
        return false;
    }

    let rule_strings: Vec<String> = rule_values
        .iter()
        .map(permission_rule_value_to_string)
        .collect();

    // Try normal (validated) settings first; fall back to lenient read so that
    // validation errors in unrelated fields (e.g. hooks) don't cause us to
    // lose existing permission rules.
    let settings_data = provider
        .settings_for_source(source)
        .or_else(|| provider.settings_for_source_lenient(source))
        .unwrap_or_else(empty_permission_settings_json);

    // Ensure a `permissions` object exists
    let existing_permissions = settings_data
        .get("permissions")
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();

    let bkey = behavior_key(rule_behavior);
    let existing_rules = existing_permissions
        .get(bkey)
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    // Build a set of normalized existing rules so we can skip duplicates.
    // Normalization round-trips through parse -> serialize so legacy tool
    // names resolve to canonical forms.
    let existing_rules_set: HashSet<String> = existing_rules
        .iter()
        .filter_map(|v| v.as_str())
        .map(|raw| permission_rule_value_to_string(&permission_rule_value_from_string(raw)))
        .collect();

    let new_rules: Vec<String> = rule_strings
        .iter()
        .filter(|rule| !existing_rules_set.contains(*rule))
        .cloned()
        .collect();

    // All rules were duplicates -- nothing to write
    if new_rules.is_empty() {
        return true;
    }

    // Merge new rules into the existing array
    let merged_array: Vec<serde_json::Value> = existing_rules
        .iter()
        .cloned()
        .chain(
            new_rules
                .iter()
                .map(|s| serde_json::Value::String(s.clone())),
        )
        .collect();

    // Reconstruct the full permissions object, preserving unrecognized keys
    let mut updated_permissions = existing_permissions.clone();
    updated_permissions.insert(bkey.to_string(), serde_json::Value::Array(merged_array));

    // Reconstruct the full settings object, preserving keys outside "permissions"
    let mut updated_settings = match settings_data.as_object() {
        Some(obj) => obj.clone(),
        None => serde_json::Map::new(),
    };
    updated_settings.insert(
        "permissions".to_string(),
        serde_json::Value::Object(updated_permissions),
    );

    provider
        .update_settings(source, &serde_json::Value::Object(updated_settings))
        .is_ok()
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Mutex;

    /// In-memory settings provider for unit tests.
    struct MockSettingsProvider {
        data: Mutex<HashMap<String, serde_json::Value>>,
        enabled: Vec<PermissionRuleSource>,
        managed_only: bool,
    }

    impl MockSettingsProvider {
        fn new(enabled: Vec<PermissionRuleSource>) -> Self {
            Self {
                data: Mutex::new(HashMap::new()),
                enabled,
                managed_only: false,
            }
        }

        fn with_managed_only(enabled: Vec<PermissionRuleSource>) -> Self {
            Self {
                data: Mutex::new(HashMap::new()),
                enabled,
                managed_only: true,
            }
        }

        fn insert(&self, source: &PermissionRuleSource, value: serde_json::Value) {
            let key = format!("{:?}", source);
            self.data.lock().unwrap().insert(key, value);
        }
    }

    fn source_key(source: &PermissionRuleSource) -> String {
        format!("{:?}", source)
    }

    impl SettingsProvider for MockSettingsProvider {
        fn file_path_for_source(&self, source: &PermissionRuleSource) -> Option<String> {
            Some(format!("/mock/{:?}.json", source))
        }

        fn settings_for_source(&self, source: &PermissionRuleSource) -> Option<serde_json::Value> {
            let key = source_key(source);
            self.data.lock().unwrap().get(&key).cloned()
        }

        fn settings_for_source_lenient(
            &self,
            source: &PermissionRuleSource,
        ) -> Option<serde_json::Value> {
            self.settings_for_source(source)
        }

        fn update_settings(
            &self,
            source: &PermissionRuleSource,
            data: &serde_json::Value,
        ) -> Result<(), String> {
            let key = source_key(source);
            self.data.lock().unwrap().insert(key, data.clone());
            Ok(())
        }

        fn enabled_sources(&self) -> Vec<PermissionRuleSource> {
            self.enabled.clone()
        }

        fn allow_managed_permission_rules_only(&self) -> bool {
            self.managed_only
        }
    }

    // -- settings_json_to_rules -------------------------------------------------

    #[test]
    fn test_settings_json_to_rules_empty() {
        let rules = settings_json_to_rules(None, &PermissionRuleSource::UserSettings);
        assert!(rules.is_empty());
    }

    #[test]
    fn test_settings_json_to_rules_no_permissions_key() {
        let data = serde_json::json!({ "other": true });
        let rules = settings_json_to_rules(Some(&data), &PermissionRuleSource::UserSettings);
        assert!(rules.is_empty());
    }

    #[test]
    fn test_settings_json_to_rules_with_rules() {
        let data = serde_json::json!({
            "permissions": {
                "allow": ["Bash", "Read"],
                "deny": ["Write"],
            }
        });
        let rules = settings_json_to_rules(Some(&data), &PermissionRuleSource::UserSettings);
        assert_eq!(rules.len(), 3);
        assert_eq!(rules[0].rule_behavior, PermissionBehavior::Allow);
        assert_eq!(rules[0].rule_value.tool_name, "Bash");
        assert_eq!(rules[1].rule_value.tool_name, "Read");
        assert_eq!(rules[2].rule_behavior, PermissionBehavior::Deny);
        assert_eq!(rules[2].rule_value.tool_name, "Write");
    }

    // -- load_all_permission_rules_from_disk ------------------------------------

    #[test]
    fn test_load_all_permission_rules_from_disk() {
        let provider = MockSettingsProvider::new(vec![
            PermissionRuleSource::UserSettings,
            PermissionRuleSource::ProjectSettings,
        ]);
        provider.insert(
            &PermissionRuleSource::UserSettings,
            serde_json::json!({ "permissions": { "allow": ["Bash"] } }),
        );
        provider.insert(
            &PermissionRuleSource::ProjectSettings,
            serde_json::json!({ "permissions": { "deny": ["Write"] } }),
        );

        let rules = load_all_permission_rules_from_disk(&provider);
        assert_eq!(rules.len(), 2);
    }

    #[test]
    fn test_managed_only_returns_policy_rules_only() {
        let provider = MockSettingsProvider::with_managed_only(vec![
            PermissionRuleSource::PolicySettings,
            PermissionRuleSource::UserSettings,
        ]);
        provider.insert(
            &PermissionRuleSource::PolicySettings,
            serde_json::json!({ "permissions": { "allow": ["Read"] } }),
        );
        provider.insert(
            &PermissionRuleSource::UserSettings,
            serde_json::json!({ "permissions": { "allow": ["Bash"] } }),
        );

        let rules = load_all_permission_rules_from_disk(&provider);
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0].source, PermissionRuleSource::PolicySettings);
    }

    // -- should_show_always_allow_options ---------------------------------------

    #[test]
    fn test_should_show_always_allow_options() {
        let provider = MockSettingsProvider::new(vec![]);
        assert!(should_show_always_allow_options(&provider));

        let provider_managed = MockSettingsProvider::with_managed_only(vec![]);
        assert!(!should_show_always_allow_options(&provider_managed));
    }

    // -- add_permission_rules_to_settings ---------------------------------------

    #[test]
    fn test_add_permission_rules_to_settings() {
        let provider = MockSettingsProvider::new(vec![PermissionRuleSource::UserSettings]);
        provider.insert(
            &PermissionRuleSource::UserSettings,
            serde_json::json!({ "permissions": { "allow": ["Bash"] } }),
        );

        let new_rules = vec![PermissionRuleValue {
            tool_name: "Read".to_string(),
            rule_content: None,
        }];

        let result = add_permission_rules_to_settings(
            &provider,
            &new_rules,
            PermissionBehavior::Allow,
            &PermissionRuleSource::UserSettings,
        );
        assert!(result);

        let updated = provider
            .settings_for_source(&PermissionRuleSource::UserSettings)
            .unwrap();
        let allow = updated["permissions"]["allow"].as_array().unwrap();
        assert_eq!(allow.len(), 2);
        assert!(allow.iter().any(|v| v.as_str() == Some("Read")));
    }

    #[test]
    fn test_add_duplicate_rules_is_noop() {
        let provider = MockSettingsProvider::new(vec![PermissionRuleSource::UserSettings]);
        provider.insert(
            &PermissionRuleSource::UserSettings,
            serde_json::json!({ "permissions": { "allow": ["Bash"] } }),
        );

        let dup = vec![PermissionRuleValue {
            tool_name: "Bash".to_string(),
            rule_content: None,
        }];

        let result = add_permission_rules_to_settings(
            &provider,
            &dup,
            PermissionBehavior::Allow,
            &PermissionRuleSource::UserSettings,
        );
        assert!(result);

        let updated = provider
            .settings_for_source(&PermissionRuleSource::UserSettings)
            .unwrap();
        let allow = updated["permissions"]["allow"].as_array().unwrap();
        assert_eq!(allow.len(), 1);
    }

    #[test]
    fn test_add_rules_blocked_by_managed_only() {
        let provider =
            MockSettingsProvider::with_managed_only(vec![PermissionRuleSource::UserSettings]);

        let rules = vec![PermissionRuleValue {
            tool_name: "Bash".to_string(),
            rule_content: None,
        }];

        let result = add_permission_rules_to_settings(
            &provider,
            &rules,
            PermissionBehavior::Allow,
            &PermissionRuleSource::UserSettings,
        );
        assert!(!result);
    }

    #[test]
    fn test_add_rules_to_non_editable_source_is_false() {
        let provider = MockSettingsProvider::new(vec![]);
        let rules = vec![PermissionRuleValue {
            tool_name: "Bash".to_string(),
            rule_content: None,
        }];
        let result = add_permission_rules_to_settings(
            &provider,
            &rules,
            PermissionBehavior::Allow,
            &PermissionRuleSource::PolicySettings,
        );
        assert!(!result);
    }

    #[test]
    fn test_add_rules_empty_input_returns_true() {
        let provider = MockSettingsProvider::new(vec![]);
        let result = add_permission_rules_to_settings(
            &provider,
            &[],
            PermissionBehavior::Allow,
            &PermissionRuleSource::UserSettings,
        );
        assert!(result);
    }

    #[test]
    fn test_add_rules_with_content() {
        let provider = MockSettingsProvider::new(vec![PermissionRuleSource::ProjectSettings]);

        let rules = vec![PermissionRuleValue {
            tool_name: "Bash".to_string(),
            rule_content: Some("npm install".to_string()),
        }];

        let result = add_permission_rules_to_settings(
            &provider,
            &rules,
            PermissionBehavior::Allow,
            &PermissionRuleSource::ProjectSettings,
        );
        assert!(result);

        let updated = provider
            .settings_for_source(&PermissionRuleSource::ProjectSettings)
            .unwrap();
        let allow = updated["permissions"]["allow"].as_array().unwrap();
        assert_eq!(allow.len(), 1);
        assert_eq!(allow[0].as_str(), Some("Bash(npm install)"));
    }

    #[test]
    fn test_add_rules_preserves_other_keys() {
        let provider = MockSettingsProvider::new(vec![PermissionRuleSource::UserSettings]);
        provider.insert(
            &PermissionRuleSource::UserSettings,
            serde_json::json!({
                "permissions": { "allow": ["Bash"] },
                "customKey": "customValue"
            }),
        );

        let rules = vec![PermissionRuleValue {
            tool_name: "Read".to_string(),
            rule_content: None,
        }];

        let result = add_permission_rules_to_settings(
            &provider,
            &rules,
            PermissionBehavior::Allow,
            &PermissionRuleSource::UserSettings,
        );
        assert!(result);

        let updated = provider
            .settings_for_source(&PermissionRuleSource::UserSettings)
            .unwrap();
        assert_eq!(updated["customKey"].as_str(), Some("customValue"));
        assert_eq!(updated["permissions"]["allow"].as_array().unwrap().len(), 2);
    }

    // -- delete_permission_rule_from_settings -----------------------------------

    #[test]
    fn test_delete_permission_rule_from_settings() {
        let provider = MockSettingsProvider::new(vec![PermissionRuleSource::UserSettings]);
        provider.insert(
            &PermissionRuleSource::UserSettings,
            serde_json::json!({
                "permissions": { "allow": ["Bash", "Read"] }
            }),
        );

        let rule = PermissionRuleFromEditableSettings::new(PermissionRule {
            source: PermissionRuleSource::UserSettings,
            rule_behavior: PermissionBehavior::Allow,
            rule_value: PermissionRuleValue {
                tool_name: "Bash".to_string(),
                rule_content: None,
            },
        })
        .unwrap();

        let result = delete_permission_rule_from_settings(&provider, &rule);
        assert!(result);

        let updated = provider
            .settings_for_source(&PermissionRuleSource::UserSettings)
            .unwrap();
        let allow = updated["permissions"]["allow"].as_array().unwrap();
        assert_eq!(allow.len(), 1);
        assert_eq!(allow[0].as_str(), Some("Read"));
    }

    #[test]
    fn test_delete_rule_not_found_returns_false() {
        let provider = MockSettingsProvider::new(vec![PermissionRuleSource::UserSettings]);
        provider.insert(
            &PermissionRuleSource::UserSettings,
            serde_json::json!({ "permissions": { "allow": ["Read"] } }),
        );

        let rule = PermissionRuleFromEditableSettings::new(PermissionRule {
            source: PermissionRuleSource::UserSettings,
            rule_behavior: PermissionBehavior::Allow,
            rule_value: PermissionRuleValue {
                tool_name: "Bash".to_string(),
                rule_content: None,
            },
        })
        .unwrap();

        assert!(!delete_permission_rule_from_settings(&provider, &rule));
    }

    #[test]
    fn test_delete_from_non_editable_source_is_none() {
        let rule = PermissionRule {
            source: PermissionRuleSource::PolicySettings,
            rule_behavior: PermissionBehavior::Allow,
            rule_value: PermissionRuleValue {
                tool_name: "Bash".to_string(),
                rule_content: None,
            },
        };
        assert!(PermissionRuleFromEditableSettings::new(rule).is_none());
    }

    #[test]
    fn test_delete_normalizes_legacy_names() {
        let provider = MockSettingsProvider::new(vec![PermissionRuleSource::UserSettings]);
        // Store a legacy tool name in settings
        provider.insert(
            &PermissionRuleSource::UserSettings,
            serde_json::json!({ "permissions": { "allow": ["KillShell"] } }),
        );

        // Delete using the canonical name "TaskStop"
        let rule = PermissionRuleFromEditableSettings::new(PermissionRule {
            source: PermissionRuleSource::UserSettings,
            rule_behavior: PermissionBehavior::Allow,
            rule_value: PermissionRuleValue {
                tool_name: "TaskStop".to_string(),
                rule_content: None,
            },
        })
        .unwrap();

        let result = delete_permission_rule_from_settings(&provider, &rule);
        assert!(result);

        let updated = provider
            .settings_for_source(&PermissionRuleSource::UserSettings)
            .unwrap();
        let allow = updated["permissions"]["allow"].as_array().unwrap();
        assert!(allow.is_empty());
    }

    #[test]
    fn test_delete_preserves_other_behaviors() {
        let provider = MockSettingsProvider::new(vec![PermissionRuleSource::UserSettings]);
        provider.insert(
            &PermissionRuleSource::UserSettings,
            serde_json::json!({
                "permissions": { "allow": ["Bash", "Read"], "deny": ["Write"] }
            }),
        );

        let rule = PermissionRuleFromEditableSettings::new(PermissionRule {
            source: PermissionRuleSource::UserSettings,
            rule_behavior: PermissionBehavior::Allow,
            rule_value: PermissionRuleValue {
                tool_name: "Bash".to_string(),
                rule_content: None,
            },
        })
        .unwrap();

        let result = delete_permission_rule_from_settings(&provider, &rule);
        assert!(result);

        let updated = provider
            .settings_for_source(&PermissionRuleSource::UserSettings)
            .unwrap();
        let allow = updated["permissions"]["allow"].as_array().unwrap();
        assert_eq!(allow.len(), 1);
        assert_eq!(allow[0].as_str(), Some("Read"));
        let deny = updated["permissions"]["deny"].as_array().unwrap();
        assert_eq!(deny.len(), 1);
        assert_eq!(deny[0].as_str(), Some("Write"));
    }
}
