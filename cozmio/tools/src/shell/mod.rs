//! Shell provider detection and command handling for bash and PowerShell.
//!
//! This module provides:
//! - [`ShellProvider`] trait — abstraction over bash and PowerShell shells
//! - [`BashShellProvider`] and [`PowerShellShellProvider`] implementations
//! - PowerShell detection and caching
//! - Read-only command validation with comprehensive flag maps
//! - Output size limits
//! - Default shell resolution
//! - Command prefix extraction (LLM-based and spec-driven)

pub mod bash_provider;
pub mod output_limits;
pub mod powershell_detection;
pub mod powershell_provider;
pub mod prefix;
pub mod read_only;
pub mod resolve_default_shell;
pub mod shell_provider;
pub mod shell_tool_utils;
pub mod spec_prefix;

// Re-export primary API
pub use bash_provider::BashShellProvider;
pub use output_limits::{
    get_max_output_length, BASH_MAX_OUTPUT_DEFAULT, BASH_MAX_OUTPUT_UPPER_LIMIT,
};
pub use powershell_detection::{
    find_power_shell, get_cached_power_shell_path, get_power_shell_edition,
    reset_power_shell_cache, PowerShellEdition,
};
pub use powershell_provider::{build_power_shell_args, PowerShellShellProvider};
pub use resolve_default_shell::resolve_default_shell;
pub use shell_provider::{
    ExecCommandOpts, ExecCommandResult, ShellProvider, ShellProviderError, ShellType,
    DEFAULT_HOOK_SHELL, SHELL_TYPES,
};
pub use shell_tool_utils::{
    is_power_shell_tool_enabled, shell_type_from_str, BASH_TOOL_NAME, POWERSHELL_TOOL_NAME,
    SHELL_TOOL_NAMES,
};
