//! Permissions loader: read/write permission rules from disk settings.
//!
//! Translated from `permissionsLoader.ts`. Provides functions that load all
//! permission rules from enabled settings sources, and add/delete individual
//! rules from editable settings files.

use std::collections::HashSet;

use super::permission_types::{
    PermissionBehavior, PermissionRule, PermissionRuleSource, PermissionRuleValue,
};
use super::permission_setup_modes::apply_permission_update;
use super::permission_rule_parser::{
    permission_rule_value_from_string, permission_rule_value_to_string,
};
use super::permissions_settings::{
    SettingsProvider, EDITABLE_SOURCES, should_allow_managed_permission_rules_only,
};

// ---------------------------------------------------------------------------
// Supported rule behaviors
// ---------------------------------------------------------------------------

const SUPPORTED_RULE_BEHAVIORS: [PermissionBehavior; 3] = [
    PermissionBehavior::Allow,
    PermissionBehavior::Deny,
    PermissionBehavior::Ask,
];

// ---------------------------------------------------------------------------
// JSON → rules conversion
// ---------------------------------------------------------------------------

/// Convert a parsed settings JSON value into an array of `PermissionRule`.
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
    for behavior in &SUPPORTED_RULE_BEHAVIORS {
        let key = match behavior {
            PermissionBehavior::Allow => "allow",
            PermissionBehavior::Deny => "deny",
            PermissionBehavior::Ask => "ask",
        };
        if let Some(arr) = permissions.get(key).and_then(|v| v.as_array()) {
            for rule_string in arr {
                if let Some(s) = rule_string.as_str() {
                    rules.push(PermissionRule {
                        source: source.clone(),
                        rule_behavior: *behavior,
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
pub fn load_all_permission_rules_from_disk(
    provider: &dyn SettingsProvider,
) -> Vec<PermissionRule> {
    if should_allow_managed_permission_rules_only(provider) {
        return get_permission_rules_for_source(provider, &PermissionRuleSource::PolicySettings);
    }
    let mut rules = Vec::new();
    for source in provider.enabled_sources() {
        rules.extend(get_permission_rules_for_source(provider, &source));
    }
    rules
}

/// Load permission rules from a specific source.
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
/// Normalizes raw settings entries via roundtrip parse→serialize so legacy
/// names (e.g. "KillShell") match their canonical form ("TaskStop").
///
/// Returns `true` on success, `false` if the rule was not found or the
/// update failed.
pub fn delete_permission_rule_from_settings(
    provider: &dyn SettingsProvider,
    rule: &PermissionRule,
) -> bool {
    if !EDITABLE_SOURCES.contains(&rule.source) {
        return false;
    }

    let rule_string = permission_rule_value_to_string(&rule.rule_value);
    let settings_data = match provider.settings_for_source(&rule.source) {
        Some(d) => d,
        None => return false,
    };

    let permissions = match settings_data.get("permissions").and_then(|v| v.as_object()) {
        Some(obj) => obj.clone(),
        None => return false,
    };

    let behavior_key = match rule.rule_behavior {
        PermissionBehavior::Allow => "allow",
        PermissionBehavior::Deny => "deny",
        PermissionBehavior::Ask => "ask",
    };

    let behavior_array = match permissions.get(behavior_key).and_then(|v| v.as_array()) {
        Some(arr) => arr.clone(),
        None => return false,
    };

    let normalize_entry = |raw: &str| -> String {
        permission_rule_value_to_string(&permission_rule_value_from_string(raw))
    };

    if !behavior_array
        .iter()
        .any(|raw| raw.as_str().map(|s| normalize_entry(s) == rule_string).unwrap_or(false))
    {
        return false;
    }

    let filtered: Vec<serde_json::Value> = behavior_array
        .iter()
        .filter(|raw| {
            raw.as_str()
                .map(|s| normalize_entry(s) != rule_string)
                .unwrap_or(true)
        })
        .cloned()
        .collect();

    let mut updated_permissions = serde_json::Map::new();
    for (k, v) in &permissions {
        if k == behavior_key {
            updated_permissions.insert(k.clone(), serde_json::Value::Array(filtered));
        } else {
            updated_permissions.insert(k.clone(), v.clone());
        }
    }

    let mut updated_settings = serde_json::Map::new();
    for (k, v) in settings_data.as_object().unwrap_or(&serde_json::Map::new()) {
        if k == "permissions" {
            updated_settings.insert(
                k.clone(),
                serde_json::Value::Object(updated_permissions.clone()),
            );
        } else {
            updated_settings.insert(k.clone(), v.clone());
        }
    }
    updated_settings.insert(
        "permissions".to_string(),
        serde_json::Value::Object(updated_permissions),
    );

    provider
        .update_settings(&rule.source, &serde_json::Value::Object(updated_settings))
        .is_ok()
}

// ---------------------------------------------------------------------------
// Add rules to settings
// ---------------------------------------------------------------------------

/// Add rules to the settings file for the given source.
///
/// If `allowManagedPermissionRulesOnly` is enabled, does not persist new
/// permission rules. Returns `true` on success.
pub fn add_permission_rules_to_settings(
    provider: &dyn SettingsProvider,
    rule_values: &[PermissionRuleValue],
    rule_behavior: PermissionBehavior,
    source: &PermissionRuleSource,
) -> bool {
    if should_allow_managed_permission_rules_only(provider) {
        return false;
    }
    if rule_values.is_empty() {
        return true;
    }

    let rule_strings: Vec<String> = rule_values
        .iter()
        .map(|rv| permission_rule_value_to_string(rv))
        .collect();

    // Try normal settings first; fall back to lenient; then empty.
    let settings_data = provider
        .settings_for_source(source)
        .or_else(|| provider.settings_for_source_lenient(source))
        .unwrap_or_else(|| serde_json::json!({ "permissions": {} }));

    let existing_permissions = settings_data
        .get("permissions")
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();

    let behavior_key = match rule_behavior {
        PermissionBehavior::Allow => "allow",
        PermissionBehavior::Deny => "deny",
        PermissionBehavior::Ask => "ask",
    };

    let existing_rules = existing_permissions
        .get(behavior_key)
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    // Normalize existing entries via roundtrip to match canonical names.
    let existing_rules_set: HashSet<String> = existing_rules
        .iter()
        .filter_map(|v| v.as_str())
        .map(|raw| {
            permission_rule_value_to_string(&permission_rule_value_from_string(raw))
        })
        .collect();

    let new_rules: Vec<String> = rule_strings
        .iter()
        .filter(|rule| !existing_rules_set.contains(*rule))
        .cloned()
        .collect();

    if new_rules.is_empty() {
        return true;
    }

    let merged_array: Vec<serde_json::Value> = existing_rules
        .iter()
        .chain(new_rules.iter().map(|s| serde_json::Value::String(s.clone())))
        .collect();

    let mut updated_permissions = existing_permissions.clone();
    updated_permissions.insert(
        behavior_key.to_string(),
        serde_json::Value::Array(merged_array),
    );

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
