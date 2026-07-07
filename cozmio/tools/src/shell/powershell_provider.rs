//! PowerShell shell provider implementation.
//!
//! Builds PowerShell command strings with CWD tracking and exit-code capture,
//! supports sandbox mode via `-EncodedCommand` (base64 UTF-16LE), and provides
//! environment variable overrides for sandbox TMPDIR.

use std::collections::HashMap;

use super::shell_provider::{
    ExecCommandOpts, ExecCommandResult, ShellProvider, ShellProviderError, ShellType,
};

/// PowerShell invocation flags + command. Shared by the provider's
/// `get_spawn_args` and hook spawn paths so the flag set stays in one place.
pub fn build_power_shell_args(cmd: &str) -> Vec<String> {
    vec![
        "-NoProfile".to_string(),
        "-NonInteractive".to_string(),
        "-Command".to_string(),
        cmd.to_string(),
    ]
}

/// Base64-encode a string as UTF-16LE for PowerShell's `-EncodedCommand`.
///
/// The output is `[A-Za-z0-9+/=]` only — survives any shell-quoting layer,
/// including sandbox runtime's `shellquote.quote()` which would otherwise
/// corrupt `!$?` to `\!$?` when re-wrapping a single-quoted string in double
/// quotes.
fn encode_power_shell_command(ps_command: &str) -> String {
    let utf16le: Vec<u8> = ps_command
        .encode_utf16()
        .flat_map(|c| c.to_le_bytes())
        .collect();
    base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &utf16le)
}

/// Escape a string for PowerShell single-quoted string literal.
fn ps_single_quote_escape(s: &str) -> String {
    s.replace('\'', "''")
}

/// PowerShell shell provider.
pub struct PowerShellShellProvider {
    shell_path: String,
    current_sandbox_tmp_dir: std::sync::Mutex<Option<String>>,
}

impl PowerShellShellProvider {
    pub fn new(shell_path: String) -> Self {
        Self {
            shell_path,
            current_sandbox_tmp_dir: std::sync::Mutex::new(None),
        }
    }
}

#[async_trait::async_trait]
impl ShellProvider for PowerShellShellProvider {
    fn shell_type(&self) -> ShellType {
        ShellType::PowerShell
    }

    fn shell_path(&self) -> &str {
        &self.shell_path
    }

    fn detached(&self) -> bool {
        false
    }

    async fn build_exec_command(
        &self,
        command: &str,
        opts: &ExecCommandOpts,
    ) -> Result<ExecCommandResult, ShellProviderError> {
        // Stash sandbox_tmp_dir for get_environment_overrides (mirrors bashProvider)
        {
            let mut tmp = self
                .current_sandbox_tmp_dir
                .lock()
                .map_err(|e| ShellProviderError::BuildFailed(format!("lock error: {e}")))?;
            *tmp = if opts.use_sandbox {
                opts.sandbox_tmp_dir.clone()
            } else {
                None
            };
        }

        // When sandboxed, tmpdir() is not writable — the sandbox only allows
        // writes to sandbox_tmp_dir. Put the cwd tracking file there.
        let cwd_file_path = match (opts.use_sandbox, &opts.sandbox_tmp_dir) {
            (true, Some(sandbox_dir)) => {
                format!("{}/claude-pwd-ps-{}", sandbox_dir, opts.id)
            }
            _ => {
                let tmp = std::env::temp_dir();
                let tmp_str = tmp.to_str().unwrap_or("/tmp");
                format!("{}/claude-pwd-ps-{}", tmp_str, opts.id)
            }
        };

        let escaped_cwd = ps_single_quote_escape(&cwd_file_path);

        // Exit-code capture: prefer $LASTEXITCODE when a native exe ran.
        // On PS 5.1, a native command that writes to stderr while the stream
        // is PS-redirected sets $? = $false even when the exe returned exit 0.
        // $LASTEXITCODE is $null only when no native exe has run; fall back
        // to $? for cmdlet-only pipelines.
        let cwd_tracking = format!(
            "\n; $_ec = if ($null -ne $LASTEXITCODE) {{ $LASTEXITCODE }} \
             elseif ($?) {{ 0 }} else {{ 1 }}\n\
             ; (Get-Location).Path | Out-File -FilePath '{}' \
             -Encoding utf8 -NoNewline\n; exit $_ec",
            escaped_cwd
        );
        let ps_command = format!("{}{}", command, cwd_tracking);

        // Sandbox wraps the returned commandString as `<binShell> -c '<cmd>'` —
        // hardcoded `-c`, no way to inject -NoProfile -NonInteractive. So for
        // the sandbox path, build a command that itself invokes pwsh with the
        // full flag set.
        //
        // -EncodedCommand (base64 UTF-16LE), not -Command: the sandbox runtime
        // applies its OWN shellquote.quote() on top of whatever we build. Any
        // string containing ' triggers double-quote mode which escapes ! as \! —
        // POSIX sh preserves that literally, pwsh parse error. Base64 is
        // [A-Za-z0-9+/=] — no chars that any quoting layer can corrupt.
        let command_string = if opts.use_sandbox {
            let escaped_shell_path = format!("'{}'", self.shell_path.replace('\'', "'\\''"));
            let encoded = encode_power_shell_command(&ps_command);
            format!(
                "{} -NoProfile -NonInteractive -EncodedCommand {}",
                escaped_shell_path, encoded
            )
        } else {
            ps_command
        };

        Ok(ExecCommandResult {
            command_string,
            cwd_file_path,
        })
    }

    fn get_spawn_args(&self, command_string: &str) -> Vec<String> {
        build_power_shell_args(command_string)
    }

    async fn get_environment_overrides(
        &self,
        _command: &str,
    ) -> Result<HashMap<String, String>, ShellProviderError> {
        let mut env = HashMap::new();

        // TODO: Apply session env vars set via /env when session env system is available.
        // Ordering: session vars FIRST so the sandbox TMPDIR below can't be
        // overridden by `/env TMPDIR=...`.

        let sandbox_tmp = {
            self.current_sandbox_tmp_dir
                .lock()
                .map_err(|e| ShellProviderError::EnvOverrideFailed(format!("lock error: {e}")))?
                .clone()
        };

        if let Some(tmp_dir) = sandbox_tmp {
            // PowerShell on Linux/macOS honors TMPDIR for [System.IO.Path]::GetTempPath()
            env.insert("TMPDIR".to_string(), tmp_dir.clone());
            env.insert("CLAUDE_CODE_TMPDIR".to_string(), tmp_dir);
        }

        Ok(env)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_args_format() {
        let args = build_power_shell_args("Get-Date");
        assert_eq!(
            args,
            vec!["-NoProfile", "-NonInteractive", "-Command", "Get-Date"]
        );
    }

    #[test]
    fn encode_command_produces_valid_base64() {
        let encoded = encode_power_shell_command("Write-Host hello");
        // Should be valid base64
        assert!(
            base64::Engine::decode(&base64::engine::general_purpose::STANDARD, &encoded).is_ok()
        );
    }

    #[test]
    fn single_quote_escape() {
        assert_eq!(ps_single_quote_escape("it's"), "it''s");
        assert_eq!(ps_single_quote_escape("no quotes"), "no quotes");
    }
}
