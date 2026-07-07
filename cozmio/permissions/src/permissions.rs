//! Permissions hub: re-exports from the rule-check and interactive-check modules.
//!
//! This file replaces the original TypeScript `permissions.ts`. The pure
//! rule-based pipeline lives in `permission_check.rs`; the full interactive
//! pipeline (auto-mode classifier, denial tracking, dontAsk, asyncAgent)
//! lives in `permission_interactive.rs`.

pub mod permission_check;
pub mod permission_interactive;
pub mod permission_classifier;

// Re-export the rule-based pipeline
pub use permission_check::{
    create_permission_request_message,
    get_allow_rules,
    get_ask_rules,
    get_deny_rules,
    get_deny_rule_for_agent,
    get_deny_rule_for_tool,
    get_ask_rule_for_tool,
    get_rule_by_contents_for_tool_name,
    tool_always_allowed_rule,
    tool_matches_rule,
    permission_rule_source_display_string,
    convert_rules_to_updates,
    apply_permission_rules_to_permission_context,
    apply_permission_updates,
    sync_permission_rules_from_disk,
    should_allow_managed_permission_rules_only,
    get_updated_input_or_fallback,
    RuleUpdateType,
    PermissionCheckTool,
};

// Re-export the interactive pipeline
pub use permission_interactive::{
    check_rule_based_permissions,
    has_permissions_to_use_tool,
    handle_denial_limit_exceeded,
    persist_denial_state,
    delete_permission_rule,
    AbortError,
    PermissionTool,
    PermissionHookRunner,
    AutoModeAllowlist,
    IronGateFlag,
    ClassifierContext,
};

// Re-export the classifier pipeline (legacy -- functions now live in
// permission_interactive, but this module is kept for backward compat)
pub use permission_classifier::{
    delete_permission_rule as delete_permission_rule_legacy,
    handle_auto_mode_decision,
    handle_denial_limit_exceeded as handle_denial_limit_exceeded_legacy,
    persist_denial_state as persist_denial_state_legacy,
};
