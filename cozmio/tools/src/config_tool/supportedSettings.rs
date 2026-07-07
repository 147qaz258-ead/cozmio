//! Supported settings registry for the Config tool.
//!
//! Each setting has a source (global config or per-project settings),
//! a type, a description, optional valid options, and optional
//! validation/formatting hooks. In this Rust port the feature-gated
//! conditional settings are always included (no build-time feature flags).

use std::collections::HashMap;

use once_cell::sync::Lazy;

/// AppState keys that can be synced for immediate UI effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncableAppStateKey {
    Verbose,
    MainLoopModel,
    ThinkingEnabled,
}

impl SyncableAppStateKey {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Verbose => "verbose",
            Self::MainLoopModel => "mainLoopModel",
            Self::ThinkingEnabled => "thinkingEnabled",
        }
    }
}

/// Where a setting is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingSource {
    Global,
    Settings,
}

impl SettingSource {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Global => "global",
            Self::Settings => "settings",
        }
    }
}

/// Value type of a setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingType {
    Boolean,
    String,
}

/// Configuration for a single supported setting.
#[derive(Debug, Clone)]
pub struct SettingConfig {
    pub source: SettingSource,
    pub setting_type: SettingType,
    pub description: &'static str,
    /// Dot-separated path segments; defaults to the setting key split on '.'.
    pub path: Option<Vec<&'static str>>,
    /// Static list of valid option values.
    pub options: Option<Vec<&'static str>>,
    /// AppState key to sync on write for immediate UI effect.
    pub app_state_key: Option<SyncableAppStateKey>,
}

/// Build the supported-settings registry.
///
/// In the TS original, some entries are conditional on build-time
/// feature flags. In this Rust port, we include all entries unconditionally
/// since Tauri does not use Bun-style dead-code elimination.
pub fn supported_settings() -> HashMap<&'static str, SettingConfig> {
    let mut m = HashMap::new();

    m.insert(
        "theme",
        SettingConfig {
            source: SettingSource::Global,
            setting_type: SettingType::String,
            description: "Color theme for the UI",
            options: Some(vec!["dark", "light", "auto"]),
            path: None,
            app_state_key: None,
        },
    );

    m.insert(
        "editorMode",
        SettingConfig {
            source: SettingSource::Global,
            setting_type: SettingType::String,
            description: "Key binding mode",
            options: Some(vec!["default", "vim", "emacs"]),
            path: None,
            app_state_key: None,
        },
    );

    m.insert(
        "verbose",
        SettingConfig {
            source: SettingSource::Global,
            setting_type: SettingType::Boolean,
            description: "Show detailed debug output",
            options: None,
            path: None,
            app_state_key: Some(SyncableAppStateKey::Verbose),
        },
    );

    m.insert(
        "preferredNotifChannel",
        SettingConfig {
            source: SettingSource::Global,
            setting_type: SettingType::String,
            description: "Preferred notification channel",
            options: Some(vec!["auto", "iterm2", "terminal_bell", "iterm2_bell"]),
            path: None,
            app_state_key: None,
        },
    );

    m.insert(
        "autoCompactEnabled",
        SettingConfig {
            source: SettingSource::Global,
            setting_type: SettingType::Boolean,
            description: "Auto-compact when context is full",
            options: None,
            path: None,
            app_state_key: None,
        },
    );

    m.insert(
        "autoMemoryEnabled",
        SettingConfig {
            source: SettingSource::Settings,
            setting_type: SettingType::Boolean,
            description: "Enable auto-memory",
            options: None,
            path: None,
            app_state_key: None,
        },
    );

    m.insert(
        "autoDreamEnabled",
        SettingConfig {
            source: SettingSource::Settings,
            setting_type: SettingType::Boolean,
            description: "Enable background memory consolidation",
            options: None,
            path: None,
            app_state_key: None,
        },
    );

    m.insert(
        "fileCheckpointingEnabled",
        SettingConfig {
            source: SettingSource::Global,
            setting_type: SettingType::Boolean,
            description: "Enable file checkpointing for code rewind",
            options: None,
            path: None,
            app_state_key: None,
        },
    );

    m.insert(
        "showTurnDuration",
        SettingConfig {
            source: SettingSource::Global,
            setting_type: SettingType::Boolean,
            description: "Show turn duration message after responses",
            options: None,
            path: None,
            app_state_key: None,
        },
    );

    m.insert(
        "terminalProgressBarEnabled",
        SettingConfig {
            source: SettingSource::Global,
            setting_type: SettingType::Boolean,
            description: "Show OSC 9;4 progress indicator in supported terminals",
            options: None,
            path: None,
            app_state_key: None,
        },
    );

    m.insert(
        "todoFeatureEnabled",
        SettingConfig {
            source: SettingSource::Global,
            setting_type: SettingType::Boolean,
            description: "Enable todo/task tracking",
            options: None,
            path: None,
            app_state_key: None,
        },
    );

    m.insert(
        "model",
        SettingConfig {
            source: SettingSource::Settings,
            setting_type: SettingType::String,
            description: "Override the default model",
            options: Some(vec!["sonnet", "opus", "haiku"]),
            path: None,
            app_state_key: Some(SyncableAppStateKey::MainLoopModel),
        },
    );

    m.insert(
        "alwaysThinkingEnabled",
        SettingConfig {
            source: SettingSource::Settings,
            setting_type: SettingType::Boolean,
            description: "Enable extended thinking (false to disable)",
            options: None,
            path: None,
            app_state_key: Some(SyncableAppStateKey::ThinkingEnabled),
        },
    );

    m.insert(
        "permissions.defaultMode",
        SettingConfig {
            source: SettingSource::Settings,
            setting_type: SettingType::String,
            description: "Default permission mode for tool usage",
            options: Some(vec!["default", "plan", "acceptEdits", "dontAsk", "auto"]),
            path: Some(vec!["permissions", "defaultMode"]),
            app_state_key: None,
        },
    );

    m.insert(
        "language",
        SettingConfig {
            source: SettingSource::Settings,
            setting_type: SettingType::String,
            description: "Preferred language for Claude responses and voice dictation",
            options: None,
            path: None,
            app_state_key: None,
        },
    );

    m.insert(
        "teammateMode",
        SettingConfig {
            source: SettingSource::Global,
            setting_type: SettingType::String,
            description: "How to spawn teammates: tmux, in-process, or auto",
            options: Some(vec!["tmux", "in-process", "auto"]),
            path: None,
            app_state_key: None,
        },
    );

    m.insert(
        "voiceEnabled",
        SettingConfig {
            source: SettingSource::Settings,
            setting_type: SettingType::Boolean,
            description: "Enable voice dictation (hold-to-talk)",
            options: None,
            path: None,
            app_state_key: None,
        },
    );

    m.insert(
        "remoteControlAtStartup",
        SettingConfig {
            source: SettingSource::Global,
            setting_type: SettingType::Boolean,
            description: "Enable Remote Control for all sessions (true | false | default)",
            options: None,
            path: None,
            app_state_key: None,
        },
    );

    m.insert(
        "taskCompleteNotifEnabled",
        SettingConfig {
            source: SettingSource::Global,
            setting_type: SettingType::Boolean,
            description: "Push to mobile when idle after Claude finishes",
            options: None,
            path: None,
            app_state_key: None,
        },
    );

    m.insert(
        "inputNeededNotifEnabled",
        SettingConfig {
            source: SettingSource::Global,
            setting_type: SettingType::Boolean,
            description: "Push to mobile when a permission prompt is waiting",
            options: None,
            path: None,
            app_state_key: None,
        },
    );

    m.insert(
        "agentPushNotifEnabled",
        SettingConfig {
            source: SettingSource::Global,
            setting_type: SettingType::Boolean,
            description: "Allow Claude to push to mobile when it deems appropriate",
            options: None,
            path: None,
            app_state_key: None,
        },
    );

    m
}

static SETTINGS: Lazy<HashMap<&'static str, SettingConfig>> = Lazy::new(supported_settings);

pub fn is_supported(key: &str) -> bool {
    SETTINGS.contains_key(key)
}

pub fn get_config(key: &str) -> Option<&'static SettingConfig> {
    SETTINGS.get(key)
}

pub fn get_all_keys() -> Vec<&'static str> {
    SETTINGS.keys().copied().collect()
}

pub fn get_options_for_setting(key: &str) -> Option<Vec<&str>> {
    SETTINGS
        .get(key)
        .and_then(|c| c.options.as_ref().map(|o| o.iter().copied().collect()))
}

pub fn get_path(key: &str) -> Vec<&str> {
    SETTINGS
        .get(key)
        .and_then(|c| c.path.as_ref())
        .map(|p| p.iter().copied().collect())
        .unwrap_or_else(|| key.split('.').collect())
}
