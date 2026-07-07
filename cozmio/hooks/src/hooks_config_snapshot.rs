//! Hooks configuration snapshot management.
//!
//! Captures the effective hooks configuration at startup and provides
//! read access throughout the session. Policy settings (managed / enterprise)
//! take precedence over user / project / local settings.

use std::collections::HashMap;
use std::sync::RwLock;

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// A single hook command definition.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum HookCommand {
    #[serde(rename = "command")]
    Command {
        command: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        shell: Option<String>,
        #[serde(rename = "if", skip_serializing_if = "Option::is_none")]
        condition: Option<String>,
    },
    #[serde(rename = "prompt")]
    Prompt {
        prompt: String,
        #[serde(rename = "if", skip_serializing_if = "Option::is_none")]
        condition: Option<String>,
    },
    #[serde(rename = "agent")]
    Agent {
        prompt: String,
        #[serde(rename = "if", skip_serializing_if = "Option::is_none")]
        condition: Option<String>,
    },
    #[serde(rename = "http")]
    Http {
        url: String,
        #[serde(rename = "if", skip_serializing_if = "Option::is_none")]
        condition: Option<String>,
    },
}

/// A matcher entry within a hook event, grouping related hooks.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HookMatcher {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matcher: Option<String>,
    pub hooks: Vec<HookCommand>,
}

/// Hooks settings keyed by event name (e.g. "PreToolUse", "SessionStart").
pub type HooksSettings = HashMap<String, Vec<HookMatcher>>;

/// Policy-level settings that affect hook visibility.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct PolicySettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disable_all_hooks: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allow_managed_hooks_only: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hooks: Option<HooksSettings>,
}

/// Merged (deprecated-style) settings that combine user/project/local sources.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct MergedSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disable_all_hooks: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hooks: Option<HooksSettings>,
}

// ---------------------------------------------------------------------------
// Settings provider trait
// ---------------------------------------------------------------------------

/// Abstraction over settings access so the actual implementation can be
/// injected (production reads from disk, tests use stubs).
pub trait SettingsProvider: Send + Sync + 'static {
    /// Return policy (managed / enterprise) settings.
    fn policy_settings(&self) -> Option<PolicySettings>;

    /// Return the merged (deprecated-style) settings from all sources.
    fn merged_settings(&self) -> MergedSettings;

    /// Whether the given customization surface is restricted to plugins only.
    fn is_restricted_to_plugin_only(&self, surface: &str) -> bool;

    /// Invalidate any cached settings so the next read goes to disk.
    fn reset_cache(&self);

    /// Reset SDK init state (test utility).
    fn reset_sdk_init_state(&self);
}

// ---------------------------------------------------------------------------
// Global state
// ---------------------------------------------------------------------------

static SETTINGS_PROVIDER: Lazy<RwLock<Option<Box<dyn SettingsProvider>>>> =
    Lazy::new(|| RwLock::new(None));

static SNAPSHOT: Lazy<RwLock<Option<HooksSettings>>> = Lazy::new(|| RwLock::new(None));

// ---------------------------------------------------------------------------
// Internal logic
// ---------------------------------------------------------------------------

/// Determine the effective hooks from all allowed sources, respecting policy.
fn get_hooks_from_allowed_sources() -> HooksSettings {
    let provider_guard = SETTINGS_PROVIDER
        .read()
        .expect("settings provider lock poisoned");
    let provider = match provider_guard.as_ref() {
        Some(p) => p,
        None => return HooksSettings::new(),
    };

    let policy = provider.policy_settings();

    // If managed settings disables all hooks, return empty.
    if policy
        .as_ref()
        .and_then(|p| p.disable_all_hooks)
        .unwrap_or(false)
    {
        return HooksSettings::new();
    }

    // If allowManagedHooksOnly is set in managed settings, only use managed hooks.
    if policy
        .as_ref()
        .and_then(|p| p.allow_managed_hooks_only)
        .unwrap_or(false)
    {
        return policy
            .and_then(|p| p.hooks)
            .unwrap_or_default();
    }

    // strictPluginOnlyCustomization: block user/project/local settings hooks.
    if provider.is_restricted_to_plugin_only("hooks") {
        return policy
            .and_then(|p| p.hooks)
            .unwrap_or_default();
    }

    let merged = provider.merged_settings();

    // If disableAllHooks is set in non-managed settings, only managed hooks still run.
    if merged.disable_all_hooks.unwrap_or(false) {
        return policy
            .and_then(|p| p.hooks)
            .unwrap_or_default();
    }

    // Otherwise, use all hooks (merged from all sources) — backwards compatible.
    merged.hooks.unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Install the settings provider used by the snapshot module.
///
/// Must be called once during application startup.
pub fn set_settings_provider(provider: Box<dyn SettingsProvider>) {
    let mut guard = SETTINGS_PROVIDER
        .write()
        .expect("settings provider lock poisoned");
    *guard = Some(provider);
}

/// Check if only managed hooks should run.
///
/// This is true when:
/// - `policySettings` has `allow_managed_hooks_only: true`, OR
/// - `disable_all_hooks` is set in non-managed settings (non-managed settings
///   cannot disable managed hooks, so they effectively become managed-only).
pub fn should_allow_managed_hooks_only() -> bool {
    let provider_guard = SETTINGS_PROVIDER
        .read()
        .expect("settings provider lock poisoned");
    let provider = match provider_guard.as_ref() {
        Some(p) => p,
        None => return false,
    };

    let policy = provider.policy_settings();

    if policy
        .as_ref()
        .and_then(|p| p.allow_managed_hooks_only)
        .unwrap_or(false)
    {
        return true;
    }

    // If disableAllHooks is set but NOT from managed settings,
    // treat as managed-only (non-managed hooks disabled, managed hooks still run).
    let merged = provider.merged_settings();
    if merged.disable_all_hooks.unwrap_or(false)
        && policy
            .and_then(|p| p.disable_all_hooks)
            .unwrap_or(false)
            == false
    {
        return true;
    }

    false
}

/// Check if all hooks (including managed) should be disabled.
///
/// This is only true when managed/policy settings has
/// `disable_all_hooks: true`. When `disable_all_hooks` is set in
/// non-managed settings, managed hooks still run.
pub fn should_disable_all_hooks_including_managed() -> bool {
    let provider_guard = SETTINGS_PROVIDER
        .read()
        .expect("settings provider lock poisoned");
    match provider_guard.as_ref() {
        Some(p) => p
            .policy_settings()
            .and_then(|ps| ps.disable_all_hooks)
            .unwrap_or(false),
        None => false,
    }
}

/// Capture a snapshot of the current hooks configuration.
///
/// Should be called once during application startup. Respects the
/// `allow_managed_hooks_only` setting.
pub fn capture_hooks_config_snapshot() {
    let hooks = get_hooks_from_allowed_sources();
    let mut guard = SNAPSHOT.write().expect("snapshot lock poisoned");
    *guard = Some(hooks);
}

/// Update the hooks configuration snapshot.
///
/// Should be called when hooks are modified through settings. Invalidates
/// the settings cache so stale data is not used.
pub fn update_hooks_config_snapshot() {
    {
        let provider_guard = SETTINGS_PROVIDER
            .read()
            .expect("settings provider lock poisoned");
        if let Some(ref provider) = *provider_guard {
            provider.reset_cache();
        }
    }
    let hooks = get_hooks_from_allowed_sources();
    let mut guard = SNAPSHOT.write().expect("snapshot lock poisoned");
    *guard = Some(hooks);
}

/// Get the current hooks configuration from the snapshot.
///
/// Falls back to capturing a fresh snapshot if none exists yet.
pub fn get_hooks_config_from_snapshot() -> Option<HooksSettings> {
    {
        let guard = SNAPSHOT.read().expect("snapshot lock poisoned");
        if guard.is_some() {
            return guard.clone();
        }
    }
    // No snapshot yet — capture one lazily.
    capture_hooks_config_snapshot();
    let guard = SNAPSHOT.read().expect("snapshot lock poisoned");
    guard.clone()
}

/// Reset the hooks configuration snapshot (useful for testing).
///
/// Also resets SDK init state to prevent test pollution.
pub fn reset_hooks_config_snapshot() {
    {
        let provider_guard = SETTINGS_PROVIDER
            .read()
            .expect("settings provider lock poisoned");
        if let Some(ref provider) = *provider_guard {
            provider.reset_sdk_init_state();
        }
    }
    let mut guard = SNAPSHOT.write().expect("snapshot lock poisoned");
    *guard = None;
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// A stub settings provider for testing.
    struct StubProvider {
        policy: Option<PolicySettings>,
        merged: MergedSettings,
        restricted_surfaces: Vec<String>,
        cache_resets: std::sync::atomic::AtomicUsize,
        sdk_init_resets: std::sync::atomic::AtomicUsize,
    }

    impl StubProvider {
        fn new() -> Self {
            Self {
                policy: None,
                merged: MergedSettings::default(),
                restricted_surfaces: Vec::new(),
                cache_resets: std::sync::atomic::AtomicUsize::new(0),
                sdk_init_resets: std::sync::atomic::AtomicUsize::new(0),
            }
        }
    }

    impl SettingsProvider for StubProvider {
        fn policy_settings(&self) -> Option<PolicySettings> {
            self.policy.clone()
        }

        fn merged_settings(&self) -> MergedSettings {
            self.merged.clone()
        }

        fn is_restricted_to_plugin_only(&self, surface: &str) -> bool {
            self.restricted_surfaces.iter().any(|s| s == surface)
        }

        fn reset_cache(&self) {
            self.cache_resets.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }

        fn reset_sdk_init_state(&self) {
            self.sdk_init_resets.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    }

    fn setup_stub() -> Box<StubProvider> {
        Box::new(StubProvider::new())
    }

    fn reset_globals() {
        {
            let mut snap = SNAPSHOT.write().expect("lock");
            *snap = None;
        }
    }

    #[test]
    fn policy_disable_all_hooks_returns_empty() {
        reset_globals();
        let mut stub = setup_stub();
        stub.policy = Some(PolicySettings {
            disable_all_hooks: Some(true),
            ..Default::default()
        });
        set_settings_provider(stub);
        capture_hooks_config_snapshot();
        let result = get_hooks_config_from_snapshot();
        assert!(result.is_some());
        assert!(result.unwrap().is_empty());
    }

    #[test]
    fn allow_managed_hooks_only_returns_managed_hooks() {
        reset_globals();
        let mut hooks = HooksSettings::new();
        hooks.insert("PreToolUse".into(), vec![]);
        let mut stub = setup_stub();
        stub.policy = Some(PolicySettings {
            allow_managed_hooks_only: Some(true),
            hooks: Some(hooks.clone()),
            ..Default::default()
        });
        set_settings_provider(stub);
        capture_hooks_config_snapshot();
        let result = get_hooks_config_from_snapshot();
        assert!(result.is_some());
        assert!(result.unwrap().contains_key("PreToolUse"));
    }

    #[test]
    fn should_allow_managed_hooks_only_when_policy_set() {
        reset_globals();
        let mut stub = setup_stub();
        stub.policy = Some(PolicySettings {
            allow_managed_hooks_only: Some(true),
            ..Default::default()
        });
        set_settings_provider(stub);
        assert!(should_allow_managed_hooks_only());
    }

    #[test]
    fn should_disable_all_hooks_including_managed() {
        reset_globals();
        let mut stub = setup_stub();
        stub.policy = Some(PolicySettings {
            disable_all_hooks: Some(true),
            ..Default::default()
        });
        set_settings_provider(stub);
        assert!(should_disable_all_hooks_including_managed());
    }

    #[test]
    fn merged_hooks_returned_when_no_restrictions() {
        reset_globals();
        let mut hooks = HooksSettings::new();
        hooks.insert("Stop".into(), vec![]);
        let mut stub = setup_stub();
        stub.merged = MergedSettings {
            hooks: Some(hooks.clone()),
            ..Default::default()
        };
        set_settings_provider(stub);
        capture_hooks_config_snapshot();
        let result = get_hooks_config_from_snapshot();
        assert!(result.is_some());
        assert!(result.unwrap().contains_key("Stop"));
    }

    #[test]
    fn reset_clears_snapshot() {
        reset_globals();
        let stub = setup_stub();
        set_settings_provider(stub);
        capture_hooks_config_snapshot();
        reset_hooks_config_snapshot();
        let guard = SNAPSHOT.read().expect("lock");
        assert!(guard.is_none());
    }
}
