//! Bundled skill: debug — diagnose Claude Code session issues.
//!
//! Enable debug logging for the current session and help diagnose issues
//! by reading the session debug log.

use std::collections::HashMap;

use super::super::bundled_skills::{BundledSkillDefinition, ContentBlock};

const DEFAULT_DEBUG_LINES_READ: usize = 20;

fn get_prompt(args: &str) -> Vec<ContentBlock> {
    let issue_description = if args.trim().is_empty() {
        "The user did not describe a specific issue. Read the debug log and summarize any errors, warnings, or notable issues.".to_string()
    } else {
        args.to_string()
    };

    let prompt = format!(
        r#"# Debug Skill

Help the user debug an issue they're encountering in this current Claude Code session.

## Debug Logging

Debug logging should be enabled for this session. The debug log captures all events including tool calls, model requests, and system events.

For additional context, grep for [ERROR] and [WARN] lines across the full debug log.

## Issue Description

{issue_description}

## Instructions

1. Review the user's issue description
2. Look for [ERROR] and [WARN] entries in the debug log, stack traces, and failure patterns
3. Explain what you found in plain language
4. Suggest concrete fixes or next steps"#,
        issue_description = issue_description,
    );

    vec![ContentBlock::Text { text: prompt }]
}

/// Return the bundled skill definition for `/debug`.
pub fn debug_skill() -> BundledSkillDefinition {
    BundledSkillDefinition {
        name: "debug".to_string(),
        description: "Enable debug logging for this session and help diagnose issues".to_string(),
        aliases: vec![],
        when_to_use: None,
        argument_hint: Some("[issue description]".to_string()),
        allowed_tools: vec!["Read".to_string(), "Grep".to_string(), "Glob".to_string()],
        model: None,
        disable_model_invocation: true,
        user_invocable: true,
        is_enabled: None,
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
    fn empty_args_gives_default_description() {
        let blocks = get_prompt("");
        match &blocks[0] {
            ContentBlock::Text { text } => {
                assert!(text.contains("did not describe a specific issue"));
            }
            _ => panic!("expected text block"),
        }
    }

    #[test]
    fn args_become_issue_description() {
        let blocks = get_prompt("model keeps timing out");
        match &blocks[0] {
            ContentBlock::Text { text } => {
                assert!(text.contains("model keeps timing out"));
            }
            _ => panic!("expected text block"),
        }
    }
}
