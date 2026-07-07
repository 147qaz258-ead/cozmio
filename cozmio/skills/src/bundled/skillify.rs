//! Bundled skill: skillify — capture a session's repeatable process as a skill.
//!
//! Analyzes the current session and interviews the user to create a
//! reusable SKILL.md file. Ant-only.

use std::collections::HashMap;

use super::super::bundled_skills::{BundledSkillDefinition, ContentBlock};

const SKILLIFY_PROMPT: &str = r#"# Skillify

You are capturing this session's repeatable process as a reusable skill.

## Your Task

### Step 1: Analyze the Session

Before asking any questions, analyze the session to identify:
- What repeatable process was performed
- What the inputs/parameters were
- The distinct steps (in order)
- The success artifacts/criteria (e.g. not just "writing code," but "an open PR with CI fully passing") for each step
- Where the user corrected or steered you
- What tools and permissions were needed
- What agents were used
- What the goals and success artifacts were

### Step 2: Interview the User

You will use the AskUserQuestion to understand what the user wants to automate. Important notes:
- Use AskUserQuestion for ALL questions! Never ask questions via plain text.
- For each round, iterate as much as needed until the user is happy.
- The user always has a freeform "Other" option to type edits or feedback -- do NOT add your own "Needs tweaking" or "I'll provide edits" option. Just offer the substantive choices.

**Round 1: High level confirmation**
- Suggest a name and description for the skill based on your analysis. Ask the user to confirm or rename.
- Suggest high-level goal(s) and specific success criteria for the skill.

**Round 2: More details**
- Present the high-level steps you identified as a numbered list. Tell the user you will dig into the detail in the next round.
- If you think the skill will require arguments, suggest arguments based on what you observed. Make sure you understand what someone would need to provide.
- If it's not clear, ask if this skill should run inline (in the current conversation) or forked (as a sub-agent with its own context). Forked is better for self-contained tasks that don't need mid-process user input; inline is better when the user wants to steer mid-process.
- Ask where the skill should be saved. Suggest a default based on context (repo-specific workflows → repo, cross-repo personal workflows → user). Options:
  - **This repo** (`.claude/skills/<name>/SKILL.md`) — for workflows specific to this project
  - **Personal** (`~/.claude/skills/<name>/SKILL.md`) — follows you across all repos

**Round 3: Breaking down each step**
For each major step, if it's not glaringly obvious, ask:
- What does this step produce that later steps need? (data, artifacts, IDs)
- What proves that this step succeeded, and that we can move on?
- Should the user be asked to confirm before proceeding? (especially for irreversible actions like merging, sending messages, or destructive operations)
- Are any steps independent and could run in parallel? (e.g., posting to Slack and monitoring CI at the same time)
- How should the skill be executed? (e.g. always use a Task agent to conduct code review, or invoke an agent team for a set of concurrent steps)
- What are the hard constraints or hard preferences? Things that must or must not happen?

You may do multiple rounds of AskUserQuestion here, one round per step, especially if there are more than 3 steps or many clarification questions. Iterate as much as needed.

IMPORTANT: Pay special attention to places where the user corrected you during the session, to help inform your design.

**Round 4: Final questions**
- Confirm when this skill should be invoked, and suggest/confirm trigger phrases too.
- You can also ask for any other gotchas or things to watch out for, if it's still unclear.

Stop interviewing once you have enough information. IMPORTANT: Don't over-ask for simple processes!

### Step 3: Write the SKILL.md

Create the skill directory and file at the location the user chose in Round 2.

Use this format:

```markdown
---
name: {{skill-name}}
description: {{one-line description}}
allowed-tools:
  {{list of tool permission patterns observed during session}}
when_to_use: {{detailed description of when Claude should automatically invoke this skill}}
argument-hint: "{{hint showing argument placeholders}}"
arguments:
  {{list of argument names}}
context: {{inline or fork -- omit for inline}}
---

# {{Skill Title}}
Description of skill

## Inputs
- `$arg_name`: Description of this input

## Goal
Clearly stated goal for this workflow.

## Steps

### 1. Step Name
What to do in this step.

**Success criteria**: ALWAYS include this!
```

**Per-step annotations**:
- **Success criteria** is REQUIRED on every step.
- **Execution**: `Direct` (default), `Task agent`, `Teammate`, or `[human]`. Only needs specifying if not Direct.
- **Artifacts**: Data this step produces that later steps need. Only include if later steps depend on it.
- **Human checkpoint**: When to pause and ask the user before proceeding.
- **Rules**: Hard rules for the workflow.

**Frontmatter rules:**
- `allowed-tools`: Minimum permissions needed
- `context`: Only set `context: fork` for self-contained skills
- `when_to_use` is CRITICAL — tells the model when to auto-invoke
- `arguments` and `argument-hint`: Only include if the skill takes parameters

### Step 4: Confirm and Save

Before writing the file, output the complete SKILL.md content as a yaml code block in your response so the user can review it. Then ask for confirmation using AskUserQuestion.

After writing, tell the user:
- Where the skill was saved
- How to invoke it: `/<skill-name> [arguments]`
- That they can edit the SKILL.md directly to refine it"#;

fn get_prompt(args: &str) -> Vec<ContentBlock> {
    let mut prompt = SKILLIFY_PROMPT.to_string();
    if !args.is_empty() {
        prompt.push_str(&format!(
            "\n\n## User Description\n\nThe user described this process as: \"{}\"",
            args
        ));
    }
    vec![ContentBlock::Text { text: prompt }]
}

/// Return the bundled skill definition for `/skillify`.
pub fn skillify_skill() -> BundledSkillDefinition {
    BundledSkillDefinition {
        name: "skillify".to_string(),
        description: "Capture this session's repeatable process into a skill. Call at end of the process you want to capture with an optional description.".to_string(),
        aliases: vec![],
        when_to_use: None,
        argument_hint: Some("[description of the process you want to capture]".to_string()),
        allowed_tools: vec![
            "Read".to_string(),
            "Write".to_string(),
            "Edit".to_string(),
            "Glob".to_string(),
            "Grep".to_string(),
            "AskUserQuestion".to_string(),
            "Bash(mkdir:*)".to_string(),
        ],
        model: None,
        disable_model_invocation: true,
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
    fn prompt_contains_steps() {
        let blocks = get_prompt("");
        match &blocks[0] {
            ContentBlock::Text { text } => {
                assert!(text.contains("Step 1"));
                assert!(text.contains("Step 2"));
                assert!(text.contains("Step 3"));
                assert!(text.contains("Step 4"));
            }
            _ => panic!("expected text block"),
        }
    }

    #[test]
    fn args_become_user_description() {
        let blocks = get_prompt("deploy workflow");
        match &blocks[0] {
            ContentBlock::Text { text } => {
                assert!(text.contains("deploy workflow"));
            }
            _ => panic!("expected text block"),
        }
    }
}
