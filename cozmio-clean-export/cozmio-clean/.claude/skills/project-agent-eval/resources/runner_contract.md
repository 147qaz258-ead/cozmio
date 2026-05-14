# Runner Contract

## The Eval Runner's Responsibilities

### Step 1: Inspect Project Paths

Before any evaluation, inspect these paths in D:/C_Projects/Agent/cozmio/cozmio:

| Path | What to Find |
|------|-------------|
| agent_entrance | main.rs or lib.rs that starts the agent loop |
| screen_capture | Where screenshot or window info is captured |
| context_assembly | Where context is built (context_slices.rs, etc.) |
| memory_module | cozmio_memory crate, memory structures |
| model_client | model_client.rs, how model is called |
| tool_execution | executor.rs or similar, how actions are executed |
| suggestion_output | Where agent output is shown to user |
| logs_traces | Where action_log.jsonl or similar is written |
| existing_test_command | cargo test or any eval command |

### Step 2: Decide Run Type

Based on inspection, determine:

| Run Type | When |
|----------|------|
| real_run | All components present, can run agent end-to-end |
| dry_run | Components present but cannot run end-to-end (no display, no Ollama) |
| synthetic | Can test isolated components with synthetic data |
| missing_integration | Required component missing, cannot evaluate |

### Step 3: Define Baseline and Variant

- **Baseline**: Current behavior before the change
- **Variant**: Behavior with the change
- **Variable**: The specific thing being tested

Clear variable definition is required before proceeding.

### Step 4: Capture Trace Requirements

Trace must include:
- Timestamps for all operations
- Model inputs and outputs
- Tool calls and responses
- State changes
- Errors and fallbacks

Without trace, evaluation is incomplete.

### Step 5: Write Results

Write to two files:
1. `eval/agent/runs/eval_runs.jsonl` - Append new eval result as JSON line
2. `eval/agent/reports/latest.md` - Update with newest results

Format follows eval_result_template.json structure.

### Step 6: Never Fake Completion

- Do not claim improvement without baseline + variant + trace + score + decision
- Do not mark eval complete if missing_integration
- Do not skip trace capture
- If cannot complete, document missing_component and required_bridge

## Runner Contract Summary

```
inspect_paths -> decide_run_type -> define_baseline_variant ->
capture_trace -> score_and_decide -> write_results
```

If any step cannot be completed, document the failure and specify required_bridge.