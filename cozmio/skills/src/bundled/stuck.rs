//! Bundled skill: stuck — diagnose frozen/slow Claude Code sessions.
//!
//! Investigate other Claude Code processes on the machine and post a
//! diagnostic report. Ant-only.

use std::collections::HashMap;

use super::super::bundled_skills::{BundledSkillDefinition, ContentBlock};

const STUCK_PROMPT: &str = r#"# /stuck — diagnose frozen/slow Claude Code sessions

The user thinks another Claude Code session on this machine is frozen, stuck, or very slow. Investigate and post a report.

## What to look for

Scan for other Claude Code processes (excluding the current one). Process names are typically `claude` (installed) or `cli` (native dev build).

Signs of a stuck session:
- **High CPU (≥90%) sustained** — likely an infinite loop. Sample twice, 1-2s apart, to confirm it's not a transient spike.
- **Process state `D` (uninterruptible sleep)** — often an I/O hang. The `state` column in `ps` output; first character matters (ignore modifiers like `+`, `s`, `<`).
- **Process state `T` (stopped)** — user probably hit Ctrl+Z by accident.
- **Process state `Z` (zombie)** — parent isn't reaping.
- **Very high RSS (≥4GB)** — possible memory leak making the session sluggish.
- **Stuck child process** — a hung `git`, `node`, or shell subprocess can freeze the parent. Check `pgrep -lP <pid>` for each session.

## Investigation steps

1. **List all Claude Code processes** (macOS/Linux):
   ```
   ps -axo pid=,pcpu=,rss=,etime=,state=,comm=,command= | grep -E '(claude|cli)' | grep -v grep
   ```
   Filter to rows where `comm` is `claude` or (`cli` AND the command path contains "claude").

2. **For anything suspicious**, gather more context:
   - Child processes: `pgrep -lP <pid>`
   - If high CPU: sample again after 1-2s to confirm it's sustained
   - If a child looks hung (e.g., a git command), note its full command line with `ps -p <child_pid> -o command=`
   - Check the session's debug log if you can infer the session ID: `~/.claude/debug/<session-id>.txt`

3. **Consider a stack dump** for a truly frozen process (advanced, optional):
   - macOS: `sample <pid> 3` gives a 3-second native stack sample
   - This is big — only grab it if the process is clearly hung and you want to know *why*

## Report

**Only post if you actually found something stuck.** If every session looks healthy, tell the user that directly.

If you did find a stuck/slow session, format the report as:

1. **One-line summary** — hostname, Claude Code version, and a terse symptom
2. **Full diagnostic dump** — PID, CPU%, RSS, state, uptime, command line, child processes, diagnosis

If Slack MCP isn't available, format the report as a message the user can copy-paste.

## Notes
- Don't kill or signal any processes — this is diagnostic only.
- If the user gave an argument (e.g., a specific PID or symptom), focus there first."#;

fn get_prompt(args: &str) -> Vec<ContentBlock> {
    let mut prompt = STUCK_PROMPT.to_string();
    if !args.is_empty() {
        prompt.push_str(&format!("\n## User-provided context\n\n{}\n", args));
    }
    vec![ContentBlock::Text { text: prompt }]
}

/// Return the bundled skill definition for `/stuck`.
pub fn stuck_skill() -> BundledSkillDefinition {
    BundledSkillDefinition {
        name: "stuck".to_string(),
        description: "[ANT-ONLY] Investigate frozen/stuck/slow Claude Code sessions on this machine and post a diagnostic report.".to_string(),
        aliases: vec![],
        when_to_use: None,
        argument_hint: None,
        allowed_tools: vec![],
        model: None,
        disable_model_invocation: false,
        user_invocable: true,
        is_enabled: None, // In TS: ant-only guard
        hooks: None,
        context: None,
        agent: None,
        files: HashMap::new(),
        get_prompt_for_command: get_prompt,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_contains_investigation_steps() {
        let blocks = get_prompt("");
        match &blocks[0] {
            ContentBlock::Text { text } => {
                assert!(text.contains("Investigation steps"));
                assert!(text.contains("ps -axo"));
            }
            _ => panic!("expected text block"),
        }
    }

    #[test]
    fn args_add_user_context() {
        let blocks = get_prompt("PID 12345 at 100% CPU");
        match &blocks[0] {
            ContentBlock::Text { text } => {
                assert!(text.contains("PID 12345"));
            }
            _ => panic!("expected text block"),
        }
    }
}
