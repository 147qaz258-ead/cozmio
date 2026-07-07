//! Permission mode enum, configuration, and transitions.

use serde::{Deserialize, Serialize};
use std::fmt;

use crate::PermissionMode;

// ---------------------------------------------------------------------------
// External permission mode (subset exposed to SDK / settings)
// ---------------------------------------------------------------------------

/// Modes visible to external consumers (SDK, settings, CLI).
/// `auto` and `bubble` are internal-only and excluded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExternalPermissionMode {
    Default,
    Plan,
    AcceptEdits,
    BypassPermissions,
    DontAsk,
}

/// All valid external mode strings (for parsing).
const EXTERNAL_PERMISSION_MODES: &[&str] = &[
    "default",
    "plan",
    "acceptEdits",
    "bypassPermissions",
    "dontAsk",
];

/// All valid internal mode strings (for parsing).
const PERMISSION_MODES: &[&str] = &[
    "default",
    "plan",
    "acceptEdits",
    "bypassPermissions",
    "dontAsk",
    "auto",
    "bubble",
];

// ---------------------------------------------------------------------------
// Mode color key (for UI rendering)
// ---------------------------------------------------------------------------

/// Color key used by the frontend to style the mode indicator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeColorKey {
    Text,
    PlanMode,
    Permission,
    AutoAccept,
    Error,
    Warning,
}

// ---------------------------------------------------------------------------
// Per-mode configuration
// ---------------------------------------------------------------------------

/// Static configuration for a permission mode.
#[derive(Debug, Clone)]
pub struct PermissionModeConfig {
    pub title: &'static str,
    pub short_title: &'static str,
    pub symbol: &'static str,
    pub color: ModeColorKey,
    pub external: ExternalPermissionMode,
}

/// Pause icon used for plan mode.
const PAUSE_ICON: &str = "\u{23F8}";

fn config_for(mode: &PermissionMode) -> PermissionModeConfig {
    match mode {
        PermissionMode::Default => PermissionModeConfig {
            title: "Default",
            short_title: "Default",
            symbol: "",
            color: ModeColorKey::Text,
            external: ExternalPermissionMode::Default,
        },
        PermissionMode::Plan => PermissionModeConfig {
            title: "Plan Mode",
            short_title: "Plan",
            symbol: PAUSE_ICON,
            color: ModeColorKey::PlanMode,
            external: ExternalPermissionMode::Plan,
        },
        PermissionMode::AcceptEdits => PermissionModeConfig {
            title: "Accept edits",
            short_title: "Accept",
            symbol: "\u{23F5}\u{23F5}",
            color: ModeColorKey::AutoAccept,
            external: ExternalPermissionMode::AcceptEdits,
        },
        PermissionMode::BypassPermissions => PermissionModeConfig {
            title: "Bypass Permissions",
            short_title: "Bypass",
            symbol: "\u{23F5}\u{23F5}",
            color: ModeColorKey::Error,
            external: ExternalPermissionMode::BypassPermissions,
        },
        PermissionMode::DontAsk => PermissionModeConfig {
            title: "Don't Ask",
            short_title: "DontAsk",
            symbol: "\u{23F5}\u{23F5}",
            color: ModeColorKey::Error,
            external: ExternalPermissionMode::DontAsk,
        },
        PermissionMode::Auto => PermissionModeConfig {
            title: "Auto mode",
            short_title: "Auto",
            symbol: "\u{23F5}\u{23F5}",
            color: ModeColorKey::Warning,
            // auto is internal-only; externally it maps to default
            external: ExternalPermissionMode::Default,
        },
        PermissionMode::Bubble => PermissionModeConfig {
            title: "Bubble",
            short_title: "Bubble",
            symbol: "\u{23F5}\u{23F5}",
            color: ModeColorKey::Warning,
            external: ExternalPermissionMode::Default,
        },
    }
}

// ---------------------------------------------------------------------------
// Public helpers
// ---------------------------------------------------------------------------

/// Type guard: returns true if the mode is visible to external consumers.
/// `auto` and `bubble` are ant-only and excluded from external modes.
pub fn is_external_permission_mode(mode: &PermissionMode) -> bool {
    !matches!(mode, PermissionMode::Auto | PermissionMode::Bubble)
}

/// Map an internal mode to its external representation.
pub fn to_external_permission_mode(mode: &PermissionMode) -> ExternalPermissionMode {
    config_for(mode).external
}

/// Parse a permission mode from a string, falling back to `Default`.
pub fn permission_mode_from_string(s: &str) -> PermissionMode {
    if PERMISSION_MODES.contains(&s) {
        match s {
            "default" => PermissionMode::Default,
            "plan" => PermissionMode::Plan,
            "acceptEdits" => PermissionMode::AcceptEdits,
            "bypassPermissions" => PermissionMode::BypassPermissions,
            "dontAsk" => PermissionMode::DontAsk,
            "auto" => PermissionMode::Auto,
            "bubble" => PermissionMode::Bubble,
            _ => PermissionMode::Default,
        }
    } else {
        PermissionMode::Default
    }
}

/// Parse an external permission mode from a string, falling back to `Default`.
pub fn external_permission_mode_from_string(s: &str) -> ExternalPermissionMode {
    if EXTERNAL_PERMISSION_MODES.contains(&s) {
        match s {
            "plan" => ExternalPermissionMode::Plan,
            "acceptEdits" => ExternalPermissionMode::AcceptEdits,
            "bypassPermissions" => ExternalPermissionMode::BypassPermissions,
            "dontAsk" => ExternalPermissionMode::DontAsk,
            _ => ExternalPermissionMode::Default,
        }
    } else {
        ExternalPermissionMode::Default
    }
}

/// Human-readable title for a permission mode.
pub fn permission_mode_title(mode: &PermissionMode) -> &'static str {
    config_for(mode).title
}

/// Returns true if the mode is `Default` or `None`.
pub fn is_default_mode(mode: Option<&PermissionMode>) -> bool {
    mode.map_or(true, |m| *m == PermissionMode::Default)
}

/// Short title for a permission mode (used in compact UI).
pub fn permission_mode_short_title(mode: &PermissionMode) -> &'static str {
    config_for(mode).short_title
}

/// Symbol/icon for a permission mode.
pub fn permission_mode_symbol(mode: &PermissionMode) -> &'static str {
    config_for(mode).symbol
}

/// Color key for a permission mode.
pub fn get_mode_color(mode: &PermissionMode) -> ModeColorKey {
    config_for(mode).color
}

// ---------------------------------------------------------------------------
// Display / serialization helpers
// ---------------------------------------------------------------------------

impl fmt::Display for PermissionMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            PermissionMode::Default => "default",
            PermissionMode::Plan => "plan",
            PermissionMode::AcceptEdits => "acceptEdits",
            PermissionMode::BypassPermissions => "bypassPermissions",
            PermissionMode::DontAsk => "dontAsk",
            PermissionMode::Auto => "auto",
            PermissionMode::Bubble => "bubble",
        };
        f.write_str(s)
    }
}

impl fmt::Display for ExternalPermissionMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            ExternalPermissionMode::Default => "default",
            ExternalPermissionMode::Plan => "plan",
            ExternalPermissionMode::AcceptEdits => "acceptEdits",
            ExternalPermissionMode::BypassPermissions => "bypassPermissions",
            ExternalPermissionMode::DontAsk => "dontAsk",
        };
        f.write_str(s)
    }
}
