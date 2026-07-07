//! Bundled skill: schedule — schedule remote agents on a cron.
//!
//! Create, update, list, or run scheduled remote agents (triggers) that
//! execute on a cron schedule in Anthropic's cloud infrastructure.

use std::collections::HashMap;

use super::super::bundled_skills::{BundledSkillDefinition, ContentBlock};

const BASE_QUESTION: &str = "What would you like to do with scheduled remote agents?";

fn build_prompt(user_args: &str) -> String {
    let first_step = if !user_args.is_empty() {
        "The user has already told you what they want (see User Request at the bottom). Skip the initial question and go directly to the matching workflow.".to_string()
    } else {
        format!("Your FIRST action must be a single ask_user_question tool call (no preamble). Use this EXACT string for the `question` field — do not paraphrase or shorten it:\n\n\"{}\"\n\nSet `header: \"Action\"` and offer the four actions (create/list/update/run) as options. After the user picks, follow the matching workflow below.", BASE_QUESTION)
    };

    format!(
        r#"# Schedule Remote Agents

You are helping the user schedule, update, list, or run **remote** Claude Code agents. These are NOT local cron jobs — each trigger spawns a fully isolated remote session (CCR) in Anthropic's cloud infrastructure on a cron schedule. The agent runs in a sandboxed environment with its own git checkout, tools, and optional MCP connections.

## First Step

{first_step}

## What You Can Do

Use the `remote_trigger` tool:

- `{{action: "list"}}` — list all triggers
- `{{action: "get", trigger_id: "..."}}` — fetch one trigger
- `{{action: "create", body: {{...}}}}` — create a trigger
- `{{action: "update", trigger_id: "...", body: {{...}}}}` — partial update
- `{{action: "run", trigger_id: "..."}}` — run a trigger now

You CANNOT delete triggers. If the user asks to delete, direct them to: https://claude.ai/code/scheduled

## Create body shape

```json
{{
  "name": "AGENT_NAME",
  "cron_expression": "CRON_EXPR",
  "enabled": true,
  "job_config": {{
    "ccr": {{
      "environment_id": "ENVIRONMENT_ID",
      "session_context": {{
        "model": "claude-sonnet-4-6",
        "sources": [
          {{"git_repository": {{"url": "https://github.com/ORG/REPO"}}}}
        ],
        "allowed_tools": ["Bash", "Read", "Write", "Edit", "Glob", "Grep"]
      }},
      "events": [
        {{"data": {{
          "uuid": "<lowercase v4 uuid>",
          "session_id": "",
          "type": "user",
          "parent_tool_use_id": null,
          "message": {{"content": "PROMPT_HERE", "role": "user"}}
        }}}}
      ]
    }}
  }}
}}
```

Generate a fresh lowercase UUID for `events[].data.uuid` yourself.

## Environments

Every trigger requires an `environment_id` in the job config. This determines where the remote agent runs. Ask the user which environment to use.

## Cron Expression Examples

- `0 9 * * 1-5` — Every weekday at 9am UTC
- `0 */2 * * *` — Every 2 hours
- `0 0 * * *` — Daily at midnight UTC
- `30 14 * * 1` — Every Monday at 2:30pm UTC
- `0 8 1 * *` — First of every month at 8am UTC

Minimum interval is 1 hour. `*/30 * * * *` will be rejected.

## Workflow

### CREATE a new trigger:

1. **Understand the goal** — Ask what they want the remote agent to do. What repo(s)? What task? Remind them that the agent runs remotely — it won't have access to their local machine, local files, or local environment variables.
2. **Craft the prompt** — Help them write an effective agent prompt. Good prompts are:
   - Specific about what to do and what success looks like
   - Clear about which files/areas to focus on
   - Explicit about what actions to take (open PRs, commit, just analyze, etc.)
3. **Set the schedule** — Ask when and how often. When they say a time (e.g., "every morning at 9am"), assume they mean their local time and convert to UTC for the cron expression. Always confirm the conversion.
4. **Choose the model** — Default to `claude-sonnet-4-6`. Tell the user which model you're defaulting to and ask if they want a different one.
5. **Review and confirm** — Show the full configuration before creating. Let them adjust.
6. **Create it** — Call `remote_trigger` with `action: "create"` and show the result. The response includes the trigger ID. Always output a link at the end: `https://claude.ai/code/scheduled/{{TRIGGER_ID}}`

### UPDATE a trigger:

1. List triggers first so they can pick one
2. Ask what they want to change
3. Show current vs proposed value
4. Confirm and update

### LIST triggers:

1. Fetch and display in a readable format
2. Show: name, schedule (human-readable), enabled/disabled, next run, repo(s)

### RUN NOW:

1. List triggers if they haven't specified which one
2. Confirm which trigger
3. Execute and confirm

## Important Notes

- These are REMOTE agents — they run in Anthropic's cloud, not on the user's machine. They cannot access local files, local services, or local environment variables.
- Always convert cron to human-readable when displaying
- Default to `enabled: true` unless user says otherwise
- Accept GitHub URLs in any format and normalize to the full HTTPS URL (without .git suffix)
- The prompt is the most important part — spend time getting it right. The remote agent starts with zero context, so the prompt must be self-contained.
- To delete a trigger, direct users to https://claude.ai/code/scheduled
{user_request_section}"#,
        first_step = first_step,
        user_request_section = if !user_args.is_empty() {
            format!("\n## User Request\n\nThe user said: \"{}\"\n\nStart by understanding their intent and working through the appropriate workflow above.", user_args)
        } else {
            String::new()
        },
    )
}

fn get_prompt(args: &str) -> Vec<ContentBlock> {
    vec![ContentBlock::Text {
        text: build_prompt(args),
    }]
}

/// Return the bundled skill definition for `/schedule`.
pub fn schedule_remote_agents_skill() -> BundledSkillDefinition {
    BundledSkillDefinition {
        name: "schedule".to_string(),
        description: "Create, update, list, or run scheduled remote agents (triggers) that execute on a cron schedule.".to_string(),
        aliases: vec![],
        when_to_use: Some("When the user wants to schedule a recurring remote agent, set up automated tasks, create a cron job for Claude Code, or manage their scheduled agents/triggers.".to_string()),
        argument_hint: None,
        allowed_tools: vec![
            "remote_trigger".to_string(),
            "ask_user_question".to_string(),
        ],
        model: None,
        disable_model_invocation: false,
        user_invocable: true,
        is_enabled: None, // In TS: feature gate + policy check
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
    fn prompt_contains_workflow() {
        let blocks = get_prompt("");
        match &blocks[0] {
            ContentBlock::Text { text } => {
                assert!(text.contains("CREATE a new trigger"));
            }
            _ => panic!("expected text block"),
        }
    }

    #[test]
    fn args_become_user_request() {
        let blocks = get_prompt("check CI every morning");
        match &blocks[0] {
            ContentBlock::Text { text } => {
                assert!(text.contains("check CI every morning"));
            }
            _ => panic!("expected text block"),
        }
    }
}
