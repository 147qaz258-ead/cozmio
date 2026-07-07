//! Bundled skill: claude-in-chrome — automate Chrome browser interaction.
//!
//! Automates the user's Chrome browser to interact with web pages:
//! clicking elements, filling forms, capturing screenshots, etc.

use std::collections::HashMap;

use super::super::bundled_skills::{BundledSkillDefinition, ContentBlock};

const SKILL_ACTIVATION_MESSAGE: &str = r#"
Now that this skill is invoked, you have access to Chrome browser automation tools. You can now use the mcp__claude-in-chrome__* tools to interact with web pages.

IMPORTANT: Start by calling mcp__claude-in-chrome__tabs_context_mcp to get information about the user's current browser tabs.
"#;

const BASE_CHROME_PROMPT: &str = r#"# Claude in Chrome

You have access to Chrome browser automation tools via the claude-in-chrome MCP server. Use these tools to interact with web pages on the user's behalf.

## Available Tools

- `mcp__claude-in-chrome__*` — A family of tools for browser automation including:
  - `tabs_context_mcp` — Get information about open tabs
  - `screenshot_mcp` — Capture screenshots
  - `click_mcp` — Click elements
  - `fill_mcp` — Fill form fields
  - `navigate_mcp` — Navigate to URLs
  - `evaluate_mcp` — Run JavaScript in the page

## Guidelines

1. Always start by getting tab context with `tabs_context_mcp`
2. Ask the user which tab/page they want to interact with if unclear
3. Take screenshots to verify actions
4. Be careful with forms — confirm before submitting"#;

fn get_prompt(args: &str) -> Vec<ContentBlock> {
    let mut prompt = format!("{}\n{}", BASE_CHROME_PROMPT, SKILL_ACTIVATION_MESSAGE);
    if !args.is_empty() {
        prompt.push_str(&format!("\n## Task\n\n{}", args));
    }
    vec![ContentBlock::Text { text: prompt }]
}

/// Return the bundled skill definition for `/claude-in-chrome`.
pub fn claude_in_chrome_skill() -> BundledSkillDefinition {
    BundledSkillDefinition {
        name: "claude-in-chrome".to_string(),
        description: "Automates your Chrome browser to interact with web pages - clicking elements, filling forms, capturing screenshots, reading console logs, and navigating sites. Opens pages in new tabs within your existing Chrome session. Requires site-level permissions before executing (configured in the extension).".to_string(),
        aliases: vec![],
        when_to_use: Some("When the user wants to interact with web pages, automate browser tasks, capture screenshots, read console logs, or perform any browser-based actions. Always invoke BEFORE attempting to use any mcp__claude-in-chrome__* tools.".to_string()),
        argument_hint: None,
        allowed_tools: vec![
            // MCP tool names for claude-in-chrome — these are populated at
            // runtime by the MCP connection. Listed here as documentation.
        ],
        model: None,
        disable_model_invocation: false,
        user_invocable: true,
        is_enabled: None, // In TS: shouldAutoEnableClaudeInChrome()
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
    fn prompt_includes_activation_message() {
        let blocks = get_prompt("");
        match &blocks[0] {
            ContentBlock::Text { text } => {
                assert!(text.contains("tabs_context_mcp"));
            }
            _ => panic!("expected text block"),
        }
    }

    #[test]
    fn prompt_includes_task_section() {
        let blocks = get_prompt("check my email");
        match &blocks[0] {
            ContentBlock::Text { text } => {
                assert!(text.contains("check my email"));
            }
            _ => panic!("expected text block"),
        }
    }
}
