//! `bash` tool: bounded local shell command execution.
//!
//! Shell execution is delegated to the `shell` module's `ShellProvider` trait,
//! which provides consistent command building, spawn args, and environment
//! overrides for both Bash and PowerShell. Security checks include:
//! 1. UNC path detection (Windows credential leak prevention)
//! 2. Read-only command auto-allow (git/gh/docker safe flags)
//! 3. Permission gate
//! 4. AST-based security pipeline

use once_cell::sync::Lazy;
use serde_json::Value;
use std::process::Stdio;
use std::time::Instant;
use tokio::io::AsyncReadExt;

use super::bash_security;
use super::permission::{PermissionGate, PermissionSet};
use super::shell::{self, BashShellProvider, PowerShellShellProvider, ShellProvider, ShellType};
use super::tool_result_storage::{
    build_persisted_reference, persist_tool_result, should_persist_result, ToolResultProvenance,
    MAX_INLINE_RESULT_CHARS,
};
use super::{BuiltTool, ToolCapability, ToolContext, ToolDef, ToolError, ToolExecutionKind};

#[path = "bash/handler.rs"]
pub mod handler;
#[path = "bash/prompt.rs"]
pub mod prompt;

const DEFAULT_TIMEOUT_MS: u64 = 120_000;
const MAX_TIMEOUT_MS: u64 = 600_000;

#[derive(Debug, Clone, serde::Serialize)]
pub struct BashResult {
    pub ok: bool,
    pub status: String,
    pub command: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub duration_ms: u128,
    pub truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub persisted_output: Option<String>,
    pub provenance: ToolResultProvenance,
}

/// Check whether a command matches a known read-only pattern and can be
/// auto-allowed without user confirmation.
///
/// Uses the `shell::read_only` module's command configs to validate flags.
/// If the command prefix matches a read-only command AND all its flags are
/// safe, returns `true`.
fn is_read_only_command(command: &str) -> bool {
    let trimmed = command.trim();
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    if tokens.is_empty() {
        return false;
    }

    // Build the read-only command registry
    let mut read_only_configs: Vec<(String, shell::read_only::ExternalCommandConfig)> = Vec::new();
    read_only_configs.extend(shell::read_only::git_read_only_commands());
    read_only_configs.extend(shell::read_only::gh_read_only_commands());
    read_only_configs.extend(shell::read_only::docker_read_only_commands());
    read_only_configs.extend(shell::read_only::ripgrep_read_only_commands());
    read_only_configs.extend(shell::read_only::pyright_read_only_commands());

    // Try to match the command prefix against read-only configs
    for (prefix, config) in &read_only_configs {
        let prefix_tokens: Vec<&str> = prefix.split_whitespace().collect();
        if tokens.len() < prefix_tokens.len() {
            continue;
        }
        let matches_prefix = prefix_tokens
            .iter()
            .zip(&tokens)
            .all(|(p, t)| p.eq_ignore_ascii_case(t));
        if !matches_prefix {
            continue;
        }

        // Prefix matched — validate the remaining flags
        let remaining = &tokens[prefix_tokens.len()..];
        let opts = shell::read_only::ValidateFlagsOptions {
            command_name: Some(prefix_tokens[0]),
            raw_command: Some(trimmed),
            xargs_target_commands: None,
        };
        if shell::read_only::validate_flags(remaining, 0, config, &opts) {
            // Also check the additional_command_is_dangerous callback
            if let Some(is_dangerous) = config.additional_command_is_dangerous {
                if is_dangerous(trimmed, remaining) {
                    return false;
                }
            }
            return true;
        }
    }

    // Check simple external read-only commands (prefix-only, no flag validation)
    for &ro_cmd in shell::read_only::EXTERNAL_READONLY_COMMANDS {
        if trimmed.eq_ignore_ascii_case(ro_cmd) {
            return true;
        }
        // Also match if the command starts with the read-only prefix
        // followed by a space (i.e., "docker ps" matches "docker ps -a")
        let with_space = format!("{} ", ro_cmd);
        if trimmed
            .to_lowercase()
            .starts_with(&with_space.to_lowercase())
        {
            // For prefix-only matches, still need flag validation
            // These are simple commands, so just check the prefix
            return true;
        }
    }

    false
}

/// Resolve the shell type to use for command execution.
///
/// If `shell_type_str` is provided, parse it. Otherwise, use the default
/// shell resolution from the `shell` module.
fn resolve_shell_type(shell_type_str: Option<&str>) -> ShellType {
    if let Some(s) = shell_type_str {
        if let Some(st) = shell::shell_type_from_str(s) {
            return st;
        }
    }
    shell::resolve_default_shell()
}

/// Find the shell executable path for the given shell type.
fn find_shell_path(shell_type: ShellType) -> Result<String, ToolError> {
    match shell_type {
        ShellType::Bash => {
            // On Windows, use Git Bash if available, otherwise fall back to sh
            #[cfg(target_os = "windows")]
            {
                // Try common Git Bash locations
                let candidates = [
                    "C:\\Program Files\\Git\\bin\\bash.exe",
                    "C:\\Program Files (x86)\\Git\\bin\\bash.exe",
                    "C:\\Git\\bin\\bash.exe",
                ];
                for candidate in &candidates {
                    if std::path::Path::new(candidate).exists() {
                        return Ok(candidate.to_string());
                    }
                }
                // Fall back to sh via PATH
                Ok("sh".to_string())
            }
            #[cfg(not(target_os = "windows"))]
            {
                Ok("bash".to_string())
            }
        }
        ShellType::PowerShell => match shell::find_power_shell() {
            Some(path) => Ok(path),
            None => Err(ToolError::new(
                "shell_not_found",
                "PowerShell not found on this system",
            )),
        },
    }
}

pub async fn tool_bash(
    ctx: &ToolContext,
    command: &str,
    timeout_ms: Option<u64>,
) -> Result<BashResult, ToolError> {
    tool_bash_with_shell(ctx, command, timeout_ms, None).await
}

pub async fn tool_bash_with_shell(
    ctx: &ToolContext,
    command: &str,
    timeout_ms: Option<u64>,
    shell_type_str: Option<&str>,
) -> Result<BashResult, ToolError> {
    if command.trim().is_empty() {
        return Err(ToolError::new(
            "invalid_argument",
            "command must not be empty",
        ));
    }

    // --- Security check 0: UNC path detection (Windows) ---
    if shell::read_only::contains_vulnerable_unc_path(command) {
        return Err(ToolError::new(
            "security_denied",
            "Command contains a vulnerable UNC path that could trigger \
             network requests (NTLM/Kerberos credential leak or WebDAV attack)",
        ));
    }

    // --- Security check 1: Read-only command auto-allow ---
    // If the command matches a known read-only pattern, skip the
    // confirmation prompt and auto-allow it through the permission gate.
    let is_read_only = is_read_only_command(command);

    // --- Security check 2: Permission gate ---
    let tool = BuiltTool {
        name: prompt::NAME,
        description: prompt::DESCRIPTION,
        spec: (*prompt::SPEC).clone(),
        execution: ToolExecutionKind::Http,
        capability: if is_read_only {
            ToolCapability::Read
        } else {
            ToolCapability::Write
        },
        model_visible: true,
        is_concurrency_safe: false,
        is_read_only,
    };
    let gate = PermissionGate {
        set: PermissionSet::full(),
        ..PermissionGate::default()
    };
    match gate.check(&tool, &serde_json::json!({ "command": command })) {
        super::permission::GateResult::Allowed => {}
        super::permission::GateResult::NeedsConfirmation => {
            // Read-only commands bypass confirmation
            if !is_read_only {
                return Err(ToolError::new(
                    "permission_denied",
                    "command requires confirmation",
                ));
            }
        }
        super::permission::GateResult::Denied(reason) => {
            return Err(ToolError::new("permission_denied", reason));
        }
    }

    // --- Security check 3: AST-based security pipeline ---
    // Read-only commands still go through the security pipeline for
    // dangerous-pattern checks, but skip the NeedsConfirmation path.
    match bash_security::validate_bash_command(command) {
        bash_security::SecurityVerdict::Allowed => {}
        bash_security::SecurityVerdict::NeedsConfirmation(reason) => {
            if !is_read_only {
                return Err(ToolError::new("permission_denied", reason));
            }
            // Read-only commands auto-allowed despite needing confirmation
        }
        bash_security::SecurityVerdict::Denied(reason) => {
            return Err(ToolError::new("security_denied", reason));
        }
    }

    // --- Resolve shell and execute ---
    let shell_type = resolve_shell_type(shell_type_str);
    let shell_path = find_shell_path(shell_type)?;

    let timeout_ms = timeout_ms
        .unwrap_or(DEFAULT_TIMEOUT_MS)
        .clamp(1_000, MAX_TIMEOUT_MS);
    let started = Instant::now();

    // Build the command via ShellProvider
    let exec_opts = shell::ExecCommandOpts {
        id: format!(
            "{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        ),
        sandbox_tmp_dir: None,
        use_sandbox: false,
    };

    let (spawn_args, env_overrides) = match shell_type {
        ShellType::Bash => {
            let provider = BashShellProvider::new(shell_path.clone(), true);
            let result = provider
                .build_exec_command(command, &exec_opts)
                .await
                .map_err(|e| ToolError::new("shell_build_failed", e.to_string()))?;
            let args = provider.get_spawn_args(&result.command_string);
            let env = provider
                .get_environment_overrides(command)
                .await
                .map_err(|e| ToolError::new("shell_env_failed", e.to_string()))?;
            (args, env)
        }
        ShellType::PowerShell => {
            let provider = PowerShellShellProvider::new(shell_path.clone());
            let result = provider
                .build_exec_command(command, &exec_opts)
                .await
                .map_err(|e| ToolError::new("shell_build_failed", e.to_string()))?;
            let args = provider.get_spawn_args(&result.command_string);
            let env = provider
                .get_environment_overrides(command)
                .await
                .map_err(|e| ToolError::new("shell_env_failed", e.to_string()))?;
            (args, env)
        }
    };

    // Spawn the process using the resolved shell and args
    let mut child = tokio::process::Command::new(&shell_path);
    child.args(&spawn_args);

    // Apply environment overrides
    for (key, value) in &env_overrides {
        child.env(key, value);
    }

    let mut child = child
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| ToolError::new("spawn_failed", e.to_string()))?;

    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();
    let stdout_task = tokio::spawn(async move {
        let mut bytes = Vec::new();
        if let Some(mut stdout) = stdout_pipe.take() {
            let _ = stdout.read_to_end(&mut bytes).await;
        }
        bytes
    });
    let stderr_task = tokio::spawn(async move {
        let mut bytes = Vec::new();
        if let Some(mut stderr) = stderr_pipe.take() {
            let _ = stderr.read_to_end(&mut bytes).await;
        }
        bytes
    });

    let status = match tokio::time::timeout(
        std::time::Duration::from_millis(timeout_ms),
        child.wait(),
    )
    .await
    {
        Ok(result) => result.map_err(|e| ToolError::new("command_failed", e.to_string()))?,
        Err(_) => {
            let _ = child.kill().await;
            let _ = child.wait().await;
            return Ok(BashResult {
                ok: false,
                status: "timeout".to_string(),
                command: command.to_string(),
                exit_code: None,
                stdout: String::new(),
                stderr: format!("command timed out after {timeout_ms}ms"),
                duration_ms: started.elapsed().as_millis(),
                truncated: false,
                persisted_output: None,
                provenance: ToolResultProvenance::new("bash", command, "command")
                    .with_resolved_ref(ctx.data_dir.display().to_string()),
            });
        }
    };

    let stdout_bytes = stdout_task.await.unwrap_or_default();
    let stderr_bytes = stderr_task.await.unwrap_or_default();
    let stdout_full = String::from_utf8_lossy(&stdout_bytes).to_string();
    let stderr_full = String::from_utf8_lossy(&stderr_bytes).to_string();
    let combined = format!("stdout:\n{stdout_full}\nstderr:\n{stderr_full}");
    let mut provenance = ToolResultProvenance::new("bash", command, "command")
        .with_resolved_ref(ctx.data_dir.display().to_string());
    let mut persisted_output = None;
    let max_output = shell::get_max_output_length();
    let mut stdout = stdout_full;
    let mut stderr = stderr_full;
    let mut truncated = false;

    if should_persist_result(combined.chars().count(), "bash") {
        let persisted = persist_tool_result(&ctx.data_dir, "bash", 0, "bash", &combined)
            .map_err(|e| ToolError::new("persist_failed", e))?;
        provenance = provenance.with_truncation(combined.len(), persisted.persisted_path.clone());
        persisted_output = Some(build_persisted_reference(&persisted));
        stdout = clip_chars(&stdout, max_output / 2);
        stderr = clip_chars(&stderr, max_output / 2);
        truncated = true;
    }

    let exit_code = status.code();
    Ok(BashResult {
        ok: status.success(),
        status: if status.success() {
            "ok".to_string()
        } else {
            "exit_nonzero".to_string()
        },
        command: command.to_string(),
        exit_code,
        stdout,
        stderr,
        duration_ms: started.elapsed().as_millis(),
        truncated,
        persisted_output,
        provenance,
    })
}

fn clip_chars(input: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (idx, ch) in input.chars().enumerate() {
        if idx >= max_chars {
            out.push_str("\n...<truncated>");
            break;
        }
        out.push(ch);
    }
    out
}

pub struct BashTool;

impl ToolDef for BashTool {
    fn name(&self) -> &'static str {
        prompt::NAME
    }

    fn description(&self) -> &'static str {
        prompt::DESCRIPTION
    }

    fn spec(&self) -> &'static Lazy<Value> {
        &prompt::SPEC
    }

    fn execution(&self) -> ToolExecutionKind {
        ToolExecutionKind::Http
    }

    fn capability(&self) -> ToolCapability {
        ToolCapability::Write
    }

    fn execute(&self, _ctx: &ToolContext, _args: &Value) -> Result<Value, ToolError> {
        Err(ToolError::new(
            "unsupported_execution",
            "bash executes through the async HTTP handler",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> (tempfile::TempDir, ToolContext) {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path().to_path_buf();
        std::fs::create_dir_all(data_dir.join("memory")).unwrap();
        std::fs::create_dir_all(data_dir.join("state").join("world")).unwrap();
        (tmp, ToolContext::new(data_dir))
    }

    #[tokio::test]
    async fn bash_normal() {
        let (_tmp, ctx) = ctx();
        let result = tool_bash(&ctx, "echo hello", Some(10_000)).await.unwrap();
        assert!(result.ok, "stderr={}", result.stderr);
        assert!(result.stdout.to_ascii_lowercase().contains("hello"));
        assert_eq!(result.provenance.source_kind, "command");
    }

    #[tokio::test]
    async fn bash_dangerous_denied() {
        let (_tmp, ctx) = ctx();
        let err = tool_bash(&ctx, "git push --force origin main", Some(10_000))
            .await
            .unwrap_err();
        assert_eq!(err.error_kind, "permission_denied");
    }

    #[tokio::test]
    async fn bash_timeout() {
        let (_tmp, ctx) = ctx();
        #[cfg(windows)]
        let command = "ping 127.0.0.1 -n 3 > nul";
        #[cfg(not(windows))]
        let command = "sleep 3";
        let result = tool_bash(&ctx, command, Some(1_000)).await.unwrap();
        assert!(!result.ok);
        assert_eq!(result.status, "timeout");
    }

    #[test]
    fn read_only_git_status() {
        assert!(is_read_only_command("git status"));
    }

    #[test]
    fn read_only_git_log() {
        assert!(is_read_only_command("git log --oneline -10"));
    }

    #[test]
    fn not_read_only_git_push() {
        assert!(!is_read_only_command("git push origin main"));
    }

    #[test]
    fn read_only_gh_pr_list() {
        assert!(is_read_only_command("gh pr list"));
    }

    #[test]
    fn resolve_shell_default() {
        let st = resolve_shell_type(None);
        assert_eq!(st, ShellType::Bash);
    }

    #[test]
    fn resolve_shell_explicit_powershell() {
        let st = resolve_shell_type(Some("powershell"));
        assert_eq!(st, ShellType::PowerShell);
    }

    #[test]
    fn resolve_shell_explicit_pwsh() {
        let st = resolve_shell_type(Some("pwsh"));
        assert_eq!(st, ShellType::PowerShell);
    }

    #[test]
    fn resolve_shell_invalid_falls_back() {
        let st = resolve_shell_type(Some("unknown"));
        assert_eq!(st, ShellType::Bash);
    }
}
