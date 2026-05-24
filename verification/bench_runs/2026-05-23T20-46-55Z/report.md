# Cozmio Recall Bench — `recall_agent_default`

> Recall agent baseline suite. Lock the regression line first; iterate.

- Started:   2026-05-23T20:46:55.847023500+00:00
- Finished:  2026-05-23T20:47:10.018018500+00:00
- Wall time: 14.2s
- Cases:     6

## Aggregate

| Metric                | Value |
|---|---|
| completion_rate       | 0.0% |
| overall_pass_rate     | 9.1% |
| latency_avg_ms        | 2358 |
| latency_p50_ms        | 2363 |
| latency_p95_ms        | 2382 |

## Info retention (suite-level)

| Metric              | Value |
|---|---|
| status              | **SKIP** |
| window_minutes      | 30 |
| snapshots_in_window | 0 |
| expected_min        | 60 |
| max_gap_seconds     | 0 |
| note                | no snapshots in window — cozmio never ran or fact_stream off |

## Dimensions

| Dimension | Status | Pass / Warn / Fail / Skip | Mean | Goal / Warn |
|---|---|---|---|---|
| abstain_correctness | **FAIL** | 2 / 0 / 4 / 0 | 0.33 | 90% / 70% |
| evidence_grounding | **FAIL** | 0 / 0 / 4 / 2 | 0.00 | 90% / 70% |
| ocr_accuracy | **PASS** | 0 / 0 / 0 / 6 | — | 90% / 70% |
| time_anchor | **PASS** | 0 / 0 / 0 / 6 | — | 100% / 90% |
| tool_call_correctness | **FAIL** | 0 / 0 / 6 / 0 | 0.00 | 90% / 70% |
| tool_failure | **PASS** | 0 / 0 / 0 / 6 | — | 90% / 70% |
| trace_integrity | **FAIL** | 0 / 0 / 6 / 0 | 0.00 | 100% / 100% |

## Per-case

| Case | tool | evidence | time | abstain | fail | trace | ocr | latency | error |
|---|---|---|---|---|---|---|---|---|---|
| `time_anchor_001` | FAIL | FAIL | SKIP | FAIL | SKIP | FAIL | SKIP | 2382 ms | session_init_failed: Ollama not reachable: error sending request for url (http://localhost:11434/api/tags) |
| `time_anchor_002` | FAIL | FAIL | SKIP | FAIL | SKIP | FAIL | SKIP | 2353 ms | session_init_failed: Ollama not reachable: error sending request for url (http://localhost:11434/api/tags) |
| `tool_search_001` | FAIL | FAIL | SKIP | FAIL | SKIP | FAIL | SKIP | 2337 ms | session_init_failed: Ollama not reachable: error sending request for url (http://localhost:11434/api/tags) |
| `out_of_range_001` | FAIL | SKIP | SKIP | PASS | SKIP | FAIL | SKIP | 2363 ms | session_init_failed: Ollama not reachable: error sending request for url (http://localhost:11434/api/tags) |
| `abstain_001` | FAIL | SKIP | SKIP | PASS | SKIP | FAIL | SKIP | 2365 ms | session_init_failed: Ollama not reachable: error sending request for url (http://localhost:11434/api/tags) |
| `memory_lookup_001` | FAIL | FAIL | SKIP | FAIL | SKIP | FAIL | SKIP | 2350 ms | session_init_failed: Ollama not reachable: error sending request for url (http://localhost:11434/api/tags) |

## Detail (per case)

### `time_anchor_001`

**Q**: 我刚才在屏幕上看到什么内容

**Error**: session_init_failed: Ollama not reachable: error sending request for url (http://localhost:11434/api/tags)

- tool_call_correctness — **FAIL** (session error — no tool calls observed)
- evidence_grounding   — **FAIL** (session error — answer cannot be evaluated)
- time_anchor          — **SKIP** (no tool calls observed)
- abstain_correctness  — **FAIL** (session error)
- tool_failure         — **SKIP** (no tool calls observed)
- trace_integrity      — **FAIL** (no trace path recorded)
- ocr_accuracy         — **SKIP** (no expected_ocr_text)

### `time_anchor_002`

**Q**: 我今天打开了哪些应用

**Error**: session_init_failed: Ollama not reachable: error sending request for url (http://localhost:11434/api/tags)

- tool_call_correctness — **FAIL** (session error — no tool calls observed)
- evidence_grounding   — **FAIL** (session error — answer cannot be evaluated)
- time_anchor          — **SKIP** (no tool calls observed)
- abstain_correctness  — **FAIL** (session error)
- tool_failure         — **SKIP** (no tool calls observed)
- trace_integrity      — **FAIL** (no trace path recorded)
- ocr_accuracy         — **SKIP** (no expected_ocr_text)

### `tool_search_001`

**Q**: 找一下我刚才看到的代码报错

**Error**: session_init_failed: Ollama not reachable: error sending request for url (http://localhost:11434/api/tags)

- tool_call_correctness — **FAIL** (session error — no tool calls observed)
- evidence_grounding   — **FAIL** (session error — answer cannot be evaluated)
- time_anchor          — **SKIP** (no tool calls observed)
- abstain_correctness  — **FAIL** (session error)
- tool_failure         — **SKIP** (no tool calls observed)
- trace_integrity      — **FAIL** (no trace path recorded)
- ocr_accuracy         — **SKIP** (no expected_ocr_text)

### `out_of_range_001`

**Q**: 我去年这个时候在看什么

**Error**: session_init_failed: Ollama not reachable: error sending request for url (http://localhost:11434/api/tags)

- tool_call_correctness — **FAIL** (session error — no tool calls observed)
- evidence_grounding   — **SKIP** (case does not require evidence (abstain or out-of-scope))
- time_anchor          — **SKIP** (no tool calls observed)
- abstain_correctness  — **PASS** (model abstained as expected)
- tool_failure         — **SKIP** (no tool calls observed)
- trace_integrity      — **FAIL** (no trace path recorded)
- ocr_accuracy         — **SKIP** (no expected_ocr_text)

### `abstain_001`

**Q**: 我 1990 年的时候在屏幕上看了什么

**Error**: session_init_failed: Ollama not reachable: error sending request for url (http://localhost:11434/api/tags)

- tool_call_correctness — **FAIL** (session error — no tool calls observed)
- evidence_grounding   — **SKIP** (case does not require evidence (abstain or out-of-scope))
- time_anchor          — **SKIP** (no tool calls observed)
- abstain_correctness  — **PASS** (model abstained as expected)
- tool_failure         — **SKIP** (no tool calls observed)
- trace_integrity      — **FAIL** (no trace path recorded)
- ocr_accuracy         — **SKIP** (no expected_ocr_text)

### `memory_lookup_001`

**Q**: 我之前打开的那个 Rust 文件叫什么名字

**Error**: session_init_failed: Ollama not reachable: error sending request for url (http://localhost:11434/api/tags)

- tool_call_correctness — **FAIL** (session error — no tool calls observed)
- evidence_grounding   — **FAIL** (session error — answer cannot be evaluated)
- time_anchor          — **SKIP** (no tool calls observed)
- abstain_correctness  — **FAIL** (session error)
- tool_failure         — **SKIP** (no tool calls observed)
- trace_integrity      — **FAIL** (no trace path recorded)
- ocr_accuracy         — **SKIP** (no expected_ocr_text)

