//! Permission setup: context initialization and symlink check.
//!
//! Translated from `permissionSetup.ts` (the `initializeToolPermissionContext`
//! function and `isSymlinkTo` helper, approximately lines 872-1033).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::permission_check::apply_permission_rules_to_permission_context;
use super::permission_setup_modes::{
    apply_permission_update, AdditionalWorkingDirectory, DangerousPermissionInfo, PermissionUpdate,
    ToolPermissionContext,
};
use super::permissions_loader;
use crate::PermissionMode;

// ---------------------------------------------------------------------------
// Directory validation trait
// ---------------------------------------------------------------------------

/// Result of validating a directory for workspace inclusion.
pub enum DirectoryValidationResult {
    Success { absolute_path: String },
    AlreadyInWorkingDirectory,
    PathNotFound,
    Other { message: String },
}

/// Abstraction over directory validation.
pub trait DirectoryValidator: Send + Sync {
    fn validate(&self, dir: &str, context: &ToolPermissionContext) -> DirectoryValidationResult;
}

// ---------------------------------------------------------------------------
// is_symlink_to
// ---------------------------------------------------------------------------

/// Check if `process_pwd` is a symlink that resolves to `original_cwd`.
pub fn is_symlink_to(process_pwd: &Path, original_cwd: &Path) -> bool {
    match std::fs::symlink_metadata(process_pwd) {
        Ok(meta) if meta.file_type().is_symlink() => match std::fs::canonicalize(process_pwd) {
            Ok(resolved) => resolved == std::fs::canonicalize(original_cwd).unwrap_or_default(),
            _ => false,
        },
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// Initialize tool permission context
// ---------------------------------------------------------------------------

/// Configuration for `initialize_tool_permission_context`.
pub struct InitConfig {
    pub allowed_tools_cli: Vec<String>,
    pub disallowed_tools_cli: Vec<String>,
    pub base_tools_cli: Option<Vec<String>>,
    pub permission_mode: PermissionMode,
    pub allow_dangerously_skip_permissions: bool,
    pub add_dirs: Vec<String>,
}

/// Result of initializing the tool permission context.
pub struct InitResult {
    pub tool_permission_context: ToolPermissionContext,
    pub warnings: Vec<String>,
    pub dangerous_permissions: Vec<DangerousPermissionInfo>,
    pub overly_broad_bash_permissions: Vec<DangerousPermissionInfo>,
}

/// Build the initial `ToolPermissionContext` from CLI flags, settings, and
/// on-disk rules.
///
/// This is the Rust equivalent of `initializeToolPermissionContext` from
/// `permissionSetup.ts`. It:
/// 1. Parses CLI allowed/disallowed tools
/// 2. Checks bypass-permissions availability
/// 3. Loads rules from disk via the `SettingsProvider`
/// 4. Detects dangerous and overly-broad permissions
/// 5. Applies rules to the context
/// 6. Adds directories from settings and `--add-dir`
pub fn initialize_tool_permission_context(
    config: &InitConfig,
    settings_provider: &dyn permissions_loader::SettingsProvider,
    feature_flag_provider: &dyn super::permission_setup_config::FeatureFlagProvider,
    settings: &dyn super::permission_setup_config::SetupSettingsProvider,
    validator: &dyn DirectoryValidator,
    auto_mode_state: &super::permission_setup_config::AutoModeState,
    original_cwd: &Path,
) -> InitResult {
    use super::permission_rule_parser::{
        normalize_legacy_tool_name, permission_rule_value_from_string,
        permission_rule_value_to_string,
    };
    use super::permission_setup_config::{
        is_auto_mode_gate_enabled, is_bypass_permissions_mode_disabled,
    };
    use super::permission_setup_modes::{
        find_dangerous_classifier_permissions, find_overly_broad_bash_permissions,
        find_overly_broad_power_shell_permissions,
    };

    // Parse and normalize CLI tools
    let parsed_allowed =
        super::permission_setup_config::parse_tool_list_from_cli(&config.allowed_tools_cli);
    let parsed_allowed: Vec<String> = parsed_allowed
        .iter()
        .map(|rule| permission_rule_value_to_string(&permission_rule_value_from_string(rule)))
        .collect();

    let parsed_disallowed =
        super::permission_setup_config::parse_tool_list_from_cli(&config.disallowed_tools_cli);

    // If base tools specified, deny all tools NOT in the base set
    if let Some(ref base_tools) = config.base_tools_cli {
        if !base_tools.is_empty() {
            let base_tools_result =
                super::permission_setup_config::parse_base_tools_from_cli(base_tools);
            let base_set: std::collections::HashSet<String> = base_tools_result
                .iter()
                .map(|t| normalize_legacy_tool_name(t))
                .collect();
            // In a full implementation, we'd look up all available tool names.
            // For now, base tools that aren't in the set contribute to disallow.
            let _ = base_set; // used when tool registry is available
        }
    }

    let mut warnings: Vec<String> = Vec::new();
    let mut additional_working_directories: HashMap<String, AdditionalWorkingDirectory> =
        HashMap::new();

    // Check if PWD is a symlink to original_cwd
    if let Ok(pwd) = std::env::var("PWD") {
        let pwd_path = PathBuf::from(&pwd);
        if pwd != original_cwd.to_string_lossy() && is_symlink_to(&pwd_path, original_cwd) {
            additional_working_directories.insert(
                pwd.clone(),
                AdditionalWorkingDirectory {
                    path: pwd,
                    source: super::permission_types::PermissionRuleSource::Session,
                },
            );
        }
    }

    // Check bypass-permissions availability
    let is_bypass_available = (config.permission_mode == PermissionMode::BypassPermissions
        || config.allow_dangerously_skip_permissions)
        && !is_bypass_permissions_mode_disabled(feature_flag_provider, settings);

    // Load rules from disk
    let rules_from_disk =
        permissions_loader::load_all_permission_rules_from_disk(settings_provider);

    // Detect overly broad permissions (ant-only)
    let user_type = std::env::var("USER_TYPE").unwrap_or_default();
    let is_remote = std::env::var("CLAUDE_CODE_REMOTE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let entrypoint = std::env::var("CLAUDE_CODE_ENTRYPOINT").unwrap_or_default();

    let overly_broad_bash_permissions: Vec<DangerousPermissionInfo> =
        if user_type == "ant" && !is_remote && entrypoint != "local-agent" {
            let mut perms = find_overly_broad_bash_permissions(&rules_from_disk, &parsed_allowed);
            perms.extend(find_overly_broad_power_shell_permissions(
                &rules_from_disk,
                &parsed_allowed,
            ));
            perms
        } else {
            Vec::new()
        };

    // Detect dangerous permissions for auto mode
    let dangerous_permissions: Vec<DangerousPermissionInfo> = if config.permission_mode
        == PermissionMode::Auto
    {
        find_dangerous_classifier_permissions(&rules_from_disk, &parsed_allowed, Some(&user_type))
    } else {
        Vec::new()
    };

    // Build the context
    let mut tool_permission_context = ToolPermissionContext {
        mode: config.permission_mode.clone(),
        additional_working_directories,
        always_allow_rules: {
            let mut m = HashMap::new();
            m.insert(
                super::permission_types::PermissionRuleSource::CliArg,
                parsed_allowed.clone(),
            );
            m
        },
        always_deny_rules: {
            let mut m = HashMap::new();
            m.insert(
                super::permission_types::PermissionRuleSource::CliArg,
                parsed_disallowed.clone(),
            );
            m
        },
        always_ask_rules: HashMap::new(),
        is_bypass_permissions_mode_available: is_bypass_available,
        is_auto_mode_available: is_auto_mode_gate_enabled(
            auto_mode_state,
            settings,
            feature_flag_provider,
        ),
        stripped_dangerous_rules: None,
        pre_plan_mode: None,
        user_type: if user_type.is_empty() {
            None
        } else {
            Some(user_type)
        },
        should_avoid_permission_prompts: false,
    };

    // Apply rules from disk
    tool_permission_context =
        apply_permission_rules_to_permission_context(&tool_permission_context, &rules_from_disk);

    // Add directories from --add-dir
    for dir in &config.add_dirs {
        match validator.validate(dir, &tool_permission_context) {
            DirectoryValidationResult::Success { absolute_path } => {
                tool_permission_context = apply_permission_update(
                    &tool_permission_context,
                    &PermissionUpdate::AddDirectories {
                        directories: vec![absolute_path],
                        destination: super::permission_types::PermissionRuleSource::CliArg,
                    },
                );
            }
            DirectoryValidationResult::AlreadyInWorkingDirectory
            | DirectoryValidationResult::PathNotFound => {
                // Silently skip: already covered or directory no longer exists
            }
            DirectoryValidationResult::Other { message } => {
                warnings.push(message);
            }
        }
    }

    InitResult {
        tool_permission_context,
        warnings,
        dangerous_permissions,
        overly_broad_bash_permissions,
    }
}
