//! Permission setup: CLI parsing, auto-mode gating, mode transitions.
//!
//! Translated from `permissionSetup.ts` (config/transition portions).
//! Dangerous-permission predicates: `permission_setup_modes.rs`.
//! Strip/restore: `permission_setup_strip.rs`.

use super::permission_setup_modes::{
    apply_permission_update, restore_dangerous_permissions,
    strip_dangerous_permissions_for_auto_mode, PermissionUpdate, ToolPermissionContext,
};
use crate::PermissionMode;
use std::env;

/// The `enabled` field in the auto-mode GrowthBook config.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoModeEnabledState {
    Enabled,
    Disabled,
    OptIn,
}

const AUTO_MODE_ENABLED_DEFAULT: AutoModeEnabledState = AutoModeEnabledState::Disabled;

pub fn parse_auto_mode_enabled_state(value: Option<&str>) -> AutoModeEnabledState {
    match value {
        Some("enabled") => AutoModeEnabledState::Enabled,
        Some("opt-in") => AutoModeEnabledState::OptIn,
        _ => AUTO_MODE_ENABLED_DEFAULT,
    }
}

/// Reason auto mode is unavailable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoModeUnavailableReason {
    Settings,
    CircuitBreaker,
    Model,
}

pub fn get_auto_mode_unavailable_notification(reason: AutoModeUnavailableReason) -> String {
    let user_type = env::var("USER_TYPE").unwrap_or_default();
    let base = match reason {
        AutoModeUnavailableReason::Settings => "auto mode disabled by settings",
        AutoModeUnavailableReason::CircuitBreaker => "auto mode is unavailable for your plan",
        AutoModeUnavailableReason::Model => "auto mode unavailable for this model",
    };
    if user_type == "ant" {
        format!("{} · #claude-code-feedback", base)
    } else {
        base.into()
    }
}

// -- Provider traits ----------------------------------------------------------

/// Abstraction over GrowthBook / Statsig feature flag checks.
pub trait FeatureFlagProvider: Send + Sync {
    fn check_feature_gate_cached(&self, gate: &str) -> bool;
    fn check_security_restriction_gate(&self, gate: &str) -> bool;
    fn get_feature_value_cached(&self, key: &str) -> Option<serde_json::Value>;
    fn model_supports_auto_mode(&self, model: &str) -> bool;
    fn main_loop_model(&self) -> String;
}

/// Abstraction over settings access.
pub trait SetupSettingsProvider: Send + Sync {
    fn has_auto_mode_opt_in(&self) -> bool;
    fn is_auto_mode_disabled_by_settings(&self) -> bool;
    fn get_use_auto_mode_during_plan(&self) -> bool;
    fn default_permission_mode(&self) -> Option<String>;
    fn is_bypass_permissions_disabled_by_settings(&self) -> bool;
}

/// Mutable auto-mode state (circuit breaker).
pub struct AutoModeState {
    pub is_active: bool,
    pub is_circuit_broken: bool,
    pub auto_mode_flag_cli: bool,
}

impl AutoModeState {
    pub fn new() -> Self {
        Self {
            is_active: false,
            is_circuit_broken: false,
            auto_mode_flag_cli: false,
        }
    }
}
impl Default for AutoModeState {
    fn default() -> Self {
        Self::new()
    }
}

// -- Auto-mode gating ---------------------------------------------------------

pub fn is_auto_mode_gate_enabled(
    state: &AutoModeState,
    settings: &dyn SetupSettingsProvider,
    flags: &dyn FeatureFlagProvider,
) -> bool {
    !state.is_circuit_broken
        && !settings.is_auto_mode_disabled_by_settings()
        && flags.model_supports_auto_mode(&flags.main_loop_model())
}

pub fn get_auto_mode_unavailable_reason(
    state: &AutoModeState,
    settings: &dyn SetupSettingsProvider,
    flags: &dyn FeatureFlagProvider,
) -> Option<AutoModeUnavailableReason> {
    if settings.is_auto_mode_disabled_by_settings() {
        return Some(AutoModeUnavailableReason::Settings);
    }
    if state.is_circuit_broken {
        return Some(AutoModeUnavailableReason::CircuitBreaker);
    }
    if !flags.model_supports_auto_mode(&flags.main_loop_model()) {
        return Some(AutoModeUnavailableReason::Model);
    }
    None
}

pub fn get_auto_mode_enabled_state(flags: &dyn FeatureFlagProvider) -> AutoModeEnabledState {
    let config = flags.get_feature_value_cached("tengu_auto_mode_config");
    let enabled = config
        .as_ref()
        .and_then(|v| v.get("enabled"))
        .and_then(|v| v.as_str());
    parse_auto_mode_enabled_state(enabled)
}

pub fn get_auto_mode_enabled_state_if_cached(
    flags: &dyn FeatureFlagProvider,
) -> Option<AutoModeEnabledState> {
    flags
        .get_feature_value_cached("tengu_auto_mode_config")
        .map(|config| {
            let enabled = config.get("enabled").and_then(|v| v.as_str());
            parse_auto_mode_enabled_state(enabled)
        })
}

pub fn has_auto_mode_opt_in_any_source(
    state: &AutoModeState,
    settings: &dyn SetupSettingsProvider,
) -> bool {
    state.auto_mode_flag_cli || settings.has_auto_mode_opt_in()
}

// -- Bypass permissions -------------------------------------------------------

pub fn is_bypass_permissions_mode_disabled(
    flags: &dyn FeatureFlagProvider,
    settings: &dyn SetupSettingsProvider,
) -> bool {
    flags.check_feature_gate_cached("tengu_disable_bypass_permissions_mode")
        || settings.is_bypass_permissions_disabled_by_settings()
}

pub fn create_disabled_bypass_permissions_context(
    ctx: &ToolPermissionContext,
) -> ToolPermissionContext {
    let mut updated = ctx.clone();
    if ctx.mode == PermissionMode::BypassPermissions {
        updated = apply_permission_update(
            &updated,
            &PermissionUpdate::SetMode {
                mode: PermissionMode::Default,
                destination: super::permission_types::PermissionRuleSource::Session,
            },
        );
    }
    updated.is_bypass_permissions_mode_available = false;
    updated
}

pub fn should_disable_bypass_permissions(flags: &dyn FeatureFlagProvider) -> bool {
    flags.check_security_restriction_gate("tengu_disable_bypass_permissions_mode")
}

// -- Plan / auto mode helpers -------------------------------------------------

pub fn is_default_permission_mode_auto(settings: &dyn SetupSettingsProvider) -> bool {
    settings.default_permission_mode().as_deref() == Some("auto")
}

pub fn should_plan_use_auto_mode(
    settings: &dyn SetupSettingsProvider,
    state: &AutoModeState,
    flags: &dyn FeatureFlagProvider,
) -> bool {
    settings.has_auto_mode_opt_in()
        && is_auto_mode_gate_enabled(state, settings, flags)
        && settings.get_use_auto_mode_during_plan()
}

pub fn prepare_context_for_plan_mode(
    ctx: &ToolPermissionContext,
    settings: &dyn SetupSettingsProvider,
    state: &AutoModeState,
    flags: &dyn FeatureFlagProvider,
) -> ToolPermissionContext {
    let current = ctx.mode.clone();
    if current == PermissionMode::Plan {
        return ctx.clone();
    }
    let plan_auto = should_plan_use_auto_mode(settings, state, flags);
    if current == PermissionMode::Auto {
        let mut c = if plan_auto {
            ctx.clone()
        } else {
            restore_dangerous_permissions(ctx)
        };
        c.pre_plan_mode = Some(PermissionMode::Auto);
        return c;
    }
    if plan_auto && current != PermissionMode::BypassPermissions {
        let user_type = env::var("USER_TYPE").unwrap_or_default();
        let mut c = strip_dangerous_permissions_for_auto_mode(ctx, Some(&user_type));
        c.pre_plan_mode = Some(current);
        return c;
    }
    let mut c = ctx.clone();
    c.pre_plan_mode = Some(current);
    c
}

// -- Mode transitions ---------------------------------------------------------

pub fn transition_permission_mode(
    from: &PermissionMode,
    to: &PermissionMode,
    ctx: &ToolPermissionContext,
    settings: &dyn SetupSettingsProvider,
    state: &mut AutoModeState,
    flags: &dyn FeatureFlagProvider,
) -> ToolPermissionContext {
    if from == to {
        return ctx.clone();
    }
    let from_classifier =
        *from == PermissionMode::Auto || (*from == PermissionMode::Plan && state.is_active);
    let to_classifier = *to == PermissionMode::Auto;
    if to_classifier && !from_classifier {
        if !is_auto_mode_gate_enabled(state, settings, flags) {
            return ctx.clone();
        }
        state.is_active = true;
        let user_type = env::var("USER_TYPE").unwrap_or_default();
        return strip_dangerous_permissions_for_auto_mode(ctx, Some(&user_type));
    }
    if from_classifier && !to_classifier {
        state.is_active = false;
        return restore_dangerous_permissions(ctx);
    }
    if *from == PermissionMode::Plan && *to != PermissionMode::Plan {
        let mut c = ctx.clone();
        c.pre_plan_mode = None;
        return c;
    }
    if *to == PermissionMode::Plan && *from != PermissionMode::Plan {
        return prepare_context_for_plan_mode(ctx, settings, state, flags);
    }
    ctx.clone()
}

/// Reconcile auto-mode state during plan mode after a settings change.
pub fn transition_plan_auto_mode(
    ctx: &ToolPermissionContext,
    settings: &dyn SetupSettingsProvider,
    state: &mut AutoModeState,
    flags: &dyn FeatureFlagProvider,
) -> ToolPermissionContext {
    if ctx.mode != PermissionMode::Plan {
        return ctx.clone();
    }
    if ctx.pre_plan_mode == Some(PermissionMode::BypassPermissions) {
        return ctx.clone();
    }
    let want = should_plan_use_auto_mode(settings, state, flags);
    let have = state.is_active;
    if want && have {
        let user_type = env::var("USER_TYPE").unwrap_or_default();
        return strip_dangerous_permissions_for_auto_mode(ctx, Some(&user_type));
    }
    if !want && !have {
        return ctx.clone();
    }
    if want {
        state.is_active = true;
        let user_type = env::var("USER_TYPE").unwrap_or_default();
        return strip_dangerous_permissions_for_auto_mode(ctx, Some(&user_type));
    }
    state.is_active = false;
    restore_dangerous_permissions(ctx)
}

// -- CLI parsing --------------------------------------------------------------

/// Parse comma/space-separated tool list preserving parenthesized content.
pub fn parse_tool_list_from_cli(tools: &[String]) -> Vec<String> {
    if tools.is_empty() {
        return Vec::new();
    }
    let mut result = Vec::new();
    for ts in tools {
        if ts.is_empty() {
            continue;
        }
        let mut cur = String::new();
        let mut depth: i32 = 0;
        for ch in ts.chars() {
            match ch {
                '(' => {
                    depth += 1;
                    cur.push(ch);
                }
                ')' => {
                    depth -= 1;
                    cur.push(ch);
                }
                ',' if depth == 0 => {
                    let t = cur.trim().to_string();
                    if !t.is_empty() {
                        result.push(t);
                    }
                    cur.clear();
                }
                ' ' if depth == 0 && !cur.trim().is_empty() => {
                    result.push(cur.trim().to_string());
                    cur.clear();
                }
                _ => cur.push(ch),
            }
        }
        let t = cur.trim().to_string();
        if !t.is_empty() {
            result.push(t);
        }
    }
    result
}

pub fn parse_base_tools_from_cli(base: &[String]) -> Vec<String> {
    parse_tool_list_from_cli(base)
}

/// Determine initial permission mode from CLI flags and settings.
pub fn initial_permission_mode_from_cli(
    mode_cli: Option<&str>,
    dangerously_skip: bool,
    settings: &dyn SetupSettingsProvider,
    flags: &dyn FeatureFlagProvider,
    state: &mut AutoModeState,
) -> (PermissionMode, Option<String>) {
    let mut note: Option<String> = None;
    let gb_disable = flags.check_feature_gate_cached("tengu_disable_bypass_permissions_mode");
    let settings_disable = settings.is_bypass_permissions_disabled_by_settings();
    let disable_bypass = gb_disable || settings_disable;
    let modes: Vec<PermissionMode> = [
        dangerously_skip.then_some(PermissionMode::BypassPermissions),
        mode_cli.and_then(parse_permission_mode),
        settings
            .default_permission_mode()
            .and_then(|s| parse_permission_mode(&s)),
    ]
    .into_iter()
    .flatten()
    .collect();
    for mode in modes {
        if mode == PermissionMode::BypassPermissions && disable_bypass {
            note = if gb_disable {
                Some("Bypass permissions mode was disabled by your organization policy".into())
            } else {
                Some("Bypass permissions mode was disabled by settings".into())
            };
            continue;
        }
        if mode == PermissionMode::Auto {
            state.is_active = true;
        }
        return (mode, note);
    }
    (PermissionMode::Default, note)
}

fn parse_permission_mode(s: &str) -> Option<PermissionMode> {
    match s {
        "default" => Some(PermissionMode::Default),
        "plan" => Some(PermissionMode::Plan),
        "acceptEdits" => Some(PermissionMode::AcceptEdits),
        "bypassPermissions" => Some(PermissionMode::BypassPermissions),
        "dontAsk" => Some(PermissionMode::DontAsk),
        "auto" => Some(PermissionMode::Auto),
        "bubble" => Some(PermissionMode::Bubble),
        _ => None,
    }
}
