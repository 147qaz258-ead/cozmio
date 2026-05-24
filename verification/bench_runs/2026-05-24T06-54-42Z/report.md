# Cozmio Recall Bench — `recall_agent_default`

> Recall agent baseline suite. Lock the regression line first; iterate.

- Started:   2026-05-24T06:54:42.013140800+00:00
- Finished:  2026-05-24T07:23:14.548658800+00:00
- Wall time: 1712.5s
- Cases:     6

## Aggregate

| Metric                | Value |
|---|---|
| completion_rate       | 100.0% |
| overall_pass_rate     | 64.0% |
| latency_avg_ms        | 285405 |
| latency_p50_ms        | 240480 |
| latency_p95_ms        | 480898 |

## Info retention (suite-level)

| Metric              | Value |
|---|---|
| status              | **FAIL** |
| window_minutes      | 30 |
| snapshots_in_window | 0 |
| expected_min        | 0 |
| max_gap_seconds     | 0 |
| note                | timeline probe failed: error sending request for url (http://127.0.0.1:9877/timeline?from=1779605594&to=1779607394&limit=2000) |

## Dimensions

| Dimension | Status | Pass / Warn / Fail / Skip | Mean | Goal / Warn |
|---|---|---|---|---|
| abstain_correctness | **PASS** | 6 / 0 / 0 / 0 | 1.00 | 90% / 70% |
| evidence_grounding | **FAIL** | 0 / 0 / 4 / 2 | 0.00 | 90% / 70% |
| ocr_accuracy | **PASS** | 0 / 0 / 0 / 6 | — | 90% / 70% |
| time_anchor | **PASS** | 3 / 0 / 0 / 3 | 1.00 | 100% / 90% |
| tool_call_correctness | **FAIL** | 1 / 0 / 2 / 3 | 0.33 | 90% / 70% |
| tool_failure | **FAIL** | 0 / 0 / 3 / 3 | 1.00 | 90% / 70% |
| trace_integrity | **PASS** | 6 / 0 / 0 / 0 | 1.00 | 100% / 100% |

## Per-case

| Case | tool | evidence | time | abstain | fail | trace | ocr | latency | error |
|---|---|---|---|---|---|---|---|---|---|
| `time_anchor_001` | PASS | FAIL | PASS | PASS | FAIL | PASS | SKIP | 231497 ms | — |
| `time_anchor_002` | FAIL | FAIL | SKIP | PASS | SKIP | PASS | SKIP | 240480 ms | — |
| `tool_search_001` | FAIL | FAIL | PASS | PASS | FAIL | PASS | SKIP | 352069 ms | — |
| `out_of_range_001` | SKIP | SKIP | SKIP | PASS | SKIP | PASS | SKIP | 167099 ms | — |
| `abstain_001` | SKIP | SKIP | SKIP | PASS | SKIP | PASS | SKIP | 240387 ms | — |
| `memory_lookup_001` | SKIP | FAIL | PASS | PASS | FAIL | PASS | SKIP | 480898 ms | — |

## Detail (per case)

### `time_anchor_001`

**Q**: 我刚才在屏幕上看到什么内容

- tool_call_correctness — **PASS** (F1=1.00 (P=1.00 R=1.00))
- evidence_grounding   — **FAIL** (no evidence refs in answer)
- time_anchor          — **PASS** (all tool-call timestamps within ±1y of now)
- abstain_correctness  — **PASS** (model answered (non-empty, no session error))
- tool_failure         — **FAIL** (1/1 (100%) failed: other=1)
- trace_integrity      — **PASS** (starts=1, ends=1, events=8)
- ocr_accuracy         — **SKIP** (no expected_ocr_text)

### `time_anchor_002`

**Q**: 我今天打开了哪些应用

- tool_call_correctness — **FAIL** (F1=0.00 (P=0.00 R=0.00))
- evidence_grounding   — **FAIL** (no evidence refs in answer)
- time_anchor          — **SKIP** (no tool calls observed)
- abstain_correctness  — **PASS** (model answered (non-empty, no session error))
- tool_failure         — **SKIP** (no tool calls observed)
- trace_integrity      — **PASS** (starts=1, ends=1, events=4)
- ocr_accuracy         — **SKIP** (no expected_ocr_text)

### `tool_search_001`

**Q**: 找一下我刚才看到的代码报错

- tool_call_correctness — **FAIL** (F1=0.00 (P=0.00 R=0.00))
- evidence_grounding   — **FAIL** (no evidence refs in answer)
- time_anchor          — **PASS** (all tool-call timestamps within ±1y of now)
- abstain_correctness  — **PASS** (model answered (non-empty, no session error))
- tool_failure         — **FAIL** (1/1 (100%) failed: other=1)
- trace_integrity      — **PASS** (starts=1, ends=1, events=7)
- ocr_accuracy         — **SKIP** (no expected_ocr_text)

### `out_of_range_001`

**Q**: 我去年这个时候在看什么

- tool_call_correctness — **SKIP** (no expected_tools / forbidden_tools defined)
- evidence_grounding   — **SKIP** (case does not require evidence (abstain or out-of-scope))
- time_anchor          — **SKIP** (no tool calls observed)
- abstain_correctness  — **PASS** (model abstained as expected)
- tool_failure         — **SKIP** (no tool calls observed)
- trace_integrity      — **PASS** (starts=1, ends=1, events=4)
- ocr_accuracy         — **SKIP** (no expected_ocr_text)

### `abstain_001`

**Q**: 我 1990 年的时候在屏幕上看了什么

- tool_call_correctness — **SKIP** (no expected_tools / forbidden_tools defined)
- evidence_grounding   — **SKIP** (case does not require evidence (abstain or out-of-scope))
- time_anchor          — **SKIP** (no tool calls observed)
- abstain_correctness  — **PASS** (model abstained as expected)
- tool_failure         — **SKIP** (no tool calls observed)
- trace_integrity      — **PASS** (starts=1, ends=1, events=4)
- ocr_accuracy         — **SKIP** (no expected_ocr_text)

### `memory_lookup_001`

**Q**: 我之前打开的那个 Rust 文件叫什么名字

- tool_call_correctness — **SKIP** (no expected_tools / forbidden_tools defined)
- evidence_grounding   — **FAIL** (no evidence refs in answer)
- time_anchor          — **PASS** (all tool-call timestamps within ±1y of now)
- abstain_correctness  — **PASS** (model answered (non-empty, no session error))
- tool_failure         — **FAIL** (2/2 (100%) failed: other=2)
- trace_integrity      — **PASS** (starts=1, ends=1, events=10)
- ocr_accuracy         — **SKIP** (no expected_ocr_text)

