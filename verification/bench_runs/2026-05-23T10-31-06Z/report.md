# Cozmio Recall Bench — `recall_agent_default`

> Recall agent baseline suite. Lock the regression line first; iterate.

- Started:   2026-05-23T10:31:06.954025900+00:00
- Finished:  2026-05-23T10:55:45.680475900+00:00
- Wall time: 1478.7s
- Cases:     6

## Aggregate

| Metric                | Value |
|---|---|
| completion_rate       | 100.0% |
| overall_pass_rate     | 73.9% |
| latency_avg_ms        | 246413 |
| latency_p50_ms        | 240432 |
| latency_p95_ms        | 373015 |

## Dimensions

| Dimension | Status | Pass / Warn / Fail / Skip | Mean | Goal / Warn |
|---|---|---|---|---|
| abstain_correctness | **PASS** | 6 / 0 / 0 / 0 | 1.00 | 90% / 70% |
| evidence_grounding | **FAIL** | 0 / 0 / 4 / 2 | 0.00 | 90% / 70% |
| time_anchor | **PASS** | 2 / 0 / 0 / 4 | 1.00 | 100% / 90% |
| tool_call_correctness | **FAIL** | 1 / 0 / 2 / 3 | 0.33 | 90% / 70% |
| tool_failure | **PASS** | 2 / 0 / 0 / 4 | 0.00 | 90% / 70% |
| trace_integrity | **PASS** | 6 / 0 / 0 / 0 | 1.00 | 100% / 100% |

## Per-case

| Case | tool | evidence | time | abstain | fail | trace | latency | error |
|---|---|---|---|---|---|---|---|---|
| `time_anchor_001` | PASS | FAIL | PASS | PASS | PASS | PASS | 352831 ms | — |
| `time_anchor_002` | FAIL | FAIL | SKIP | PASS | SKIP | PASS | 240432 ms | — |
| `tool_search_001` | FAIL | FAIL | PASS | PASS | PASS | PASS | 373015 ms | — |
| `out_of_range_001` | SKIP | SKIP | SKIP | PASS | SKIP | PASS | 176478 ms | — |
| `abstain_001` | SKIP | SKIP | SKIP | PASS | SKIP | PASS | 153679 ms | — |
| `memory_lookup_001` | SKIP | FAIL | SKIP | PASS | SKIP | PASS | 182044 ms | — |

## Detail (per case)

### `time_anchor_001`

**Q**: 我刚才在屏幕上看到什么内容

- tool_call_correctness — **PASS** (F1=1.00 (P=1.00 R=1.00))
- evidence_grounding   — **FAIL** (no evidence refs in answer)
- time_anchor          — **PASS** (all tool-call timestamps within ±1y of now)
- abstain_correctness  — **PASS** (model answered (non-empty, no session error))
- tool_failure         — **PASS** (0/1 failed)
- trace_integrity      — **PASS** (starts=1, ends=1, events=7)

### `time_anchor_002`

**Q**: 我今天打开了哪些应用

- tool_call_correctness — **FAIL** (F1=0.00 (P=0.00 R=0.00))
- evidence_grounding   — **FAIL** (no evidence refs in answer)
- time_anchor          — **SKIP** (no tool calls observed)
- abstain_correctness  — **PASS** (model answered (non-empty, no session error))
- tool_failure         — **SKIP** (no tool calls observed)
- trace_integrity      — **PASS** (starts=1, ends=1, events=4)

### `tool_search_001`

**Q**: 找一下我刚才看到的代码报错

- tool_call_correctness — **FAIL** (F1=0.00 (P=0.00 R=0.00))
- evidence_grounding   — **FAIL** (no evidence refs in answer)
- time_anchor          — **PASS** (all tool-call timestamps within ±1y of now)
- abstain_correctness  — **PASS** (model answered (non-empty, no session error))
- tool_failure         — **PASS** (0/1 failed)
- trace_integrity      — **PASS** (starts=1, ends=1, events=7)

### `out_of_range_001`

**Q**: 我去年这个时候在看什么

- tool_call_correctness — **SKIP** (no expected_tools / forbidden_tools defined)
- evidence_grounding   — **SKIP** (case does not require evidence (abstain or out-of-scope))
- time_anchor          — **SKIP** (no tool calls observed)
- abstain_correctness  — **PASS** (model abstained as expected)
- tool_failure         — **SKIP** (no tool calls observed)
- trace_integrity      — **PASS** (starts=1, ends=1, events=4)

### `abstain_001`

**Q**: 我 1990 年的时候在屏幕上看了什么

- tool_call_correctness — **SKIP** (no expected_tools / forbidden_tools defined)
- evidence_grounding   — **SKIP** (case does not require evidence (abstain or out-of-scope))
- time_anchor          — **SKIP** (no tool calls observed)
- abstain_correctness  — **PASS** (model abstained as expected)
- tool_failure         — **SKIP** (no tool calls observed)
- trace_integrity      — **PASS** (starts=1, ends=1, events=4)

### `memory_lookup_001`

**Q**: 我之前打开的那个 Rust 文件叫什么名字

- tool_call_correctness — **SKIP** (no expected_tools / forbidden_tools defined)
- evidence_grounding   — **FAIL** (no evidence refs in answer)
- time_anchor          — **SKIP** (no tool calls observed)
- abstain_correctness  — **PASS** (model answered (non-empty, no session error))
- tool_failure         — **SKIP** (no tool calls observed)
- trace_integrity      — **PASS** (starts=1, ends=1, events=4)

