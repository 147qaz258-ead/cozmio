//! Bundled skill: loop — schedule a recurring prompt.
//!
//! Run a prompt or slash command on a recurring interval.

use std::collections::HashMap;

use super::super::bundled_skills::{BundledSkillDefinition, ContentBlock};

const DEFAULT_INTERVAL: &str = "10m";
const DEFAULT_MAX_AGE_DAYS: u32 = 30;

const USAGE_MESSAGE: &str = r#"Usage: /loop [interval] <prompt>

Run a prompt or slash command on a recurring interval.

Intervals: Ns, Nm, Nh, Nd (e.g. 5m, 30m, 2h, 1d). Minimum granularity is 1 minute.
If no interval is specified, defaults to 10m.

Examples:
  /loop 5m /babysit-prs
  /loop 30m check the deploy
  /loop 1h /standup 1
  /loop check the deploy          (defaults to 10m)
  /loop check the deploy every 20m"#;

fn build_prompt(args: &str) -> String {
    format!(
        r#"# /loop — schedule a recurring prompt

Parse the input below into `[interval] <prompt…>` and schedule it with cron_create.

## Parsing (in priority order)

1. **Leading token**: if the first whitespace-delimited token matches `^\d+[smhd]$` (e.g. `5m`, `2h`), that's the interval; the rest is the prompt.
2. **Trailing "every" clause**: otherwise, if the input ends with `every <N><unit>` or `every <N> <unit-word>` (e.g. `every 20m`, `every 5 minutes`, `every 2 hours`), extract that as the interval and strip it from the prompt. Only match when what follows "every" is a time expression — `check every PR` has no interval.
3. **Default**: otherwise, interval is `{DEFAULT_INTERVAL}` and the entire input is the prompt.

If the resulting prompt is empty, show usage `/loop [interval] <prompt>` and stop — do not call cron_create.

Examples:
- `5m /babysit-prs` → interval `5m`, prompt `/babysit-prs` (rule 1)
- `check the deploy every 20m` → interval `20m`, prompt `check the deploy` (rule 2)
- `run tests every 5 minutes` → interval `5m`, prompt `run tests` (rule 2)
- `check the deploy` → interval `{DEFAULT_INTERVAL}`, prompt `check the deploy` (rule 3)
- `check every PR` → interval `{DEFAULT_INTERVAL}`, prompt `check every PR` (rule 3 — "every" not followed by time)
- `5m` → empty prompt → show usage

## Interval → cron

Supported suffixes: `s` (seconds, rounded up to nearest minute, min 1), `m` (minutes), `h` (hours), `d` (days). Convert:

| Interval pattern      | Cron expression     | Notes                                    |
|-----------------------|---------------------|------------------------------------------|
| `Nm` where N ≤ 59    | `*/N * * * *`      | every N minutes                          |
| `Nm` where N ≥ 60    | `0 */H * * *`      | round to hours (H = N/60, must divide 24)|
| `Nh` where N ≤ 23    | `0 */N * * *`      | every N hours                            |
| `Nd`                 | `0 0 */N * *`      | every N days at midnight local           |
| `Ns`                 | treat as `ceil(N/60)m` | cron minimum granularity is 1 minute  |

**If the interval doesn't cleanly divide its unit** (e.g. `7m` → `*/7 * * * *` gives uneven gaps at :56→:00; `90m` → 1.5h which cron can't express), pick the nearest clean interval and tell the user what you rounded to before scheduling.

## Action

1. Call cron_create with:
   - `cron`: the expression from the table above
   - `prompt`: the parsed prompt from above, verbatim (slash commands are passed through unchanged)
   - `recurring`: `true`
2. Briefly confirm: what's scheduled, the cron expression, the human-readable cadence, that recurring tasks auto-expire after {DEFAULT_MAX_AGE_DAYS} days, and that they can cancel sooner with cron_delete (include the job ID).
3. **Then immediately execute the parsed prompt now** — don't wait for the first cron fire. If it's a slash command, invoke it via the Skill tool; otherwise act on it directly.

## Input

{args}"#,
        DEFAULT_INTERVAL = DEFAULT_INTERVAL,
        DEFAULT_MAX_AGE_DAYS = DEFAULT_MAX_AGE_DAYS,
        args = args,
    )
}

fn get_prompt(args: &str) -> Vec<ContentBlock> {
    let trimmed = args.trim();
    if trimmed.is_empty() {
        return vec![ContentBlock::Text {
            text: USAGE_MESSAGE.to_string(),
        }];
    }
    vec![ContentBlock::Text {
        text: build_prompt(trimmed),
    }]
}

/// Return the bundled skill definition for `/loop`.
pub fn loop_skill() -> BundledSkillDefinition {
    BundledSkillDefinition {
        name: "loop".to_string(),
        description: "Run a prompt or slash command on a recurring interval (e.g. /loop 5m /foo, defaults to 10m)".to_string(),
        aliases: vec![],
        when_to_use: Some("When the user wants to set up a recurring task, poll for status, or run something repeatedly on an interval (e.g. \"check the deploy every 5 minutes\", \"keep running /babysit-prs\"). Do NOT invoke for one-off tasks.".to_string()),
        argument_hint: Some("[interval] <prompt>".to_string()),
        allowed_tools: vec![],
        model: None,
        disable_model_invocation: false,
        user_invocable: true,
        is_enabled: None, // In TS: isKairosCronEnabled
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
    fn empty_args_returns_usage() {
        let blocks = get_prompt("");
        match &blocks[0] {
            ContentBlock::Text { text } => assert!(text.contains("Usage")),
            _ => panic!("expected text block"),
        }
    }

    #[test]
    fn non_empty_args_returns_prompt() {
        let blocks = get_prompt("5m /babysit-prs");
        match &blocks[0] {
            ContentBlock::Text { text } => assert!(text.contains("5m /babysit-prs")),
            _ => panic!("expected text block"),
        }
    }
}
