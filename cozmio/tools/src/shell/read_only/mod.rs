//! Read-only command validation for shell tools.
//!
//! Exports complete command configuration maps that any shell tool can import:
//! - `git_read_only_commands`: all git subcommands with safe flags and callbacks
//! - `gh_read_only_commands`: ant-only gh CLI commands (network-dependent)
//! - `docker_read_only_commands`, `ripgrep_read_only_commands`, `pyright_read_only_commands`
//! - `contains_vulnerable_unc_path`: UNC path detection for credential leak prevention
//! - `validate_flags`: flag-walking validation loop
//!
//! Output limits are in the parent `output_limits` module.

pub mod flag_validation;
pub mod gh_commands;
pub mod git_commands;
pub mod git_shared_flags;
pub mod other_commands;
pub mod types;
pub mod unc_detection;

// Re-export primary API
pub use flag_validation::{
    validate_flag_argument, validate_flags, ValidateFlagsOptions, DANGEROUS_SHELL_PREFIXES,
};
pub use gh_commands::gh_read_only_commands;
pub use git_commands::git_read_only_commands;
pub use other_commands::{
    docker_read_only_commands, pyright_read_only_commands, ripgrep_read_only_commands,
    EXTERNAL_READONLY_COMMANDS,
};
pub use types::{ExternalCommandConfig, FlagArgType};
pub use unc_detection::contains_vulnerable_unc_path;
