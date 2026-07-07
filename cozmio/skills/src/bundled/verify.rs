//! Bundled skill: verify — verify a code change does what it should.
//!
//! Verify that a code change actually does what it's supposed to by
//! running the app and observing behavior.

use std::collections::HashMap;

use super::super::bundled_skills::{BundledSkillDefinition, ContentBlock};

const VERIFY_PROMPT: &str = r#"# Verify

Use this skill when the user wants confidence that a feature, fix, or refactor actually works.

## Goal
Turn vague "it should work" claims into concrete evidence.

## Workflow
1. Identify the exact behavior that must be proven.
2. Prefer existing tests first.
3. If coverage is missing, run the narrowest direct verification commands available.
4. If direct automation is not enough, describe the manual validation steps and gather concrete observable evidence.
5. Report only what was actually verified.

## Verification order
1. Existing tests
2. Typecheck / build
3. Narrow direct command checks
4. Manual or interactive validation

## Rules
- Do not say a change is complete without evidence.
- If a check fails, include the failure clearly.
- If no realistic verification path exists, say that explicitly instead of bluffing.
- Prefer concise evidence summaries over noisy logs.

## Output
- What was verified
- Which commands/tests were run
- What passed
- What failed or remains unverified"#;

fn get_prompt(args: &str) -> Vec<ContentBlock> {
    let mut prompt = VERIFY_PROMPT.to_string();
    if !args.is_empty() {
        prompt.push_str(&format!("\n## User Request\n\n{}", args));
    }
    vec![ContentBlock::Text { text: prompt }]
}

/// Return the bundled skill definition for `/verify`.
pub fn verify_skill() -> BundledSkillDefinition {
    BundledSkillDefinition {
        name: "verify".to_string(),
        description: "Verify that a code change actually does what it's supposed to by running the app and observing behavior.".to_string(),
        aliases: vec![],
        when_to_use: Some("Use when asked to verify a PR, confirm a fix works, test a change manually, check that a feature works, or validate local changes before pushing.".to_string()),
        argument_hint: None,
        allowed_tools: vec![],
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
    fn prompt_contains_goal() {
        let blocks = get_prompt("");
        match &blocks[0] {
            ContentBlock::Text { text } => assert!(text.contains("Turn vague")),
            _ => panic!("expected text block"),
        }
    }

    #[test]
    fn args_add_user_request() {
        let blocks = get_prompt("check the login flow works");
        match &blocks[0] {
            ContentBlock::Text { text } => {
                assert!(text.contains("check the login flow works"));
                assert!(text.contains("## User Request"));
            }
            _ => panic!("expected text block"),
        }
    }

    #[test]
    fn no_args_no_user_request_section() {
        let blocks = get_prompt("");
        match &blocks[0] {
            ContentBlock::Text { text } => {
                assert!(!text.contains("## User Request"));
            }
            _ => panic!("expected text block"),
        }
    }

    #[test]
    fn skill_definition_fields() {
        let def = verify_skill();
        assert_eq!(def.name, "verify");
        assert!(def.user_invocable);
        assert!(def.files.is_empty());
        assert!(def.when_to_use.is_some());
    }
}
