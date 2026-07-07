//! Permission setup hub: declares submodules and re-exports public items.
//!
//! This module is the single entry-point for permission-setup logic split
//! across four focused submodules:
//! - `permission_setup_modes`  — dangerous-permission predicates & rule helpers
//! - `permission_setup_strip`  — strip / restore dangerous permissions
//! - `permission_setup_config` — CLI parsing, auto-mode gating, mode transitions
//! - `permission_setup_init`   — context initialization & symlink check

// --- Re-exports from permission_setup_modes ---
pub use crate::permission_setup_modes::{
    apply_permission_update, find_dangerous_classifier_permissions,
    find_overly_broad_bash_permissions, find_overly_broad_power_shell_permissions,
    format_permission_source, is_dangerous_bash_permission, is_dangerous_power_shell_permission,
    is_dangerous_task_permission, is_overly_broad_bash_allow_rule,
    is_overly_broad_power_shell_allow_rule, is_permission_update_destination,
    AdditionalWorkingDirectory, DangerousPermissionInfo, PermissionUpdate, ToolPermissionContext,
    ToolPermissionRulesBySource,
};

// --- Re-exports from permission_setup_strip ---
pub use crate::permission_setup_strip::{
    remove_dangerous_permissions, restore_dangerous_permissions,
    strip_dangerous_permissions_for_auto_mode,
};

// --- Re-exports from permission_setup_config ---
pub use crate::permission_setup_config::{
    create_disabled_bypass_permissions_context, get_auto_mode_enabled_state,
    get_auto_mode_enabled_state_if_cached, get_auto_mode_unavailable_notification,
    get_auto_mode_unavailable_reason, has_auto_mode_opt_in_any_source,
    initial_permission_mode_from_cli, is_auto_mode_gate_enabled,
    is_bypass_permissions_mode_disabled, is_default_permission_mode_auto,
    parse_auto_mode_enabled_state, parse_base_tools_from_cli, parse_tool_list_from_cli,
    prepare_context_for_plan_mode, should_disable_bypass_permissions, should_plan_use_auto_mode,
    transition_permission_mode, transition_plan_auto_mode, AutoModeEnabledState, AutoModeState,
    AutoModeUnavailableReason, FeatureFlagProvider, SetupSettingsProvider,
};

// --- Re-exports from permission_setup_init ---
pub use crate::permission_setup_init::{initialize_tool_permission_context, is_symlink_to};
