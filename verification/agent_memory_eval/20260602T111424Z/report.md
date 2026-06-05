# Agent-Memory Eval Report

- **Run ID**: `20260602T111424Z`
- **Generated**: 2026-06-02T11:14:24.2145059Z
- **Overall Status**: **FAIL**

## Dimensions

| Dimension | Status | Detail |
|---|---|---|
| abstain_correctness | SKIP_WITH_REASON | bench skipped by -SkipBench flag |
| evidence_grounding | SKIP_WITH_REASON | bench skipped by -SkipBench flag |
| gold_consumption | FAIL | recall_gold_memory_entrance failed (exit 1) |
| memory_retention | SKIP_WITH_REASON | memory suite skipped by -SkipBench flag |
| ocr_information_retention | PASS | loss_rate <= 0.10 |
| regression_delta | SKIP_WITH_REASON | No baseline specified |
| static_guard | PASS | All static guards passed |
| time_anchor | SKIP_WITH_REASON | bench skipped by -SkipBench flag |
| tool_call_correctness | SKIP_WITH_REASON | bench skipped by -SkipBench flag |

## Failures

- [gold_consumption] recall_gold_memory_entrance failed (exit 1)

## Skips

- [verify_context_spine] skipped in fast mode
- [inhabited_context] skipped in fast mode
- [memory_runtime_freshness] skipped in fast mode
- [model_run_trace] skipped in fast mode
- [runtime_data_contract] skipped in fast mode
- [world_freshness_report] skipped in fast mode
- [world_liveness] skipped in fast mode
- [runtime_context_compressor] skipped in fast mode
- [compression_backlog_health] skipped in fast mode
- [tool_call_correctness] bench skipped by -SkipBench flag
- [bounded_world_compression_loop] skipped in fast mode
- [branch_rewrite_chain] skipped in fast mode
- [memory_flywheel] skipped in fast mode
- [memory_flywheel_trigger_integration] skipped in fast mode
- [memory_tree_roundtrip] skipped in fast mode
- [memory_vector_runtime] skipped in fast mode
- [spine_refresh_from_branches] skipped in fast mode
- [time_segmented_compression_backlog] skipped in fast mode

## Commands

| Command | Exit | Detail |
|---|---|---|
| cargo_check_lib | 0 | exit=0 |
| cargo_check_bin | 0 | exit=0 |
| gate0_scan | 0 | exit=0 |
| ocr_retention_eval | 0 | exit=0 |
| recall_gold_memory_entrance | 1 | exit=1 |
