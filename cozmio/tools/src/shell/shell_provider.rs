//! Shell provider trait and common types.
//!
//! Defines [`ShellProvider`] — the abstraction shared by Bash and PowerShell
//! shell implementations — plus the [`ShellType`] enum and related constants.

use std::collections::HashMap;

/// Supported shell types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShellType {
    Bash,
    PowerShell,
}

impl ShellType {
    pub fn as_str(&self) -> &'static str {
        match self {
            ShellType::Bash => "bash",
            ShellType::PowerShell => "powershell",
        }
    }
}

/// All shell types in order of preference.
pub const SHELL_TYPES: &[ShellType] = &[ShellType::Bash, ShellType::PowerShell];

/// Default shell type for hooks.
pub const DEFAULT_HOOK_SHELL: ShellType = ShellType::Bash;

/// Options for building an exec command.
#[derive(Debug, Clone)]
pub struct ExecCommandOpts {
    /// Unique identifier for the command invocation.
    pub id: String,
    /// Sandbox temporary directory (if sandboxed).
    pub sandbox_tmp_dir: Option<String>,
    /// Whether sandbox mode is active.
    pub use_sandbox: bool,
}

/// Result of building an exec command.
#[derive(Debug, Clone)]
pub struct ExecCommandResult {
    /// The assembled command string (may include shell setup, sourcing, etc.).
    pub command_string: String,
    /// Native OS path to the CWD tracking file.
    pub cwd_file_path: String,
}

/// Shell provider trait — abstraction over Bash and PowerShell shells.
///
/// Each shell type implements this to provide shell-specific command building,
/// spawn argument construction, and environment variable overrides.
#[async_trait::async_trait]
pub trait ShellProvider: Send + Sync {
    /// The shell type (bash or powershell).
    fn shell_type(&self) -> ShellType;

    /// Absolute path to the shell executable.
    fn shell_path(&self) -> &str;

    /// Whether the shell process should be detached from the parent.
    fn detached(&self) -> bool;

    /// Build the full command string including shell-specific setup.
    ///
    /// For bash: source snapshot, session env, disable extglob, eval-wrap, pwd tracking.
    /// For PowerShell: CWD tracking + exit-code capture.
    async fn build_exec_command(
        &self,
        command: &str,
        opts: &ExecCommandOpts,
    ) -> Result<ExecCommandResult, ShellProviderError>;

    /// Shell args for spawn (e.g., `["-c", "-l", cmd]` for bash).
    fn get_spawn_args(&self, command_string: &str) -> Vec<String>;

    /// Extra env vars for this shell type.
    ///
    /// May perform async initialization (e.g., tmux socket setup for bash).
    async fn get_environment_overrides(
        &self,
        command: &str,
    ) -> Result<HashMap<String, String>, ShellProviderError>;
}

/// Errors from shell provider operations.
#[derive(Debug, thiserror::Error)]
pub enum ShellProviderError {
    #[error("Failed to build exec command: {0}")]
    BuildFailed(String),

    #[error("Failed to get environment overrides: {0}")]
    EnvOverrideFailed(String),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}
