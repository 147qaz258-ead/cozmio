# Verification

This directory contains verification evidence for Cozmio.

## Active Verification Surface

There are **five** active verification directories:

| Directory | Purpose |
|---|---|
| `recall_bench/` | Recall agent behavior-eval cases (`suite.default.json`, `suite.memory.json`) |
| `bench_runs/` | Historical bench run output (never delete) |
| `stage1/` | Stage 1 verification scripts + eval manifest + unified runner |
| `agent_memory_eval/` | Unified agent-memory eval run output (never delete) |
| `ocr_runtime/` | OCR runtime information retention eval output |

## Unified Agent-Memory Eval

The single entry point for Stage 1 memory/agent verification:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/run_unified_agent_memory_eval.ps1
```

This runs:
1. Static guards (cargo check, Gate-0, forbidden protocols)
2. Active Stage 1 evidence scripts (from `stage1/eval_manifest.json`)
3. Recall bench (`cozmio-eval bench`)
4. Memory suite (when runtime Gold memory exists)
5. Produces `verification/agent_memory_eval/<run-id>/report.json`

Exit codes:
- `0` = all active hard dimensions PASS
- `1` = at least one hard dimension FAIL
- `2` = no hard FAIL, at least one WARN or SKIP_WITH_REASON

## Completion Standard

For Stage 1 memory/agent work, completion requires:
1. Relevant unit/static checks pass
2. Unified agent-memory eval run completes
3. `report.json` stored under `verification/agent_memory_eval/`
4. Current run compared against baseline when baseline exists

## Archived Evidence

Historical verification directories are preserved under `verification/` for reference.
They are classified in `eval_cleanup_manifest.json`.
They do not affect Stage 1 status unless explicitly requested.

## Scan Scripts

Static scan scripts (`scan_*.ps1`) in the root `verification/` directory are Gate-0 checks.
They verify code structure, forbidden fields, and architectural constraints.
The unified runner invokes `scan_stage1_no_field_protocols.ps1` as part of static guards.
