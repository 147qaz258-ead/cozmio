//! Bundled skill: update-config — configure Claude Code via settings.json.
//!
//! Automated behaviors require hooks configured in settings.json.
//! Also handles permissions, env vars, and settings file management.

use std::collections::HashMap;

use super::super::bundled_skills::{BundledSkillDefinition, ContentBlock};
use super::update_config_prompts::*;

fn get_prompt(args: &str) -> Vec<ContentBlock> {
    let prompt = if args.starts_with("[hooks-only]") {
        let req = &args["[hooks-only]".len()..];
        let mut prompt = format!("{}\n\n{}", HOOKS_DOCS, HOOK_VERIFICATION_FLOW);
        if !req.trim().is_empty() {
            prompt.push_str(&format!("\n\n## Task\n\n{}", req.trim()));
        }
        prompt
    } else {
        let mut prompt = UPDATE_CONFIG_PROMPT.to_string();

        // In the original TS, a JSON schema is generated dynamically from
        // Zod types via generateSettingsSchema(). Cozmio does not have Zod
        // or a runtime JSON schema generator, so we include a placeholder.
        prompt.push_str("\n\n<!-- Settings JSON Schema is generated at build time -->\n");

        prompt.push_str(&format!(
            "\n\n{}\n\n{}\n\n{}",
            SETTINGS_EXAMPLES_DOCS, HOOKS_DOCS, HOOK_VERIFICATION_FLOW
        ));

        if !args.is_empty() {
            prompt.push_str(&format!("\n\n## User Request\n\n{}", args));
        }
        prompt
    };

    vec![ContentBlock::Text { text: prompt }]
}

/// Return the bundled skill definition for `/update-config`.
pub fn update_config_skill() -> BundledSkillDefinition {
    BundledSkillDefinition {
        name: "update-config".to_string(),
        description: r#"Use this skill to configure the Claude Code harness via settings.json. Automated behaviors ("from now on when X", "each time X", "whenever X", "before/after X") require hooks configured in settings.json - the harness executes these, not Claude, so memory/preferences cannot fulfill them. Also use for: permissions ("allow X", "add permission", "move permission to"), env vars ("set X=Y"), hook troubleshooting, or any changes to settings.json/settings.local.json files. Examples: "allow npm commands", "add bq permission to global settings", "move permission to user settings", "set DEBUG=true", "when claude stops show X". For simple settings like theme/model, use Config tool."#.to_string(),
        aliases: vec![],
        when_to_use: None,
        argument_hint: None,
        allowed_tools: vec!["Read".to_string()],
        model: None,
        disable_model_invocation: false,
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
    fn prompt_contains_hooks_docs() {
        let blocks = get_prompt("");
        match &blocks[0] {
            ContentBlock::Text { text } => {
                assert!(text.contains("Hooks Configuration"));
            }
            _ => panic!("expected text block"),
        }
    }

    #[test]
    fn hooks_only_mode() {
        let blocks = get_prompt("[hooks-only] add a pre-commit hook");
        match &blocks[0] {
            ContentBlock::Text { text } => {
                assert!(text.contains("add a pre-commit hook"));
                assert!(!text.contains("Update Config Skill"));
            }
            _ => panic!("expected text block"),
        }
    }

    #[test]
    fn user_request_appended() {
        let blocks = get_prompt("allow npm commands");
        match &blocks[0] {
            ContentBlock::Text { text } => {
                assert!(text.contains("allow npm commands"));
            }
            _ => panic!("expected text block"),
        }
    }

    #[test]
    fn prompt_contains_schema_placeholder() {
        let blocks = get_prompt("");
        match &blocks[0] {
            ContentBlock::Text { text } => {
                assert!(text.contains("Settings JSON Schema is generated at build time"));
            }
            _ => panic!("expected text block"),
        }
    }

    #[test]
    fn hooks_only_omits_settings_examples() {
        let blocks = get_prompt("[hooks-only] add a hook");
        match &blocks[0] {
            ContentBlock::Text { text } => {
                assert!(!text.contains("Settings File Locations"));
            }
            _ => panic!("expected text block"),
        }
    }

    #[test]
    fn normal_mode_includes_settings_examples() {
        let blocks = get_prompt("");
        match &blocks[0] {
            ContentBlock::Text { text } => {
                assert!(text.contains("Settings File Locations"));
            }
            _ => panic!("expected text block"),
        }
    }

    #[test]
    fn normal_mode_includes_merging_examples() {
        let blocks = get_prompt("");
        match &blocks[0] {
            ContentBlock::Text { text } => {
                assert!(text.contains("WRONG"));
                assert!(text.contains("RIGHT"));
            }
            _ => panic!("expected text block"),
        }
    }

    #[test]
    fn skill_definition_fields() {
        let def = update_config_skill();
        assert_eq!(def.name, "update-config");
        assert!(def.user_invocable);
        assert_eq!(def.allowed_tools, vec!["Read".to_string()]);
        assert!(def.files.is_empty());
    }
}
