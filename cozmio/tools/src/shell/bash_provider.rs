//! Bash shell provider implementation.
//!
//! Builds bash command strings with snapshot sourcing, session environment,
//! extglob disabling, eval-wrapping, and CWD tracking. Supports sandbox
//! mode and shell prefix wrapping.

use std::collections::HashMap;
use std::path::Path;

use super::shell_provider::{
    ExecCommandOpts, ExecCommandResult, ShellProvider, ShellProviderError, ShellType,
};

/// Returns a shell command to disable extended glob patterns for security.
///
/// Extended globs (bash extglob, zsh EXTENDED_GLOB) can be exploited via
/// malicious filenames that expand after security validation.
///
/// When `CLAUDE_CODE_SHELL_PREFIX` is set, the actual executing shell may
/// differ from `shell_path` (e.g., shell_path is zsh but the wrapper runs
/// bash). In this case, we include commands for BOTH shells.
fn get_disable_extglob_command(shell_path: &str) -> Option<String> {
    // When CLAUDE_CODE_SHELL_PREFIX is set, the wrapper may use a different
    // shell than shell_path, so we include both bash and zsh commands
    if std::env::var("CLAUDE_CODE_SHELL_PREFIX").is_ok() {
        return Some(
            "{ shopt -u extglob || setopt NO_EXTENDED_GLOB; } >/dev/null 2>&1 || true".to_string(),
        );
    }

    // No shell prefix - use shell-specific command
    if shell_path.contains("bash") {
        Some("shopt -u extglob 2>/dev/null || true".to_string())
    } else if shell_path.contains("zsh") {
        Some("setopt NO_EXTENDED_GLOB 2>/dev/null || true".to_string())
    } else {
        None
    }
}

/// Convert a Windows path to POSIX path (for Git Bash on Windows).
fn windows_path_to_posix(path: &str) -> String {
    // Simple conversion: C:\foo -> /c/foo
    if path.len() >= 2 && path.as_bytes()[1] == b':' {
        let drive = path.as_bytes()[0].to_ascii_lowercase() as char;
        let rest = &path[2..].replace('\\', "/");
        format!("/{}{}", drive, rest)
    } else {
        path.replace('\\', "/")
    }
}

/// Quote a path for bash shell usage (POSIX single-quote).
fn bash_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Bash shell provider.
pub struct BashShellProvider {
    shell_path: String,
    skip_snapshot: bool,
    last_snapshot_file_path: std::sync::Mutex<Option<String>>,
    current_sandbox_tmp_dir: std::sync::Mutex<Option<String>>,
}

impl BashShellProvider {
    /// Create a new bash shell provider.
    ///
    /// If `skip_snapshot` is true, no shell snapshot will be created.
    pub fn new(shell_path: String, skip_snapshot: bool) -> Self {
        Self {
            shell_path,
            skip_snapshot,
            last_snapshot_file_path: std::sync::Mutex::new(None),
            current_sandbox_tmp_dir: std::sync::Mutex::new(None),
        }
    }
}

#[async_trait::async_trait]
impl ShellProvider for BashShellProvider {
    fn shell_type(&self) -> ShellType {
        ShellType::Bash
    }

    fn shell_path(&self) -> &str {
        &self.shell_path
    }

    fn detached(&self) -> bool {
        true
    }

    async fn build_exec_command(
        &self,
        command: &str,
        opts: &ExecCommandOpts,
    ) -> Result<ExecCommandResult, ShellProviderError> {
        // TODO: Shell snapshot creation (createAndSaveSnapshot) — requires
        // porting the snapshot system from bash_security/ShellSnapshot.ts.
        // For now, no snapshot is used, so login shell (-l) is always added.
        let snapshot_file_path: Option<String> = None;

        // Update last snapshot file path
        {
            let mut last = self
                .last_snapshot_file_path
                .lock()
                .map_err(|e| ShellProviderError::BuildFailed(format!("lock error: {e}")))?;
            *last = snapshot_file_path.clone();
        }

        // Stash sandbox_tmp_dir for use in get_environment_overrides
        {
            let mut tmp = self
                .current_sandbox_tmp_dir
                .lock()
                .map_err(|e| ShellProviderError::BuildFailed(format!("lock error: {e}")))?;
            *tmp = opts.sandbox_tmp_dir.clone();
        }

        let is_windows = cfg!(target_os = "windows");
        let tmpdir = std::env::temp_dir();
        let tmpdir_str = tmpdir.to_str().unwrap_or("/tmp");
        let shell_tmpdir = if is_windows {
            windows_path_to_posix(tmpdir_str)
        } else {
            tmpdir_str.to_string()
        };

        // shellCwdFilePath: POSIX path used inside the bash command
        // cwdFilePath: native OS path used for file operations
        let (shell_cwd_file_path, cwd_file_path) = if opts.use_sandbox {
            let sandbox_dir = opts.sandbox_tmp_dir.as_deref().unwrap_or(&shell_tmpdir);
            let cwd_name = format!("cwd-{}", opts.id);
            let posix = format!("{}/{}", sandbox_dir, cwd_name);
            let native = if is_windows {
                posix.clone()
            } else {
                format!("{}/{}", sandbox_dir, cwd_name)
            };
            (posix, native)
        } else {
            let posix = format!("{}/claude-{}-cwd", shell_tmpdir, opts.id);
            let native = if is_windows {
                posix.clone()
            } else {
                format!("{}/claude-{}-cwd", tmpdir_str, opts.id)
            };
            (posix, native)
        };

        // TODO: rewriteWindowsNullRedirect — defensive rewrite for Windows CMD-style
        // `2>nul` redirects. In POSIX bash, this creates a literal file named `nul`.
        // For now, pass through the command as-is.
        let normalized_command = command.to_string();

        // TODO: shouldAddStdinRedirect — check if stdin redirect is needed.
        // TODO: quoteShellCommand — proper shell quoting.
        // For now, use simple eval wrapping.
        let quoted_command = bash_quote(&normalized_command);

        let mut command_parts: Vec<String> = Vec::new();

        // Source the snapshot file if available
        if let Some(ref snapshot_path) = snapshot_file_path {
            let final_path = if is_windows {
                windows_path_to_posix(snapshot_path)
            } else {
                snapshot_path.clone()
            };
            command_parts.push(format!(
                "source {} 2>/dev/null || true",
                bash_quote(&final_path)
            ));
        }

        // TODO: Source session environment variables captured from session start hooks.
        // Requires porting sessionEnvironment.ts.

        // Disable extended glob patterns for security
        if let Some(disable_cmd) = get_disable_extglob_command(&self.shell_path) {
            command_parts.push(disable_cmd);
        }

        // eval the command (aliases need a second parsing pass after sourcing)
        command_parts.push(format!("eval {}", quoted_command));

        // Track CWD using pwd -P
        command_parts.push(format!("pwd -P >| {}", bash_quote(&shell_cwd_file_path)));

        let mut command_string = command_parts.join(" && ");

        // Apply CLAUDE_CODE_SHELL_PREFIX if set
        if let Ok(prefix) = std::env::var("CLAUDE_CODE_SHELL_PREFIX") {
            if !prefix.is_empty() {
                // TODO: formatShellPrefixCommand — proper prefix formatting.
                // For now, simple prefix prepending.
                command_string = format!("{} {}", prefix, command_string);
            }
        }

        Ok(ExecCommandResult {
            command_string,
            cwd_file_path,
        })
    }

    fn get_spawn_args(&self, command_string: &str) -> Vec<String> {
        let skip_login_shell = {
            self.last_snapshot_file_path
                .lock()
                .map(|g| g.is_some())
                .unwrap_or(false)
        };

        if skip_login_shell {
            vec!["-c".to_string(), command_string.to_string()]
        } else {
            vec![
                "-c".to_string(),
                "-l".to_string(),
                command_string.to_string(),
            ]
        }
    }

    async fn get_environment_overrides(
        &self,
        command: &str,
    ) -> Result<HashMap<String, String>, ShellProviderError> {
        let mut env = HashMap::new();

        // TODO: TMUX socket isolation — requires porting tmuxSocket.ts.
        // When the Tmux tool has been used or the current command uses tmux,
        // initialize Claude's isolated tmux socket.

        let sandbox_tmp = {
            self.current_sandbox_tmp_dir
                .lock()
                .map_err(|e| ShellProviderError::EnvOverrideFailed(format!("lock error: {e}")))?
                .clone()
        };

        if let Some(ref tmp_dir) = sandbox_tmp {
            let posix_tmp_dir = if cfg!(target_os = "windows") {
                windows_path_to_posix(tmp_dir)
            } else {
                tmp_dir.clone()
            };
            env.insert("TMPDIR".to_string(), posix_tmp_dir.clone());
            env.insert("CLAUDE_CODE_TMPDIR".to_string(), posix_tmp_dir.clone());
            // Zsh uses TMPPREFIX for heredoc temp files
            env.insert("TMPPREFIX".to_string(), format!("{}/zsh", posix_tmp_dir));
        }

        // TODO: Apply session env vars set via /env when session env system is available.

        let _ = command; // suppress unused warning until tmux integration
        Ok(env)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disable_extglob_bash() {
        let cmd = get_disable_extglob_command("/bin/bash");
        assert_eq!(
            cmd,
            Some("shopt -u extglob 2>/dev/null || true".to_string())
        );
    }

    #[test]
    fn disable_extglob_zsh() {
        let cmd = get_disable_extglob_command("/bin/zsh");
        assert_eq!(
            cmd,
            Some("setopt NO_EXTENDED_GLOB 2>/dev/null || true".to_string())
        );
    }

    #[test]
    fn disable_extglob_unknown() {
        let cmd = get_disable_extglob_command("/bin/fish");
        assert_eq!(cmd, None);
    }

    #[test]
    fn windows_path_to_posix_conversion() {
        assert_eq!(windows_path_to_posix(r"C:\Users\test"), "/c/Users/test");
        assert_eq!(windows_path_to_posix(r"D:\path\to\file"), "/d/path/to/file");
    }

    #[test]
    fn bash_quote_escapes_single_quotes() {
        assert_eq!(bash_quote("it's"), "'it'\\''s'");
        assert_eq!(bash_quote("simple"), "'simple'");
    }

    #[test]
    fn spawn_args_with_snapshot() {
        let provider = BashShellProvider::new("/bin/bash".to_string(), true);
        // Without snapshot, should include -l
        let args = provider.get_spawn_args("echo hello");
        assert_eq!(args, vec!["-c", "-l", "echo hello"]);
    }
}
