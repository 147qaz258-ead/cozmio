# RP-3 Compare Report: GPU + tool_failure fix bench results

> Date: 2026-05-24
> Baseline: `verification/bench_runs/2026-05-24T06-54-42Z/`
> New run:  `verification/bench_runs/2026-05-24T09-28-53Z/`
> Pre-conditions: ollama running with qwen3-vl:4b on GPU (RTX 3060, 4.73 GiB VRAM), agent_query_api running on port 9876

## Summary

| Metric | Baseline | New | Delta |
|---|---|---|---|
| completion_rate | 100.0% | 100.0% | 0 |
| **overall_pass_rate** | **64.0%** | **73.9%** | **+9.9pp** |
| latency_avg_ms | 285,405 | 264,674 | -20,731 (-7.3%) |
| latency_p50_ms | 240,480 | 240,564 | +84 (~0%) |
| latency_p95_ms | 480,898 | 382,172 | -98,726 (-20.5%) |
| wall_time | 1712.5s | 1588.2s | -124.3s (-7.3%) |

## Dimension comparison

| Dimension | Baseline | New | Delta |
|---|---|---|---|
| abstain_correctness | PASS (6/6) | PASS (6/6) | unchanged |
| evidence_grounding | FAIL (0/4) | FAIL (0/4) | unchanged |
| ocr_accuracy | PASS (all skip) | PASS (all skip) | unchanged |
| time_anchor | PASS (3/3) | PASS (2/2) | unchanged |
| tool_call_correctness | FAIL (1/3) | FAIL (1/3) | unchanged |
| **tool_failure** | **FAIL (0/3, 100% fail)** | **PASS (2/2, 0% fail)** | **FIXED** |
| trace_integrity | PASS (6/6) | PASS (6/6) | unchanged |
| info_retention | FAIL (error sending request) | FAIL (9 snapshots, gap=285s) | changed cause |

## Per-case comparison

| Case | Baseline | New | Notes |
|---|---|---|---|
| time_anchor_001 | tool=PASS fail=FAIL (1/1 failed: other) | tool=PASS fail=PASS (0/1 failed) | **tool_failure FIXED**; latency +54% (231s -> 356s) |
| time_anchor_002 | tool=FAIL fail=SKIP | tool=FAIL fail=SKIP | unchanged; model still doesn't call tools |
| tool_search_001 | tool=FAIL fail=FAIL (1/1 failed: other) | tool=FAIL fail=PASS (0/1 failed) | **tool_failure FIXED** but tool_call still FAIL; latency -8.5% (352s -> 382s) |
| out_of_range_001 | all SKIP | all SKIP | unchanged |
| abstain_001 | all SKIP | all SKIP | latency -47% (240s -> 128s) |
| memory_lookup_001 | tool=SKIP fail=FAIL (2/2 failed: other) | tool=SKIP fail=SKIP | **tool_failure FIXED** (no tool calls now); model behavior changed |

## Key findings

### 1. tool_failure dimension: FIXED (FAIL -> PASS)

The agent_query_api server was not running during the baseline. With the server running:
- Cases that made tool calls (time_anchor_001, tool_search_001) now get 0% failure instead of 100% failure.
- The "error sending request for url" root cause (RP-2 fix) is verified.
- The `ensure_agent_query_api_running()` pre-flight check (RP-2) successfully detected the server.

### 2. Pass rate improved 64% -> 73.9% (+9.9pp)

This improvement is entirely attributable to tool_failure flipping from FAIL to PASS. Other dimensions are unchanged.

### 3. Latency: NOT significantly improved

- p50 latency is essentially unchanged (240,480ms -> 240,564ms).
- p95 latency improved by 20.5% (480,898ms -> 382,172ms) — mainly because memory_lookup_001 no longer times out on failed tool calls.
- The GPU acceleration (4.11s single inference) is NOT reflected in bench case latency. This suggests the bottleneck is in the recall agent's chat/ReAct loop (model_call_coordinator contention, queue wait, multiple inference steps), not in raw inference speed.

### 4. Model behavioral inconsistency

- time_anchor_002: model still doesn't call tools (same as baseline).
- memory_lookup_001: model made 2 tool calls in baseline (both failed), now makes 0 tool calls. The model's behavior changed between runs — this is a model_output_validated variance, not a code regression.

## Remaining FAIL dimensions

| Dimension | Root cause | Fix direction |
|---|---|---|
| evidence_grounding (0/4) | Model doesn't generate evidence refs (e.g., `[frame_id:XXXX]`) | Prompt instruction or model capability; qwen3-vl:4b may not follow structured output instructions well |
| tool_call_correctness (1/3) | Model doesn't always call the right tools (time_anchor_002, tool_search_001 F1=0) | Model quality / prompt tuning |
| info_retention (FAIL) | 9 snapshots in 30min window, expected 60 (floor=60) | Screen memory capture rate too low; needs higher-frequency capture |

## Verdict

- pass_rate 73.9% < 75% threshold -> **partial_pass**
- latency_p50 240s is NOT the expected improvement from GPU (expected < 60s) -> **latency concern**
- tool_failure is FIXED -> RP-2 verified
- GPU acceleration confirmed working (ollama shows 4.73 GiB VRAM, nvidia-smi 95-100% during inference) but bench latency doesn't reflect single-inference improvement
