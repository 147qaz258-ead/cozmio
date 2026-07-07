//! Hook execution engine for the agent lifecycle.
//!
//! Hooks are user-defined shell commands that run at specific lifecycle points
//! (PreToolUse, PostToolUse, SessionStart, etc.). They can approve, deny, or
//! modify tool calls and outputs.

#[path = "apiQueryHookHelper.rs"]
pub mod api_query_hook_helper;
#[path = "AsyncHookRegistry.rs"]
pub mod async_hook_registry;
#[path = "execAgentHook.rs"]
pub mod exec_agent_hook;
#[path = "execHttpHook.rs"]
pub mod exec_http_hook;
#[path = "execPromptHook.rs"]
pub mod exec_prompt_hook;
#[path = "fileChangedWatcher.rs"]
pub mod file_changed_watcher;
#[path = "hookEvents.rs"]
pub mod hook_events;
#[path = "hookHelpers.rs"]
pub mod hook_helpers;
#[path = "hooksConfigManager.rs"]
pub mod hooks_config_manager;
#[path = "hooksConfigSnapshot.rs"]
pub mod hooks_config_snapshot;
#[path = "hooksSettings.rs"]
pub mod hooks_settings;
#[path = "postSamplingHooks.rs"]
pub mod post_sampling_hooks;
#[path = "registerFrontmatterHooks.rs"]
pub mod register_frontmatter_hooks;
#[path = "registerSkillHooks.rs"]
pub mod register_skill_hooks;
#[path = "sessionHooks.rs"]
pub mod session_hooks;
#[path = "skillImprovement.rs"]
pub mod skill_imvement;
#[path = "ssrfGuard.rs"]
pub mod ssrf_guard;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::Duration;

// ---------------------------------------------------------------------------
// Hook lifecycle points
// ---------------------------------------------------------------------------

/// All lifecycle points where hooks can be attached.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum HookPoint {
    PreToolUse,
    PostToolUse,
    PostToolUseFailure,
    PreCompact,
    PostCompact,
    SessionStart,
    SessionEnd,
    Stop,
    StopFailure,
    SubagentStart,
    SubagentStop,
    PermissionRequest,
    PermissionDenied,
    Notification,
    FileChanged,
    ConfigChange,
    CwdChanged,
    InstructionsLoaded,
    TaskCreated,
    TaskCompleted,
    TeammateIdle,
}

/// A single hook definition from settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HookDefinition {
    /// The shell command to run.
    pub command: String,
    /// Optional timeout in milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
}

/// Hook configuration: maps lifecycle points to their hooks.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HookConfig {
    #[serde(flatten)]
    pub hooks: HashMap<HookPoint, Vec<HookDefinition>>,
}

// ---------------------------------------------------------------------------
// Hook execution result
// ---------------------------------------------------------------------------

/// Result from a pre-tool hook execution.
#[derive(Debug, Clone)]
pub enum HookDecision {
    /// Allow the tool call to proceed.
    Approve,
    /// Block the tool call with a reason.
    Block { reason: String },
    /// Modify the tool input.
    Modify { modified_input: serde_json::Value },
}

/// Result from a post-tool hook execution.
#[derive(Debug, Clone)]
pub struct PostHookResult {
    /// Optionally modified output.
    pub modified_output: Option<String>,
}

// ---------------------------------------------------------------------------
// Shell command hook output schema
// ---------------------------------------------------------------------------

/// JSON schema that a hook command may return on stdout.
///
/// A hook that produces no output (empty stdout) is treated as Approve.
/// A hook that outputs valid JSON can return:
/// - `{}` or `{"decision":"approve"}` — allow
/// - `{"decision":"block","reason":"..."}` — deny
/// - `{"decision":"modify","modifiedInput":{...}}` — modify
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct HookCommandOutput {
    #[serde(default)]
    decision: Option<String>,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default, rename = "modifiedInput")]
    modified_input: Option<serde_json::Value>,
}

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Default timeout for hook shell commands (5 seconds).
const DEFAULT_HOOK_TIMEOUT_MS: u64 = 5_000;

// ---------------------------------------------------------------------------
// Shell command execution (sync, with timeout)
// ---------------------------------------------------------------------------

/// Outcome of running a single shell-command hook.
#[derive(Debug)]
enum ShellHookOutcome {
    /// Command completed and produced parseable output.
    Completed(HookCommandOutput),
    /// Command timed out.
    TimedOut,
    /// Command failed or output was unparseable.
    Failed(String),
}

/// Run a shell command synchronously with a timeout.
///
/// Uses `std::thread::spawn` + `mpsc::channel` + `recv_timeout` so that a
/// hanging command does not block the caller beyond the deadline.
fn run_shell_command(command: &str, timeout_ms: u64, input_json: &str) -> ShellHookOutcome {
    let cmd = command.to_owned();
    let input = input_json.to_owned();
    let (tx, rx) = std::sync::mpsc::channel();

    std::thread::spawn(move || {
        let result = std::process::Command::new("sh")
            .arg("-c")
            .arg(&cmd)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn();
        match result {
            Ok(mut child) => {
                // Write input JSON to stdin.
                if let Some(ref mut stdin) = child.stdin {
                    use std::io::Write;
                    let _ = stdin.write_all(input.as_bytes());
                    // stdin is dropped here, closing the pipe.
                }
                match child.wait_with_output() {
                    Ok(output) => {
                        let stdout = String::from_utf8_lossy(&output.stdout);
                        let _ = tx.send((stdout.to_string(), output.status.success()));
                    }
                    Err(e) => {
                        let _ = tx.send((format!("wait error: {}", e), false));
                    }
                }
            }
            Err(e) => {
                let _ = tx.send((format!("spawn error: {}", e), false));
            }
        }
    });

    match rx.recv_timeout(Duration::from_millis(timeout_ms)) {
        Ok((stdout, _success)) => {
            let trimmed = stdout.trim();
            if trimmed.is_empty() {
                // Empty output means approve (no opinion).
                return ShellHookOutcome::Completed(HookCommandOutput {
                    decision: None,
                    reason: None,
                    modified_input: None,
                });
            }
            match serde_json::from_str::<HookCommandOutput>(trimmed) {
                Ok(parsed) => ShellHookOutcome::Completed(parsed),
                Err(e) => {
                    eprintln!("[hook] failed to parse JSON output: {}", e);
                    ShellHookOutcome::Failed(format!("JSON parse error: {}", e))
                }
            }
        }
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            eprintln!(
                "[hook] command timed out after {}ms: {}",
                timeout_ms, command
            );
            ShellHookOutcome::TimedOut
        }
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
            ShellHookOutcome::Failed("command thread panicked".to_string())
        }
    }
}

/// Convert a shell hook outcome into a HookDecision.
///
/// Timeout and parse failures default to Approve (fail-open) so that a
/// misconfigured hook does not block the agent.
fn outcome_to_decision(outcome: ShellHookOutcome, command: &str) -> HookDecision {
    match outcome {
        ShellHookOutcome::Completed(output) => {
            let decision = output
                .decision
                .as_deref()
                .unwrap_or("approve")
                .to_ascii_lowercase();
            match decision.as_str() {
                "block" => {
                    let reason = output
                        .reason
                        .unwrap_or_else(|| "blocked by hook".to_string());
                    HookDecision::Block { reason }
                }
                "modify" => {
                    let modified = output.modified_input.unwrap_or(serde_json::Value::Null);
                    HookDecision::Modify {
                        modified_input: modified,
                    }
                }
                _ => HookDecision::Approve,
            }
        }
        ShellHookOutcome::TimedOut => {
            eprintln!("[hook] timeout on command: {}", command);
            HookDecision::Approve
        }
        ShellHookOutcome::Failed(err) => {
            eprintln!("[hook] error on command {}: {}", command, err);
            HookDecision::Approve
        }
    }
}

// ---------------------------------------------------------------------------
// Builtin hooks
// ---------------------------------------------------------------------------

/// Run built-in hooks that execute before user-defined hooks.
///
/// Currently the only built-in hook is the audit hook which logs tool calls.
fn run_builtin_hooks(tool_name: &str, tool_input: &serde_json::Value) -> Vec<HookDecision> {
    // AuditHook: log the tool call for auditing purposes.
    eprintln!(
        "[audit] tool_call: tool={}, input_len={}",
        tool_name,
        tool_input.to_string().len()
    );
    // AuditHook never blocks — it only logs.
    vec![HookDecision::Approve]
}

// ---------------------------------------------------------------------------
// Hook executor
// ---------------------------------------------------------------------------

/// Execute all hooks for a given lifecycle point.
///
/// Iterates over `config.hooks[point]`, spawns each hook's shell command,
/// parses its JSON output, and collects the decisions. Any hook returning
/// Block causes an early return with that Block decision. Timeout or parse
/// errors default to Approve (fail-open).
pub async fn execute_hooks(
    point: &HookPoint,
    input: &serde_json::Value,
    config: &HookConfig,
) -> Vec<HookDecision> {
    let definitions = match config.hooks.get(point) {
        Some(defs) => defs,
        None => return vec![],
    };
    if definitions.is_empty() {
        return vec![];
    }

    let input_json = input.to_string();
    let mut decisions = Vec::with_capacity(definitions.len());

    for def in definitions {
        let timeout_ms = def.timeout_ms.unwrap_or(DEFAULT_HOOK_TIMEOUT_MS);
        let command = def.command.clone();
        let input_clone = input_json.clone();

        // Run the blocking shell command on a background thread.
        let outcome = tokio::task::spawn_blocking(move || {
            run_shell_command(&command, timeout_ms, &input_clone)
        })
        .await;

        let outcome = match outcome {
            Ok(o) => o,
            Err(e) => {
                eprintln!("[hook] spawn_blocking error: {}", e);
                decisions.push(HookDecision::Approve);
                continue;
            }
        };

        let decision = outcome_to_decision(outcome, &def.command);
        decisions.push(decision);
    }

    decisions
}

/// Execute pre-tool hooks and return the aggregate decision.
///
/// Runs built-in hooks first, then user-defined hooks. The first Block or
/// Modify wins; otherwise Approve.
pub async fn execute_pre_tool_hooks(
    tool_name: &str,
    tool_input: &serde_json::Value,
    config: &HookConfig,
) -> HookDecision {
    // 1. Built-in hooks first.
    for decision in run_builtin_hooks(tool_name, tool_input) {
        match decision {
            HookDecision::Block { reason } => return HookDecision::Block { reason },
            HookDecision::Modify { modified_input } => {
                return HookDecision::Modify { modified_input }
            }
            HookDecision::Approve => continue,
        }
    }

    // 2. User-defined hooks.
    let input = serde_json::json!({
        "tool_name": tool_name,
        "tool_input": tool_input,
    });
    let decisions = execute_hooks(&HookPoint::PreToolUse, &input, config).await;
    for decision in decisions {
        match decision {
            HookDecision::Block { reason } => return HookDecision::Block { reason },
            HookDecision::Modify { modified_input } => {
                return HookDecision::Modify { modified_input }
            }
            HookDecision::Approve => continue,
        }
    }
    HookDecision::Approve
}

/// Execute post-tool hooks and return optional modified output.
///
/// Runs user-defined PostToolUse hooks. If any returns Modify with a string
/// `modified_input`, it replaces the output.
pub async fn execute_post_tool_hooks(
    tool_name: &str,
    tool_output: &str,
    config: &HookConfig,
) -> PostHookResult {
    let input = serde_json::json!({
        "tool_name": tool_name,
        "tool_output": tool_output,
    });
    let decisions = execute_hooks(&HookPoint::PostToolUse, &input, config).await;
    let mut modified = None;
    for decision in decisions {
        if let HookDecision::Modify { modified_input } = decision {
            if let Some(s) = modified_input.as_str() {
                modified = Some(s.to_string());
            }
        }
    }
    PostHookResult {
        modified_output: modified,
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hook_command_output_parse_approve() {
        let json = r#"{"decision":"approve"}"#;
        let out: HookCommandOutput = serde_json::from_str(json).unwrap();
        assert_eq!(out.decision.as_deref(), Some("approve"));
        assert!(out.reason.is_none());
        assert!(out.modified_input.is_none());
    }

    #[test]
    fn hook_command_output_parse_block() {
        let json = r#"{"decision":"block","reason":"not allowed"}"#;
        let out: HookCommandOutput = serde_json::from_str(json).unwrap();
        assert_eq!(out.decision.as_deref(), Some("block"));
        assert_eq!(out.reason.as_deref(), Some("not allowed"));
    }

    #[test]
    fn hook_command_output_parse_modify() {
        let json = r#"{"decision":"modify","modifiedInput":{"key":"val"}}"#;
        let out: HookCommandOutput = serde_json::from_str(json).unwrap();
        assert_eq!(out.decision.as_deref(), Some("modify"));
        assert!(out.modified_input.is_some());
    }

    #[test]
    fn hook_command_output_empty_defaults_to_approve() {
        let json = r#"{}"#;
        let out: HookCommandOutput = serde_json::from_str(json).unwrap();
        assert!(out.decision.is_none());
    }

    #[test]
    fn outcome_to_decision_approve() {
        let output = HookCommandOutput {
            decision: None,
            reason: None,
            modified_input: None,
        };
        let decision = outcome_to_decision(ShellHookOutcome::Completed(output), "echo");
        assert!(matches!(decision, HookDecision::Approve));
    }

    #[test]
    fn outcome_to_decision_block() {
        let output = HookCommandOutput {
            decision: Some("block".to_string()),
            reason: Some("forbidden".to_string()),
            modified_input: None,
        };
        let decision = outcome_to_decision(ShellHookOutcome::Completed(output), "echo");
        match decision {
            HookDecision::Block { reason } => assert_eq!(reason, "forbidden"),
            other => panic!("expected Block, got {:?}", other),
        }
    }

    #[test]
    fn outcome_to_decision_modify() {
        let val = serde_json::json!({"x": 1});
        let output = HookCommandOutput {
            decision: Some("modify".to_string()),
            reason: None,
            modified_input: Some(val.clone()),
        };
        let decision = outcome_to_decision(ShellHookOutcome::Completed(output), "echo");
        match decision {
            HookDecision::Modify { modified_input } => assert_eq!(modified_input, val),
            other => panic!("expected Modify, got {:?}", other),
        }
    }

    #[test]
    fn outcome_to_decision_timeout_is_approve() {
        let decision = outcome_to_decision(ShellHookOutcome::TimedOut, "sleep 999");
        assert!(matches!(decision, HookDecision::Approve));
    }

    #[test]
    fn outcome_to_decision_failed_is_approve() {
        let decision = outcome_to_decision(ShellHookOutcome::Failed("oops".to_string()), "bad-cmd");
        assert!(matches!(decision, HookDecision::Approve));
    }

    #[tokio::test]
    async fn execute_hooks_empty_config_returns_empty() {
        let config = HookConfig::default();
        let decisions =
            execute_hooks(&HookPoint::PreToolUse, &serde_json::json!({}), &config).await;
        assert!(decisions.is_empty());
    }

    #[tokio::test]
    async fn execute_hooks_no_hooks_for_point_returns_empty() {
        let mut config = HookConfig::default();
        config.hooks.insert(
            HookPoint::PostToolUse,
            vec![HookDefinition {
                command: "echo".to_string(),
                timeout_ms: None,
            }],
        );
        let decisions =
            execute_hooks(&HookPoint::PreToolUse, &serde_json::json!({}), &config).await;
        assert!(decisions.is_empty());
    }

    #[tokio::test]
    async fn execute_hooks_echo_approve() {
        let mut config = HookConfig::default();
        config.hooks.insert(
            HookPoint::PreToolUse,
            vec![HookDefinition {
                command: r#"echo '{"decision":"approve"}'"#.to_string(),
                timeout_ms: Some(3000),
            }],
        );
        let decisions = execute_hooks(
            &HookPoint::PreToolUse,
            &serde_json::json!({"tool_name": "Bash"}),
            &config,
        )
        .await;
        assert_eq!(decisions.len(), 1);
        assert!(matches!(decisions[0], HookDecision::Approve));
    }

    #[tokio::test]
    async fn execute_hooks_echo_block() {
        let mut config = HookConfig::default();
        config.hooks.insert(
            HookPoint::PreToolUse,
            vec![HookDefinition {
                command: r#"echo '{"decision":"block","reason":"forbidden"}'"#.to_string(),
                timeout_ms: Some(3000),
            }],
        );
        let decisions = execute_hooks(
            &HookPoint::PreToolUse,
            &serde_json::json!({"tool_name": "Bash"}),
            &config,
        )
        .await;
        assert_eq!(decisions.len(), 1);
        match &decisions[0] {
            HookDecision::Block { reason } => assert_eq!(reason, "forbidden"),
            other => panic!("expected Block, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn execute_hooks_empty_output_is_approve() {
        let mut config = HookConfig::default();
        // `true` exits 0 with no output.
        config.hooks.insert(
            HookPoint::PreToolUse,
            vec![HookDefinition {
                command: "true".to_string(),
                timeout_ms: Some(3000),
            }],
        );
        let decisions =
            execute_hooks(&HookPoint::PreToolUse, &serde_json::json!({}), &config).await;
        assert_eq!(decisions.len(), 1);
        assert!(matches!(decisions[0], HookDecision::Approve));
    }

    #[tokio::test]
    async fn execute_hooks_timeout_is_approve() {
        let mut config = HookConfig::default();
        config.hooks.insert(
            HookPoint::PreToolUse,
            vec![HookDefinition {
                command: "sleep 10".to_string(),
                timeout_ms: Some(100), // 100ms — will time out
            }],
        );
        let decisions =
            execute_hooks(&HookPoint::PreToolUse, &serde_json::json!({}), &config).await;
        assert_eq!(decisions.len(), 1);
        assert!(matches!(decisions[0], HookDecision::Approve));
    }

    #[tokio::test]
    async fn execute_pre_tool_hooks_includes_builtin_audit() {
        let config = HookConfig::default();
        let decision =
            execute_pre_tool_hooks("Bash", &serde_json::json!({"command": "ls"}), &config).await;
        // No user hooks, built-in audit approves.
        assert!(matches!(decision, HookDecision::Approve));
    }

    #[tokio::test]
    async fn execute_post_tool_hooks_no_hooks() {
        let config = HookConfig::default();
        let result = execute_post_tool_hooks("Bash", "output", &config).await;
        assert!(result.modified_output.is_none());
    }

    #[tokio::test]
    async fn execute_post_tool_hooks_modify_output() {
        let mut config = HookConfig::default();
        config.hooks.insert(
            HookPoint::PostToolUse,
            vec![HookDefinition {
                command: r#"echo '{"decision":"modify","modifiedInput":"changed"}'"#.to_string(),
                timeout_ms: Some(3000),
            }],
        );
        let result = execute_post_tool_hooks("Bash", "original", &config).await;
        assert_eq!(result.modified_output.as_deref(), Some("changed"));
    }

    #[test]
    fn run_builtin_hooks_always_approve() {
        let decisions = run_builtin_hooks("Bash", &serde_json::json!({"cmd": "ls"}));
        assert!(decisions.len() >= 1);
        assert!(matches!(decisions[0], HookDecision::Approve));
    }

    #[tokio::test]
    async fn pre_tool_hooks_block_short_circuits() {
        let mut config = HookConfig::default();
        config.hooks.insert(
            HookPoint::PreToolUse,
            vec![
                HookDefinition {
                    command: r#"echo '{"decision":"block","reason":"denied"}'"#.to_string(),
                    timeout_ms: Some(3000),
                },
                HookDefinition {
                    command: r#"echo '{"decision":"approve"}'"#.to_string(),
                    timeout_ms: Some(3000),
                },
            ],
        );
        let decision =
            execute_pre_tool_hooks("Bash", &serde_json::json!({"command": "rm -rf /"}), &config)
                .await;
        match decision {
            HookDecision::Block { reason } => assert_eq!(reason, "denied"),
            other => panic!("expected Block, got {:?}", other),
        }
    }
}
