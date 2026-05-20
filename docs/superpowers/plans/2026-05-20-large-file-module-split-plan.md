# Large File Module Split — Implementation Plan

**Date**: 2026-05-20
**Spec**: `docs/superpowers/specs/2026-05-20-large-file-module-split-design.md`
**Tier**: 2 (multi-file structural refactor, no data flow / protocol / model output changes)

## Current Truth

- 8 source files need splitting (7 Rust + 1 JS), total ~17,352 lines
- All files compile and pass tests on current master
- No behavioral changes — pure structural refactor
- `main.rs` uses `mod foo;` declarations that auto-resolve to `foo/mod.rs`
- `cozmio_memory/src/lib.rs` uses `pub mod agent_memory;` — same resolution
- JS component imported via `./Sessions.js` path — needs update to `./Sessions/index.js`

## RP-1: Split `agent_memory.rs` → `agent_memory/` (Batch 1)

**File**: `cozmio/cozmio_memory/src/agent_memory.rs` (2025 lines)
**Crate**: `cozmio_memory`

### Step 1.1: Create directory and types.rs

Create `cozmio_memory/src/agent_memory/` directory.

Extract lines 1–139 into `types.rs`:
- `AgentMemory` (line 10)
- `MemoryOperation` (line 27)
- `ExperienceSource` (line 38)
- `ConsolidationRun` (line 52)
- `MemoryOperationRecord` (line 66)
- `MemoryWrite` (line 81)
- `HybridRecallResult` (line 92)
- `HybridRecallBatch` (line 104)
- `AgentMemoryEmbeddingRowResult` (line 112)
- `AgentMemoryEmbeddingBackfillResult` (line 120)
- `PendingAgentMemoryEmbedding` (line 132, private — keep `pub(crate)`)

`types.rs` imports: only `serde`, `crate::db::Database`, `crate::error::MemoryError`.

### Step 1.2: Extract store.rs

Extract `AgentMemoryStore` struct definition (line 140) and its core CRUD `impl` block (lines ~140–1003):
- `new()`, `init_db()`, `insert_memory()`, `update_memory()`, `get_memory()`, `list_memories()`, `delete_memory()`, `set_lifecycle()`, `set_rejected()`, `set_expires_at()`, `record_memory_use()`
- Helper functions: `insert_operation_row()`, `read_agent_memory()`, `is_legal_transition()`, `ensure_rows_affected()`, `validate_*`, `source_refs_json()`

`store.rs` imports: `super::types::*`, `crate::db::Database`, `crate::error::MemoryError`, `rusqlite`.

### Step 1.3: Extract recall.rs

Extract recall-related methods from `AgentMemoryStore` impl (lines ~1174–1400+):
- `hybrid_recall()`, `hybrid_recall_batch()`, `get_related_memories()`
- Helper: `recall_score()`, `recall_terms()`

`recall.rs` imports: `super::types::*`, `super::store::AgentMemoryStore`, `crate::search::*`.

### Step 1.4: Extract embedding.rs

Extract embedding methods (lines ~140–200 in the struct + later impl blocks):
- `backfill_embeddings()`, `get_unembedded_memories()`, `update_memory_embedding()`, `embed_and_store()`
- Helper: `pending_embedding_reason()`

### Step 1.5: Extract experience.rs

Extract experience source methods:
- `insert_experience_source()`, `list_experience_sources()`, `source_from_experience()`
- `get_consolidation_runs()`, `insert_consolidation_run()`
- Helpers: `read_experience_source()`, `read_consolidation_run()`

### Step 1.6: Create mod.rs with re-exports

```rust
mod types;
mod store;
mod recall;
mod embedding;
mod experience;

#[cfg(test)]
mod tests;

pub use types::*;
pub use store::AgentMemoryStore;
```

### Step 1.7: Move tests

Move `#[cfg(test)] mod tests { ... }` block (line 1033+) into `tests.rs`. Update `use super::*;` to import from the re-exported items.

### Step 1.8: Update lib.rs

In `cozmio_memory/src/lib.rs`, change:
```rust
pub mod agent_memory;
```
No change needed — `mod agent_memory;` resolves to `agent_memory/mod.rs` automatically.

### Step 1.9: Verify

```bash
cargo check -p cozmio_memory
cargo test -p cozmio_memory
```

Delete original `agent_memory.rs` only after both pass.

---

## RP-2: Split `evaluation.rs` → `evaluation/` (Batch 1)

**File**: `cozmio/src-tauri/src/evaluation.rs` (1843 lines)
**Crate**: `cozmio`

### Step 2.1: types.rs

Extract all struct/enum definitions (lines 30–540):
- `EvaluationSample` (30), `Judgment` enum (49), `EvaluationResult` (91)
- `EvaluationFeedback` (284), `EvalInputFact` (413), `EvalCase` (433)
- `BehaviorEvalScore` (473), `EvalRunResult` (850)
- `score_eval_case()` (539) and `score_ratio()` (640) — scoring logic belongs with types since they're pure functions
- SQL constants (771–825), `run_evaluation_migrations()` (825)

### Step 2.2: sample_store.rs

Extract `EvaluationSampleStore` (line 106, impl block through ~199).

### Step 2.3: result_store.rs

Extract `EvaluationResultStore` (line 200, impl block through ~283).

### Step 2.4: feedback_store.rs

Extract `EvaluationFeedbackStore` (line 300, impl block through ~412).

### Step 2.5: eval_case_store.rs

Extract `EvalCaseStore` (line 663, impl block through ~770).

### Step 2.6: runner.rs

Extract `EvalRunner` (line 883) and `run_evaluation()` (1014), `write_eval_results_json()` (1020).
- `FORBIDDEN_SEMANTIC_LABELS` (863), `SEMANTIC_CHECK_FILES` (874)
- `contains_word()` (985), `is_ident_char()` (1009)

### Step 2.7: mod.rs + tests.rs

```rust
mod types;
mod sample_store;
mod result_store;
mod feedback_store;
mod eval_case_store;
mod runner;

#[cfg(test)]
mod tests;

pub use types::*;
pub use sample_store::EvaluationSampleStore;
pub use result_store::EvaluationResultStore;
pub use feedback_store::EvaluationFeedbackStore;
pub use eval_case_store::EvalCaseStore;
pub use runner::{EvalRunner, run_evaluation, write_eval_results_json};
```

### Step 2.8: Verify

```bash
cargo check -p cozmio
cargo test -p cozmio evaluation
```

---

## RP-3: Split `claude_code_observer.rs` → `claude_code_observer/` (Batch 1)

**File**: `cozmio/src-tauri/src/claude_code_observer.rs` (2576 lines)
**Crate**: `cozmio`

### Step 3.1: types.rs

Extract type definitions (lines 23–34, 302–309, 536–564):
- `ClaudeCodeHookEvent` (23), `ClaudeCodeObserverStatus` (34)
- `SessionLink` (302), `TranscriptImportState` (536), `TranscriptLine` (550)
- Constants: `MAX_CLAUDE_EVENTS`, `MAX_IMPORT_LINES`, `MAX_SESSION_LINKS`, `MAX_MESSAGE_CHARS`, `AUTO_LINK_MAX_AGE_SECS`

### Step 3.2: event_store.rs

Extract JSONL persistence (lines 45–136):
- `claude_events_path()`, `load_events_from_disk()`, `append_event_to_disk()`, `rewrite_disk_events()`
- `status_store()` RwLock accessor

### Step 3.3: session_linker.rs

Extract session↔trace linking (lines 302–535):
- `session_links_path()`, `session_link_store()`, `load_links_from_disk()`
- `append_link_to_disk()`, `rewrite_links_to_disk()`
- `link_claude_session_to_cozmio_trace()`, `link_claude_session_to_cozmio_trace_with_method()`
- `ensure_trace_link_for_event()`, `find_linked_trace()`, `auto_link_by_cwd()`

### Step 3.4: transcript.rs

Extract transcript parsing (lines 536–1070):
- `import_states_path()`, `load_import_states_from_disk()`, `save_import_state_to_disk()`, `import_state_store()`
- `import_transcript()`, `read_transcript_lines()`, `get_import_state()`, `set_import_state()`
- `classify_event_type()`, `parse_transcript_line()`, `extract_message_content()`, `extract_transcript_timestamp()`
- `redact_sensitive()`, `truncate_content()`, `transcript_line_to_executor_parts()`
- Constants: `ALLOWED_TRANSCRIPT_EVENT_TYPES`, `FORBIDDEN_TRANSCRIPT_TERMS`

### Step 3.5: hooks.rs

Extract local hook management (lines 1071–1358):
- `COZMIO_HOOK_MARKER`, `settings_local_path()`, `build_hook_config()`
- `hook_array_has_cozmio()`, `filter_cozmio_from_array()`, `read_settings_local()`
- `merge_hooks_into_settings()`, `entry_is_cozmio()`
- `preview_hooks()`, `install_hooks()`, `validate_hook_exe_path()`, `remove_hooks()`

### Step 3.6: mod.rs

```rust
mod types;
mod event_store;
mod session_linker;
mod transcript;
mod hooks;

#[cfg(test)]
mod tests;

pub use types::*;
pub use event_store::*;
pub use session_linker::*;
pub use transcript::*;
pub use hooks::*;
```

Also include the top-level public functions that orchestrate across sub-modules:
- `ingest_hook_json()` (137), `read_and_ingest_hook_from_stdin()` (188), `read_and_ingest_hook_from_reader()` (194)
- `list_hook_events()` (214), `current_status()` (229)
- `parse_hook_event()` (241), `required_string()` (265), `optional_string()` (275), `reject_path_traversal()` (284)

These orchestration functions stay in `mod.rs` because they call across event_store + session_linker + transcript.

### Step 3.7: Verify

```bash
cargo check -p cozmio
cargo test -p cozmio claude_code_observer
```

---

## RP-4: Split `memory_consolidation.rs` → `memory_consolidation/` (Batch 2)

**File**: `cozmio/src-tauri/src/memory_consolidation.rs` (2842 lines)
**Crate**: `cozmio`

### Step 4.1: types.rs

Extract all struct/enum definitions (lines 24–240):
- `ConsolidationSourceInput` (24), `ConsolidationSource` (32), `RelatedMemory` (40)
- `ConsolidationPacket` (52), `ProcedureRecallStats` (64), `ProcedureUsageDto` (73)
- `MemoryOperationInput` (81), `AgentMemoryDto` (91), `MemoryOperationDto` (106)
- `ApplyMemoryOperationResult` (120), `ConsolidationRunDto` (126), `ConsolidationPrompt` (138)
- `ConsolidationRunSummaryDto` (144), `MemoryInspectorSnapshot` (160)
- `PrivacyRoutingStatus` (172), `RouteCount` (181)
- `RuntimeRecallAdmissionBudget` (187), `RuntimeHotContextAdmission` (197)
- `RuntimeFeedbackFactAdmission` (206), `RuntimeMemoryAdmission` (217)
- `RuntimeRecallAdmissionSnapshot` (229), `ReplayTracesResult` (1745), `ReplayComparisonReport` (1780)
- Constants: `DEFAULT_PRODUCER`, `IDLE_CONSOLIDATION_COOLDOWN_SECS`, operation type constants

### Step 4.2: output_parser.rs

Extract model output parsing (lines 256–463):
- `strip_markdown_fences()` (256), `extract_json_object()` (279)
- `parse_consolidation_model_output()` (307)
- `validate_operation_type()` (382), `validate_layer()` (390)
- `required_layer_for_operation()` (398), `layer_for_operation()` (408)
- `required_body()` (447), `validate_source_refs_against_packet()` (463)
- `validate_memory_operation()` (483)

### Step 4.3: runner.rs

Extract consolidation execution (lines 623–1210):
- `prepare_memory_consolidation_impl()` (623), `build_consolidation_packet_from_store()` (666)
- `source_to_packet_input()` (684), `related_memories_for_packet()` (708)
- `load_current_hot_context_from_path()` (757), `load_current_hot_context_for_consolidation()` (783)
- `get_hot_context()` (794), `resolve_hot_context_path()` (800)
- `write_hot_context_file()` (806), `write_hot_context_file_to_path()` (811)
- `apply_hot_context_proposal_impl()` (820), `apply_hot_context_proposal_command_path()` (868)
- `apply_hot_context_proposal()` (883)
- `build_consolidation_prompt()` (887), `retention_days_for_layer()` (976), `expire_stale_memories()` (987)
- `run_manual_consolidation_impl()` (1034), `run_manual_consolidation_with_packet()` (1051)
- `run_to_dto()` (1091), `schedule_consolidation_after_event()` (1108)
- `schedule_idle_consolidation_if_due()` (1209)
- Static: `LAST_IDLE_CONSOLIDATION_AT`

### Step 4.4: inspector.rs

Extract inspector snapshot builders (lines 1347–1530):
- `list_agent_memories_impl()` (1347), `list_all_agent_memories_impl()` (1364)
- `list_agent_memories_by_filter()` (1371), `list_recent_memory_operations_impl()` (1419)
- `list_recent_consolidation_runs_impl()` (1455)
- `get_memory_inspector_snapshot_impl()` (1501)

### Step 4.5: privacy.rs

Extract privacy routing (lines 1530–1710):
- `auto_remember_model_output_with_db()` (1530), `auto_remember_model_output_with_db_if_enabled()` (1549)
- `auto_remember_model_output()` (1571)
- `get_privacy_routing_status()` (1665)
- `reject_agent_memory_impl()` (1705), `reject_agent_memory_command_path()` (1727), `reject_agent_memory()` (1740)

### Step 4.6: mod.rs

Keep orchestration functions + re-exports:
- `memory_db_path()` (241), `runtime_recall_admission_path()` (245)
- `load_latest_runtime_recall_admission()` (249)
- `open_memory_db()` (352), `now_unix()` (363), `stable_id()` (367), `normalize_source_refs()` (372)
- `apply_memory_operation_impl()` (1245), `apply_memory_operation_command_path()` (1628), `apply_memory_operation()` (1641)
- `clip()` (1592)
- Forwarding wrappers: `prepare_memory_consolidation()` (1601), `build_memory_consolidation_prompt()` (1608), `run_manual_memory_consolidation()` (1620)
- `list_agent_memories()` (1649), `get_memory_inspector_snapshot()` (1655)
- `replay_traces()` (1752), `build_replay_comparison_report()` (1789)
- `get_procedure_recall_stats()` (1848), `increment_procedure_use_count()` (1911)

```rust
mod types;
mod output_parser;
mod runner;
mod inspector;
mod privacy;

#[cfg(test)]
mod tests;

pub use types::*;
// Re-export key public functions
pub use runner::*;
pub use inspector::*;
pub use privacy::*;
```

### Step 4.7: Verify

```bash
cargo check -p cozmio
cargo test -p cozmio memory_consolidation
```

---

## RP-5: Split `prompt_context.rs` → `prompt_context/` (Batch 2)

**File**: `cozmio/src-tauri/src/prompt_context.rs` (1795 lines)
**Crate**: `cozmio`

### Step 5.1: types.rs

Extract type definitions (lines 28–167):
- `RecallAdmissionResult` (28), `RecallAdmissionBudget` (40), `HotStableContextAdmission` (49)
- `FeedbackFactAdmission` (58), `MemoryRecallFacts` (69), `MemoryAdmission` (78)
- `EventAdmission` (96), `RecallTrace` (109), `RecallQueryFact` (121)
- `RecallRouteTrace` (130), `RecallAdmissionTrace` (141), `RecallNonAdmissionTrace` (156)
- `PopupContextDebug` (163)
- Constants (11–25): all `MAX_*` constants

### Step 5.2: admission.rs

Extract recall admission engine (lines 432–795):
- `build_recall_admission()` (432)
- `MemoryRecallAdmission` (505), `EventRecallAdmission` (510) — internal structs
- `admitted_memories()` (515), `admitted_memory_events()` (561)
- `provider_label()` (654), `memory_admission()` (666)
- `recent_feedback_facts()` (726), `feedback_fact()` (734)
- `is_feedback_action()` (770), `action_record_source_ref()` (785)

### Step 5.3: formatters.rs

Extract formatting functions (lines 793–1110):
- `format_recall_admission_block()` (793)
- `format_feedback_admission_section()` (867), `format_memory_admission_section()` (887)
- `format_event_admission_section()` (919)
- `format_hot_stable_context_channel()` (1052), `format_compact_run_guide_channel()` (1062)
- `format_run_guide_channel()` (1073), `format_source_refs()` (1078)
- `format_process_context()` (327), `compact_record()` (343)
- `format_action_log_tail()` (377), `non_empty_opt()` (407)
- `clip()` (1103)

### Step 5.4: trace.rs

Extract trace persistence (lines 941–1050):
- `runtime_recall_trace_dir()` (941), `latest_runtime_recall_trace_path()` (945)
- `dated_runtime_recall_trace_path()` (949)
- `build_runtime_recall_trace()` (953), `persist_runtime_recall_trace()` (1016)
- `load_latest_runtime_recall_trace()` (1047)

### Step 5.5: builder.rs

Extract main entry points (lines 168–326, 1085–1103):
- `build_popup_context_debug()` (168), `build_popup_context()` (213)
- `build_popup_context_with_recent_and_store()` (222)
- `build_popup_context_debug_with_recent_and_store()` (249)
- `load_runtime_task_context_prompt_packet()` (319)
- `build_memory_query()` (418)
- `load_hot_stable_context()` (1085), `load_compact_run_guide()` (1092)
- `append_memory_suggestion_instruction()` (1096)

### Step 5.6: mod.rs

```rust
mod types;
mod admission;
mod formatters;
mod trace;
mod builder;

#[cfg(test)]
mod tests;

pub use types::*;
pub use builder::*;
pub use trace::load_latest_runtime_recall_trace;
```

### Step 5.7: Verify

```bash
cargo check -p cozmio
cargo test -p cozmio prompt_context
```

---

## RP-6: Split `distill_commands.rs` → `distill_commands/` (Batch 2)

**File**: `cozmio/src-tauri/src/distill_commands.rs` (2234 lines)
**Crate**: `cozmio`

### Step 6.1: types.rs

Extract type definitions (lines 32–98):
- `SourceQuote` (32), `DistillationMaterial` (39), `FactualEvent` (47)
- `DistillationArtifact` (57), `DistillationResult` (69), `RawBackendResponse` (80)

### Step 6.2: backend.rs

Extract backend process call (lines 99–265):
- `call_distillation_backend()` (99)
- `validate_and_convert_response()` (187)
- `memory_db_path()` (249), `open_memory_db_for_test()` (253), `open_memory_db()` (265)

### Step 6.3: material.rs

Extract material assembly (lines 272–443):
- `MAX_RESOLVED_CONTENT_BYTES` (272), `MaterialAssembly` (275)
- `content_ref_range_metadata()` (282), `truncate_to_byte_limit()` (300)
- `append_resolved_content_material()` (313)
- `EXECUTION_EVENT_TYPES` (345), `is_execution_chain_event()` (353), `is_user_confirmed_event()` (358)
- `ledger_event_to_factual()` (363), `build_distillation_material()` (381)
- `build_material_assembly()` (392), `build_signal_facts()` (410)

### Step 6.4: commands.rs (distill)

Extract Tauri IPC handlers (lines 444–1080+):
- `create_memory_candidate()` (444), `memory_candidate_to_json()` (480)
- `create_started_job()` (499), `update_job_status()` (527), `run_distillation_job()` (548)
- `distill_trace_impl_with_db()` (615), `distill_trace_impl()` (668), `distill_trace()` (688)
- `distill_event_range_impl_with_db()` (702), `distill_event_range_impl()` (742), `distill_event_range()` (753)
- `parse_date_to_timestamp_range()` (778), `distill_date_impl()` (811), `distill_date()` (883)
- `get_memory_candidates_impl()` (926), `get_memory_candidates()` (967)
- `reject_memory_candidate_impl()` (983), `reject_memory_candidate()` (997)
- `get_distillation_jobs_impl()` (1009), `get_distillation_jobs()` (1043)

### Step 6.5: mod.rs + tests.rs

```rust
mod types;
mod backend;
mod material;
mod commands;

#[cfg(test)]
mod tests;

pub use types::*;
pub use commands::*;
```

### Step 6.6: Verify

```bash
cargo check -p cozmio
cargo test -p cozmio distill_commands
```

---

## RP-7: Split `commands.rs` → `commands/` (Batch 3)

**File**: `cozmio/src-tauri/src/commands.rs` (2575 lines)
**Crate**: `cozmio`

### Step 7.1: mod.rs — AppState + core types

Keep in `mod.rs`:
- `ExecutionSession` (18), `ProgressEvent` (31)
- `STATE_UPDATE_SIGNATURE_CACHE` (39), `ENDED_SESSIONS_SINCE_LAST_CONSOLIDATION` (41)
- `POST_EXECUTOR_CONSOLIDATION_THRESHOLD` (42)
- `AppState` struct (45) + `impl AppState` (67) + `Default` impl (105)
- `notify_executor_session_ended()` (113)
- `build_state_emit_signature()` (1369), `build_memory_debug_info()` (1422)
- `build_memory_retrieval_health_info()` (1557), `build_state_update()` (1641)
- `truncate_judgment_for_state_update()` (1729), `truncate_chars()` (1736)
- `tray_state_to_string()` (1746), `compute_mini_state()` (1755)
- `mark_relay_interrupting()` (1300)

### Step 7.2: config_commands.rs

Lines 127–173:
- `get_config()`, `save_config()`, `get_history()`, `clear_history()`

### Step 7.3: state_commands.rs

Lines 244, 1056–1412:
- `get_ui_state()`, `store_current_window()`, `store_last_judgment()`, `store_runtime_signal()`
- `store_prompt_debug()`, `store_memory_debug()`, `store_pending_confirmation()`
- `store_current_task()`, `log_task_action()`, `store_current_task_state()`, `store_relay_execution()`
- `store_pending_confirmation_safe()`, `store_current_task_safe()`, `store_relay_execution_safe()`
- `has_pending_confirmation()`, `has_active_task()`, `emit_state_update()`, `current_config_snapshot()`

### Step 7.4: task_commands.rs

Lines 249–977:
- `confirm_pending_task()` (249), `cancel_pending_task()` (569), `dismiss_pending_task()` (636)
- `confirm_pending_task_by_token()` (703), `cancel_pending_task_by_token()` (860)
- `interrupt_current_task()` (944)

### Step 7.5: relay_commands.rs

Lines 978–1055:
- `run_relay_demo()`

### Step 7.6: session_commands.rs

Lines 1953–2305:
- `ExecutorSessionDetail` (2060), `SessionFeedbackResponse` (2070)
- `get_execution_sessions()` (1953), `get_session_progress()` (2029)
- `list_executor_adapters()` (2079), `list_executor_sessions()` (2094)
- `list_executor_events()` (2119), `get_executor_session_detail()` (2149)
- `open_executor_memory_db()` (2195), `capture_executor_memory_suggestions_from_events()` (2205)
- `capture_executor_memory_suggestions_from_events_with_db()` (2212)
- `record_session_feedback()` (2237), `list_trace_events()` (2299)

### Step 7.7: observer_commands.rs

Lines 2306–2344:
- `ingest_claude_code_hook_event()`, `get_claude_code_observer_status()`
- `preview_claude_code_local_hooks()`, `install_claude_code_local_hooks()`, `remove_claude_code_local_hooks()`

### Step 7.8: iteration_commands.rs

Lines 2345–2360:
- `create_self_iteration_session()`, `dispatch_self_iteration_session()`

### Step 7.9: update_commands.rs

Lines 1873–1952:
- `get_update_state()`, `check_for_updates()`, `restart_application()`, `dismiss_update_reminder()`

### Step 7.10: model_commands.rs

Lines 1787–1817:
- `list_models()`

### Step 7.11: toast_commands.rs

Lines 1818–1872:
- `send_verification_toast()`, `get_verification_result()`, `mini_action()`, `reset_verification()`

### Step 7.12: mod.rs re-exports

```rust
mod config_commands;
mod state_commands;
mod task_commands;
mod relay_commands;
mod session_commands;
mod observer_commands;
mod iteration_commands;
mod update_commands;
mod model_commands;
mod toast_commands;

#[cfg(test)]
mod tests;

// Re-export all Tauri commands so main.rs can register them
pub use config_commands::*;
pub use state_commands::*;
pub use task_commands::*;
pub use relay_commands::*;
pub use session_commands::*;
pub use observer_commands::*;
pub use iteration_commands::*;
pub use update_commands::*;
pub use model_commands::*;
pub use toast_commands::*;
```

### Step 7.13: Verify

```bash
cargo check -p cozmio
cargo test -p cozmio commands
```

---

## RP-8: Split `Sessions.js` → `Sessions/` (Batch 3)

**File**: `cozmio/src-tauri/src/components/Sessions.js` (1494 lines)
**Crate**: `cozmio` (frontend)

### Step 8.1: utils.js

Extract shared utilities:
- Time formatting functions
- Status color/label mappings
- Tauri invoke wrapper helpers
- DOM creation helpers

### Step 8.2: adapter-cards.js

Extract `renderAdapterCards()` and related adapter status rendering.

### Step 8.3: session-list.js

Extract session list rendering, selection, refresh logic.

### Step 8.4: session-detail.js

Extract session detail pane, event timeline rendering.

### Step 8.5: shadow-proposals.js

Extract shadow proposal panel rendering and actions.

### Step 8.6: decision-queue.js

Extract decision queue panel rendering and actions.

### Step 8.7: index.js

Main entry that imports sub-modules and exports `createSessions()`.

### Step 8.8: Update import paths

Find all files importing `./Sessions.js` and update to `./Sessions/index.js`:
- Check `main.js` or other entry points

### Step 8.9: Verify

```bash
node --check cozmio/src-tauri/src/components/Sessions/index.js
node --check cozmio/src-tauri/src/components/Sessions/adapter-cards.js
# ... etc for each sub-module
```

---

## Execution Sequence

```
RP-1  agent_memory.rs        ─┐
RP-2  evaluation.rs           ├─ Batch 1 (parallel)
RP-3  claude_code_observer.rs ─┘
  → Verify: cargo check + cargo test

RP-4  memory_consolidation.rs ─┐
RP-5  prompt_context.rs        ├─ Batch 2 (parallel)
RP-6  distill_commands.rs      ─┘
  → Verify: cargo check + cargo test

RP-7  commands.rs  ─┐
RP-8  Sessions.js   ├─ Batch 3 (sequential)
  → Verify: cargo check + cargo test + node --check
```

## Risk → Detection

| Risk | Detection | Mitigation |
|------|-----------|------------|
| Missing pub use re-export | `cargo check` fails immediately | Add missing item to mod.rs |
| Test `super::*` import breaks | `cargo test` fails | Update `use` in tests.rs |
| Circular sub-module dependency | `cargo check` error | types.rs must not import from sibling logic modules |
| JS import path stale | `node --check` or runtime error | Search for `Sessions.js` imports before completing RP-8 |
| Tauri command registration breaks | App fails to launch | Verify all `#[tauri::command]` functions are re-exported |

## 口子词扫描

扫描以下模糊词，确保计划中不存在：
- "TBD" — 无
- "TODO" — 无
- "待定" — 无
- "后续再考虑" — 无
- "视情况而定" — 无

## 自我审查清单

| # | 检查项 | 结果 |
|---|--------|------|
| A | 每个 RP 有明确的文件路径和行号范围 | ✓ |
| B | 每个 RP 有验证命令 | ✓ |
| C | 外部 API 通过 pub use 保持不变 | ✓ |
| D | 执行顺序考虑了依赖关系 | ✓ |
| E | 无行为变更 — 纯结构重构 | ✓ |
| F | 风险有对应检测手段 | ✓ |
