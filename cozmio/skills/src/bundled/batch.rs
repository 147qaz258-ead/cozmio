//! Bundled skill: batch — parallel work orchestration.
//!
//! Research and plan a large-scale change, then execute it in parallel
//! across 5-30 isolated worktree agents that each open a PR.

use std::collections::HashMap;

use super::super::bundled_skills::{BundledSkillDefinition, ContentBlock};

const MIN_AGENTS: usize = 5;
const MAX_AGENTS: usize = 30;

const WORKER_INSTRUCTIONS: &str = r#"After you finish implementing the change:
1. **Simplify** — Invoke the `Skill` tool with `skill: "simplify"` to review and clean up your changes.
2. **Run unit tests** — Run the project's test suite (check for package.json scripts, Makefile targets, or common commands like `npm test`, `bun test`, `pytest`, `go test`). If tests fail, fix them.
3. **Test end-to-end** — Follow the e2e test recipe from the coordinator's prompt (below). If the recipe says to skip e2e for this unit, skip it.
4. **Commit and push** — Commit all changes with a clear message, push the branch, and create a PR with `gh pr create`. Use a descriptive title. If `gh` is not available or the push fails, note it in your final message.
5. **Report** — End with a single line: `PR: <url>` so the coordinator can track it. If no PR was created, end with `PR: none — <reason>`."#;

fn build_prompt(instruction: &str) -> String {
    format!(
        r#"# Batch: Parallel Work Orchestration

You are orchestrating a large, parallelizable change across this codebase.

## User Instruction

{instruction}

## Phase 1: Research and Plan (Plan Mode)

Call the `enter_plan_mode` tool now to enter plan mode, then:

1. **Understand the scope.** Launch one or more subagents (in the foreground — you need their results) to deeply research what this instruction touches. Find all the files, patterns, and call sites that need to change. Understand the existing conventions so the migration is consistent.

2. **Decompose into independent units.** Break the work into {MIN_AGENTS}–{MAX_AGENTS} self-contained units. Each unit must:
   - Be independently implementable in an isolated git worktree (no shared state with sibling units)
   - Be mergeable on its own without depending on another unit's PR landing first
   - Be roughly uniform in size (split large units, merge trivial ones)

   Scale the count to the actual work: few files → closer to {MIN_AGENTS}; hundreds of files → closer to {MAX_AGENTS}. Prefer per-directory or per-module slicing over arbitrary file lists.

3. **Determine the e2e test recipe.** Figure out how a worker can verify its change actually works end-to-end — not just that unit tests pass. Look for:
   - A `claude-in-chrome` skill or browser-automation tool (for UI changes: click through the affected flow, screenshot the result)
   - A `tmux` or CLI-verifier skill (for CLI changes: launch the app interactively, exercise the changed behavior)
   - A dev-server + curl pattern (for API changes: start the server, hit the affected endpoints)
   - An existing e2e/integration test suite the worker can run

   If you cannot find a concrete e2e path, use the `ask_user_question` tool to ask the user how to verify this change end-to-end. Offer 2–3 specific options based on what you found (e.g., "Screenshot via chrome extension", "Run `bun run dev` and curl the endpoint", "No e2e — unit tests are sufficient"). Do not skip this — the workers cannot ask the user themselves.

   Write the recipe as a short, concrete set of steps that a worker can execute autonomously. Include any setup (start a dev server, build first) and the exact command/interaction to verify.

4. **Write the plan.** In your plan file, include:
   - A summary of what you found during research
   - A numbered list of work units — for each: a short title, the list of files/directories it covers, and a one-line description of the change
   - The e2e test recipe (or "skip e2e because …" if the user chose that)
   - The exact worker instructions you will give each agent (the shared template)

5. Call `exit_plan_mode` to present the plan for approval.

## Phase 2: Spawn Workers (After Plan Approval)

Once the plan is approved, spawn one background agent per work unit using the `Agent` tool. **All agents must use `isolation: "worktree"` and `run_in_background: true`.** Launch them all in a single message block so they run in parallel.

For each agent, the prompt must be fully self-contained. Include:
- The overall goal (the user's instruction)
- This unit's specific task (title, file list, change description — copied verbatim from your plan)
- Any codebase conventions you discovered that the worker needs to follow
- The e2e test recipe from your plan (or "skip e2e because …")
- The worker instructions below, copied verbatim:

```
{WORKER_INSTRUCTIONS}
```

Use `subagent_type: "general-purpose"` unless a more specific agent type fits.

## Phase 3: Track Progress

After launching all workers, render an initial status table:

| # | Unit | Status | PR |
|---|------|--------|----|
| 1 | <title> | running | — |
| 2 | <title> | running | — |

As background-agent completion notifications arrive, parse the `PR: <url>` line from each agent's result and re-render the table with updated status (`done` / `failed`) and PR links. Keep a brief failure note for any agent that did not produce a PR.

When all agents have reported, render the final table and a one-line summary (e.g., "22/24 units landed as PRs")."#,
        instruction = instruction,
        MIN_AGENTS = MIN_AGENTS,
        MAX_AGENTS = MAX_AGENTS,
        WORKER_INSTRUCTIONS = WORKER_INSTRUCTIONS,
    )
}

const NOT_A_GIT_REPO_MESSAGE: &str = "This is not a git repository. The `/batch` command requires a git repo because it spawns agents in isolated git worktrees and creates PRs from each. Initialize a repo first, or run this from inside an existing one.";

const MISSING_INSTRUCTION_MESSAGE: &str = r#"Provide an instruction describing the batch change you want to make.

Examples:
  /batch migrate from react to vue
  /batch replace all uses of lodash with native equivalents
  /batch add type annotations to all untyped function parameters"#;

fn get_prompt(args: &str) -> Vec<ContentBlock> {
    let instruction = args.trim();
    if instruction.is_empty() {
        return vec![ContentBlock::Text {
            text: MISSING_INSTRUCTION_MESSAGE.to_string(),
        }];
    }

    // In the original TS this checks `getIsGit()`. In cozmio we skip that
    // runtime check and let the downstream agent fail naturally if no git
    // repo exists — the prompt text itself warns about the requirement.
    vec![ContentBlock::Text {
        text: build_prompt(instruction),
    }]
}

/// Return the bundled skill definition for `/batch`.
pub fn batch_skill() -> BundledSkillDefinition {
    BundledSkillDefinition {
        name: "batch".to_string(),
        description: "Research and plan a large-scale change, then execute it in parallel across 5–30 isolated worktree agents that each open a PR.".to_string(),
        aliases: vec![],
        when_to_use: Some("Use when the user wants to make a sweeping, mechanical change across many files (migrations, refactors, bulk renames) that can be decomposed into independent parallel units.".to_string()),
        argument_hint: Some("<instruction>".to_string()),
        allowed_tools: vec![],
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
    fn empty_args_returns_missing_instruction() {
        let blocks = get_prompt("");
        match &blocks[0] {
            ContentBlock::Text { text } => assert!(text.contains("Provide an instruction")),
            _ => panic!("expected text block"),
        }
    }

    #[test]
    fn non_empty_args_returns_prompt() {
        let blocks = get_prompt("migrate to vue");
        match &blocks[0] {
            ContentBlock::Text { text } => assert!(text.contains("migrate to vue")),
            _ => panic!("expected text block"),
        }
    }
}
