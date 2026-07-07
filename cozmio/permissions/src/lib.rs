//! Permission system: modes, rules, and checks.
//!
//! Controls which tools the agent is allowed to use and under what
//! constraints. Supports multiple permission modes, rule-based
//! allow/deny/ask, and a machine-learning classifier for auto mode.

#![allow(unexpected_cfgs)]

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Submodule declarations
// ---------------------------------------------------------------------------

// Already-translated submodules
#[path = "autoModeState.rs"]
pub mod auto_mode_state;
#[path = "bashClassifier.rs"]
pub mod bash_classifier;
#[path = "classifierShared.rs"]
pub mod classifier_shared;
#[path = "dangerousPatterns.rs"]
pub mod dangerous_patterns;
#[path = "denialTracking.rs"]
pub mod denial_tracking;
pub mod filesystem;
pub mod filesystem_path_check;
pub mod filesystem_pattern;
pub mod filesystem_sandbox;
#[path = "getNextPermissionMode.rs"]
pub mod get_next_permission_mode;
#[path = "pathSecurity.rs"]
pub mod path_security;
#[path = "pathValidation.rs"]
pub mod path_validation;
#[path = "PermissionResult.rs"]
pub mod permission_result;
#[path = "PermissionRule.rs"]
pub mod permission_rule;
pub mod permission_types;
#[path = "PermissionUpdateSchema.rs"]
pub mod permission_update_schema;
pub mod permission_update_types;
#[path = "shellRuleMatching.rs"]
pub mod shell_rule_matching;

// Translated from TypeScript (permissionRuleParser.ts)
#[path = "permissionRuleParser.rs"]
pub mod permission_rule_parser;

// Translated from TypeScript (PermissionUpdate.ts)
#[path = "PermissionUpdate.rs"]
pub mod permission_update;

// Translated from TypeScript (permissionsLoader.ts)
#[path = "permissionsLoader.rs"]
pub mod permissions_loader;

// Translated from TypeScript (permissionSetup.ts -> permission_setup.rs hub)
#[path = "permission_setup.rs"]
pub mod permission_setup;

// Translated from TypeScript (yoloClassifier.ts -> yolo_classifier.rs hub)
#[path = "yolo_classifier.rs"]
pub mod yolo_classifier;

// Permission interactive pipeline
pub mod permission_check;
pub mod permission_classifier;
pub mod permission_classifier_helpers;
pub mod permission_interactive;
pub mod permission_interactive_inner;

// Permission setup submodules
pub mod permission_setup_config;
pub mod permission_setup_init;
pub mod permission_setup_modes;
pub mod permission_setup_strip;

// Permissions settings
pub mod permissions_settings;

// Permission mode helpers
#[path = "PermissionMode.rs"]
pub mod permission_mode;

// Shadowed rule detection
#[path = "shadowedRuleDetection.rs"]
pub mod shadowed_rule_detection;
pub mod shadowed_rule_types;

// Classifier decision
#[path = "classifierDecision.rs"]
pub mod classifier_decision;

// Bypass permissions killswitch
#[path = "bypassPermissionsKillswitch.rs"]
pub mod bypass_permissions_killswitch;

// Permission explainer
#[path = "permissionExplainer.rs"]
pub mod permission_explainer;

// Permission prompt tool result schema
#[path = "PermissionPromptToolResultSchema.rs"]
pub mod permission_prompt_tool_result_schema;

// Permission update tests (test-only)
#[path = "permission_update_tests.rs"]
pub mod permission_update_tests;

// YOLO classifier submodules
pub mod yolo_classifier_helpers;
pub mod yolo_classifier_inference;
pub mod yolo_classifier_prompt;
pub mod yolo_classifier_transcript;
pub mod yolo_classifier_types;

// ---------------------------------------------------------------------------
// Re-exports from submodules
// ---------------------------------------------------------------------------

// Re-export already-translated modules
pub use auto_mode_state::{
    get_auto_mode_flag_cli, is_auto_mode_active, is_auto_mode_circuit_broken, set_auto_mode_active,
    set_auto_mode_circuit_broken, set_auto_mode_flag_cli,
};
pub use bash_classifier::{
    classify_bash_command, create_prompt_rule_content, extract_prompt_description,
    generate_generic_description, get_bash_prompt_allow_descriptions,
    get_bash_prompt_ask_descriptions, get_bash_prompt_deny_descriptions,
    is_classifier_permissions_enabled, ClassifierBehavior as BashClassifierBehavior,
    ClassifierConfidence as BashClassifierConfidence, ClassifierResult as BashClassifierResult,
};
pub use classifier_shared::ClassifierShared;
pub use dangerous_patterns::{CROSS_PLATFORM_CODE_EXEC, DANGEROUS_BASH_PATTERNS};
pub use denial_tracking::DenialTrackingState;
pub use get_next_permission_mode::{
    cycle_permission_mode, get_next_permission_mode, CycleResult, TeamContext,
    ToolPermissionContext as CycleToolPermissionContext,
};
pub use permission_result::{
    get_rule_behavior_description, PermissionResultFacade as PermissionResult,
};
pub use permission_update_schema::{
    validate_permission_update, validate_permission_update_destination, PermissionUpdateSchema,
};
pub use shell_rule_matching::{
    has_wildcards, match_wildcard_pattern, parse_permission_rule, permission_rule_extract_prefix,
    suggestion_for_exact_command, suggestion_for_prefix, ShellPermissionRule, ShellRuleMatching,
};

// Re-export filesystem module types
pub use filesystem::{
    all_working_directories,
    check_path_safety_for_auto_edit as filesystem_check_path_safety_for_auto_edit,
    check_read_permission_for_tool, check_write_permission_for_tool, contains_path_traversal,
    contains_vulnerable_unc_path, expand_path, generate_suggestions, get_directory_for_path,
    get_paths_for_permission_check, path_in_allowed_working_path, path_in_working_path,
    sanitize_path, windows_path_to_posix_path, PathSafetyResult,
};
pub use filesystem_path_check::{
    check_editable_internal_path, check_path_safety_for_auto_edit, check_readable_internal_path,
    dangerous_directories, dangerous_files, get_claude_skill_scope, is_claude_config_file_path,
    is_claude_settings_path, is_dangerous_file_path_to_auto_edit, is_project_dir_path,
    is_scratchpad_path, is_session_memory_path, is_session_plan_file,
    normalize_case_for_comparison,
};
pub use filesystem_pattern::{
    get_file_read_ignore_patterns, get_patterns_by_root, matching_rule_for_input,
    normalize_pattern_to_path, normalize_patterns_to_path, pattern_with_root, prepend_dir_sep,
    relative_path, root_path_for_source, to_posix_path,
};
pub use filesystem_sandbox::{
    ensure_scratchpad_dir, get_bundled_skills_root, get_claude_temp_dir, get_claude_temp_dir_name,
    get_project_temp_dir, get_resolved_working_dir_paths, get_scratchpad_dir,
    get_session_memory_dir, get_session_memory_path, get_settings_paths, is_scratchpad_enabled,
};

// Re-export path validation types
pub use path_security::{
    contains_path_traversal as path_contains_path_traversal,
    contains_vulnerable_unc_path as path_contains_vulnerable_unc_path, expand_tilde,
    is_dangerous_removal_path, safe_resolve_path, validate_path,
};
pub use path_validation::{
    format_directory_list, get_glob_base_directory, is_path_allowed,
    is_path_in_sandbox_write_allowlist, validate_glob_pattern, FileOperationType, PathCheckResult,
    ResolvedPathCheckResult, SandboxFsWriteConfig, SandboxManager, GLOB_PATTERN_REGEX,
};

// Re-export from permission_rule.rs (already-translated types)
pub use permission_rule::{
    PermissionBehavior, PermissionRule as DetailedPermissionRule, PermissionRuleSource,
    PermissionRuleValue,
};

// Re-export from permission_types
pub use permission_types::{
    AdditionalWorkingDirectory, ClassifierBehavior, ClassifierConfidence, ClassifierResult,
    DenialTrackingState as PermissionDenialTrackingState, ExternalPermissionMode,
    PendingClassifierCheck, PermissionAllowDecision, PermissionAskDecision,
    PermissionCommandMetadata, PermissionDecision, PermissionDecisionReason,
    PermissionDenyDecision, PermissionError, PermissionExplanation, PermissionMetadata,
    PermissionResult as PermissionResultEnum, PermissionRule, PermissionUpdate,
    PermissionUpdateDestination, RiskLevel, SandboxOverrideReason, ToolPermissionContext,
    ToolPermissionRulesBySource, DENIAL_LIMITS,
};

// Re-export from permission_update_types
pub use permission_update_types::{
    AdditionalWorkingDirectory as AdditionalWorkingDirectoryType,
    ExternalPermissionMode as ExternalPermissionModeType,
    PermissionBehavior as PermissionBehaviorType, PermissionRuleValue as PermissionRuleValueType,
    PermissionUpdate as PermissionUpdateType,
    PermissionUpdateDestination as PermissionUpdateDestinationType, RulesBySource,
    ToolPermissionContext as ToolPermissionContextType,
};

// Re-export from permission_mode
pub use permission_mode::{
    external_permission_mode_from_string, get_mode_color, is_default_mode,
    is_external_permission_mode, permission_mode_from_string, permission_mode_short_title,
    permission_mode_symbol, permission_mode_title, to_external_permission_mode,
    ExternalPermissionMode as ExternalPermMode, ModeColorKey, PermissionModeConfig,
};

// Re-export from permission_setup_modes
pub use permission_setup_modes::{
    apply_permission_update as apply_setup_permission_update,
    find_dangerous_classifier_permissions, find_overly_broad_bash_permissions,
    find_overly_broad_power_shell_permissions, format_permission_source,
    is_dangerous_bash_permission, is_dangerous_power_shell_permission,
    is_dangerous_task_permission, is_overly_broad_bash_allow_rule,
    is_overly_broad_power_shell_allow_rule, is_permission_update_destination,
    remove_dangerous_permissions, restore_dangerous_permissions,
    strip_dangerous_permissions_for_auto_mode,
    AdditionalWorkingDirectory as SetupAdditionalWorkingDirectory, DangerousPermissionInfo,
    PermissionUpdate as SetupPermissionUpdate, ToolPermissionContext as SetupToolPermissionContext,
    ToolPermissionRulesBySource as SetupToolPermissionRulesBySource,
};

// Re-export from permission_rule_parser
pub use permission_rule_parser::{
    get_legacy_tool_names, normalize_legacy_tool_name, permission_rule_value_from_string,
    permission_rule_value_to_string,
};

// Re-export from permission_update
pub use permission_update::{
    apply_permission_update, apply_permission_updates, create_read_rule_suggestion, extract_rules,
    has_rules, persist_permission_update, persist_permission_updates, supports_persistence,
};

// Re-export from permissions_settings
pub use permissions_settings::{
    should_allow_managed_permission_rules_only, should_show_always_allow_options, SettingsProvider,
    EDITABLE_SOURCES,
};

// Re-export from yolo_classifier
pub use yolo_classifier::{
    build_claude_md_message, build_default_external_system_prompt, build_transcript_entries,
    build_transcript_for_classifier, build_yolo_system_prompt, classify_yolo_action,
    classify_yolo_action_xml, combine_usage, detect_prompt_too_long, dump_error_prompts,
    extract_request_id, extract_tagged_bullets, extract_usage, format_action_for_classifier,
    format_action_for_classifier as format_action_for_classifier_prompt,
    get_auto_mode_classifier_error_dump_path, get_auto_mode_classifier_transcript,
    get_classifier_model, get_classifier_thinking_config, get_default_external_auto_mode_rules,
    get_two_stage_mode, is_env_defined_falsy, is_env_truthy, is_jsonl_transcript_enabled,
    is_two_stage_classifier_enabled, is_using_external_permissions, log_auto_mode_outcome,
    maybe_dump_auto_mode, parse_xml_block, parse_xml_reason, parse_xml_thinking,
    replace_output_format_with_xml, resolve_two_stage_classifier, strip_thinking, to_compact,
    to_compact_block, AutoModeConfig, AutoModeOutcome, AutoModeOutcomeExtra, AutoModeRules,
    ClassifierApi, ClassifierApiResponse, ClassifierError, ClassifierMessage,
    ClassifierQueryOptions, ClassifierUsage, ContentBlock, ContentBlockType, DumpContextInfo,
    MessageContent, MessageParam, PromptLengths, PromptTooLongInfo, PromptValue, TextBlockParam,
    TextContentBlock, TranscriptBlock, TranscriptEntry, TranscriptRole, TwoStageClassifierSetting,
    TwoStageMode, YoloClassifierResult, YoloClassifierTool, POWERSHELL_DENY_GUIDANCE,
    YOLO_CLASSIFIER_TOOL_NAME,
};

// ---------------------------------------------------------------------------
// Permission modes
// ---------------------------------------------------------------------------

/// Permission modes controlling tool access.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PermissionMode {
    /// Ask for dangerous operations.
    #[default]
    Default,
    /// Plan mode: read-only + plan approval.
    Plan,
    /// Auto-accept file edits, still ask for shell.
    AcceptEdits,
    /// No prompts (requires --dangerously-skip-permissions).
    BypassPermissions,
    /// Auto-accept everything.
    DontAsk,
    /// ML classifier decides.
    Auto,
    /// Sub-agents bubble permission prompts up to parent.
    Bubble,
}

// ---------------------------------------------------------------------------
// Permission check result
// ---------------------------------------------------------------------------

/// Result of a permission check for a tool call.
#[derive(Debug, Clone)]
pub enum ToolPermission {
    /// Tool call is allowed.
    Allowed,
    /// Tool call is denied with a reason.
    Denied { reason: String },
    /// User needs to be asked for permission.
    Ask { message: String },
}

// ---------------------------------------------------------------------------
// Permission checker
// ---------------------------------------------------------------------------

/// Check if a tool call is permitted given the current mode and rules.
pub fn check_tool_permission(
    tool_name: &str,
    tool_input: &serde_json::Value,
    mode: &PermissionMode,
    allow_rules: &[permission_types::PermissionRule],
    deny_rules: &[permission_types::PermissionRule],
    ask_rules: &[permission_types::PermissionRule],
) -> ToolPermission {
    // 1. Check deny rules first
    for rule in deny_rules {
        if rule.rule_value.tool_name == tool_name || rule.rule_value.tool_name == "*" {
            if matches_pattern(&rule.rule_value.rule_content, tool_input) {
                return ToolPermission::Denied {
                    reason: format!("Denied by rule: {}", rule.rule_value.tool_name),
                };
            }
        }
    }

    // 2. Check allow rules
    for rule in allow_rules {
        if rule.rule_value.tool_name == tool_name || rule.rule_value.tool_name == "*" {
            if matches_pattern(&rule.rule_value.rule_content, tool_input) {
                return ToolPermission::Allowed;
            }
        }
    }

    // 3. Check ask rules
    for rule in ask_rules {
        if rule.rule_value.tool_name == tool_name || rule.rule_value.tool_name == "*" {
            if matches_pattern(&rule.rule_value.rule_content, tool_input) {
                return ToolPermission::Ask {
                    message: format!("Permission required for {}", tool_name),
                };
            }
        }
    }

    // 4. Mode-based default
    match mode {
        PermissionMode::BypassPermissions | PermissionMode::DontAsk => ToolPermission::Allowed,
        PermissionMode::Plan => {
            // Plan mode: only read-only tools allowed
            if is_read_only_tool(tool_name) {
                ToolPermission::Allowed
            } else {
                ToolPermission::Denied {
                    reason: "Plan mode: write operations not allowed".to_string(),
                }
            }
        }
        _ => ToolPermission::Ask {
            message: format!("Permission required for {}", tool_name),
        },
    }
}

/// Check if a tool is read-only.
fn is_read_only_tool(name: &str) -> bool {
    matches!(
        name,
        "Read"
            | "Grep"
            | "Glob"
            | "WebFetch"
            | "WebSearch"
            | "ListMcpResources"
            | "ReadMcpResource"
            | "ToolSearch"
            | "TaskGet"
            | "TaskList"
            | "TaskOutput"
    )
}

/// Check if a pattern matches tool input.
fn matches_pattern(pattern: &Option<String>, _input: &serde_json::Value) -> bool {
    match pattern {
        None => true,
        Some(_) => {
            // TODO: implement pattern matching
            true
        }
    }
}
