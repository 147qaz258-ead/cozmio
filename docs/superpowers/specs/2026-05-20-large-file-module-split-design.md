# Large File Module Split Design

**Date**: 2026-05-20
**Status**: Approved
**Scope**: 8 source files (7 Rust + 1 JS), total ~17,352 lines

## Problem

Cozmio 的 `src-tauri/src/` 目录下有多个文件超过 1500 行，最大的 `memory_consolidation.rs` 达到 2842 行。这些文件混合了类型定义、业务逻辑、IPC 命令、存储层、测试代码，导致：

- 修改一个功能需要读全量代码
- 新人无法快速理解模块边界
- 测试和逻辑混杂，定位困难
- 并发开发容易产生 merge 冲突

## Design Principles

1. **单一职责**：每个子模块只做一件事（types / core logic / IPC adapter / storage）
2. **API 不变**：通过 `pub use` re-export，外部 `use crate::xxx::Yyy` 路径全部不变
3. **测试跟随代码**：测试模块按职责拆到对应子文件，或集中到 `tests.rs`
4. **逐批验证**：按依赖关系分 3 批，每批切完后 `cargo check` + `cargo test` 通过

## Directory Convention

每个大文件变成同名目录 + `mod.rs`：

```
# Before
src-tauri/src/memory_consolidation.rs

# After
src-tauri/src/memory_consolidation/
├── mod.rs           # pub use re-export
├── types.rs         # 结构体、枚举
├── runner.rs        # 核心逻辑
└── ...
```

Rust 的 `mod memory_consolidation;` 会自动解析 `memory_consolidation/mod.rs`，无需修改 `main.rs` 的 mod 声明。

---

## Batch 1: Bottom Layer (no cross-file dependencies)

### 1. `agent_memory.rs` (2025 lines) → `agent_memory/`

**Crate**: `cozmio_memory`

| Sub-module | Responsibility | Key Items |
|-----------|---------------|-----------|
| `mod.rs` | Re-export | `pub use types::*; pub use store::AgentMemoryStore;` etc. |
| `types.rs` | All struct/enum definitions | `AgentMemory`, `MemoryOperation`, `ExperienceSource`, `ConsolidationRun`, `MemoryOperationRecord`, `MemoryWrite`, `HybridRecallResult`, `HybridRecallBatch` |
| `store.rs` | Core CRUD + lifecycle | `AgentMemoryStore::new()`, `init_db()`, `insert_memory()`, `update_memory()`, `get_memory()`, `list_memories()`, `delete_memory()`, `set_lifecycle()`, `set_rejected()` |
| `recall.rs` | Search + ranking | `hybrid_recall()`, `hybrid_recall_batch()`, `get_related_memories()`, `get_procedure_recall_stats()`, `record_memory_use()` |
| `embedding.rs` | Vector operations | `backfill_embeddings()`, `get_unembedded_memories()`, `update_memory_embedding()`, `embed_and_store()` |
| `experience.rs` | Experience source mgmt | `insert_experience_source()`, `list_experience_sources()`, `source_from_experience()`, `get_consolidation_runs()`, `insert_consolidation_run()` |
| `tests.rs` | Unit tests | Migrated from original `#[cfg(test)] mod tests` |

**External API preserved**: `cozmio_memory::AgentMemory`, `cozmio_memory::AgentMemoryStore` etc. all remain accessible via `pub use` in `mod.rs`.

---

### 2. `evaluation.rs` (1843 lines) → `evaluation/`

**Crate**: `cozmio` (src-tauri)

| Sub-module | Responsibility | Key Items |
|-----------|---------------|-----------|
| `mod.rs` | Re-export | |
| `types.rs` | Type definitions | `EvaluationSample`, `EvaluationResult`, `EvaluationFeedback`, `EvalCase`, `BehaviorEvalScore`, `Judgment` enum |
| `sample_store.rs` | Sample persistence | `EvaluationSampleStore` with SQLite CRUD |
| `result_store.rs` | Result persistence | `EvaluationResultStore` |
| `feedback_store.rs` | Feedback persistence | `EvaluationFeedbackStore` |
| `eval_case_store.rs` | Eval case persistence | `EvalCaseStore` |
| `runner.rs` | Evaluation execution | `EvalRunner`, `run_evaluation()`, scoring logic, result JSON export |
| `tests.rs` | Unit tests | |

---

### 3. `claude_code_observer.rs` (2576 lines) → `claude_code_observer/`

**Crate**: `cozmio` (src-tauri)

| Sub-module | Responsibility | Key Items |
|-----------|---------------|-----------|
| `mod.rs` | Re-export | |
| `types.rs` | Type definitions | `ClaudeCodeHookEvent`, `ClaudeCodeObserverStatus`, `SessionLink`, `TranscriptLine`, `TranscriptImportState` |
| `event_store.rs` | JSONL persistence | `claude_events_path()`, `load_events_from_disk()`, `append_event_to_disk()` |
| `session_linker.rs` | Session↔trace linking | Auto-link by CWD, `SessionLink` CRUD, `link_session_to_trace()` |
| `transcript.rs` | Transcript parsing | `import_transcript_file()`, `TranscriptImportState`, event classification |
| `hooks.rs` | Local hook management | `install_local_hooks()`, `remove_local_hooks()`, `preview_local_hooks()` |
| `tests.rs` | Unit tests | |

---

## Batch 2: Middle Layer (depends on Batch 1 types)

### 4. `memory_consolidation.rs` (2842 lines) → `memory_consolidation/`

**Crate**: `cozmio` (src-tauri)

| Sub-module | Responsibility | Key Items |
|-----------|---------------|-----------|
| `mod.rs` | Re-export | |
| `types.rs` | ~23 struct/enum definitions | `ConsolidationSourceInput`, `ConsolidationSource`, `RelatedMemory`, `ConsolidationPacket`, `ProcedureRecallStats`, `ProcedureUsageDto`, `MemoryOperationInput`, `AgentMemoryDto`, `MemoryInspectorSnapshot`, `RuntimeRecallAdmissionSnapshot` |
| `output_parser.rs` | Model output parsing | `parse_model_output()` → `Vec<MemoryOperationInput>` |
| `runner.rs` | Consolidation execution | `run_consolidation()`, idle trigger, cooldown management |
| `privacy.rs` | Privacy routing | Memory write gating, sensitivity filtering |
| `inspector.rs` | Read-only snapshots | `build_memory_inspector_snapshot()`, `build_runtime_recall_admission_snapshot()` |
| `tests.rs` | Unit tests | |

---

### 5. `prompt_context.rs` (1795 lines) → `prompt_context/`

**Crate**: `cozmio` (src-tauri)

| Sub-module | Responsibility | Key Items |
|-----------|---------------|-----------|
| `mod.rs` | Re-export | |
| `types.rs` | Internal types | `RecallAdmissionResult`, `RecallAdmissionBudget`, `HotStableContextAdmission`, `FeedbackFactAdmission`, `MemoryRecallFacts`, `MemoryAdmission`, `EventAdmission`, `RecallRouteTrace`, `PopupContextDebug` |
| `admission.rs` | Recall admission engine | Scoring, budget allocation, admission decisions |
| `formatters.rs` | Text formatting | Context pack assembly, hot context formatting, memory/event block formatting |
| `trace.rs` | Trace persistence | `persist_runtime_recall_trace()`, recall trace JSON writing |
| `builder.rs` | Main entry point | `build_observer_context()`, orchestrates admission + formatting |
| `tests.rs` | Unit tests | |

---

### 6. `distill_commands.rs` (2234 lines) → `distill_commands/`

**Crate**: `cozmio` (src-tauri)

| Sub-module | Responsibility | Key Items |
|-----------|---------------|-----------|
| `mod.rs` | Re-export | |
| `types.rs` | Type definitions | `SourceQuote`, `DistillationMaterial`, `FactualEvent`, `DistillationArtifact`, `DistillationResult`, `RawBackendResponse`, `DistillationJob`, `MemoryCandidate` |
| `backend.rs` | External process call | `call_distillation_backend()`, process spawn, stdout parsing |
| `material.rs` | Input assembly | `assemble_material()`, ledger event querying |
| `commands.rs` | 12 Tauri IPC handlers | `distill_trace`, `distill_event_range`, `list_distillation_jobs`, etc. |
| `tests.rs` | Unit tests | |

---

## Batch 3: Top Layer (depends on all other modules)

### 7. `commands.rs` (2575 lines) → `commands/`

**Crate**: `cozmio` (src-tauri)

This is the "god module" with 44 Tauri commands. Split by domain:

| Sub-module | Responsibility | Commands |
|-----------|---------------|----------|
| `mod.rs` | `AppState` definition, `ExecutionSession`, `ProgressEvent`, re-export | AppState struct + impl |
| `config_commands.rs` | Config CRUD | `get_config`, `save_config`, `get_history`, `clear_history` |
| `state_commands.rs` | UI state management | `get_ui_state`, `store_*` (13 setters/getters), `emit_state_update`, `current_config_snapshot`, `has_pending_confirmation`, `has_active_task` |
| `task_commands.rs` | Task confirmation flow | `confirm_pending_task`, `cancel_pending_task`, `dismiss_pending_task`, `confirm/cancel_pending_task_by_token`, `interrupt_current_task` |
| `relay_commands.rs` | Relay dispatch | `run_relay_demo` |
| `session_commands.rs` | Session/executor | `get_execution_sessions`, `get_session_progress`, `list_executor_adapters/sessions/events`, `get_executor_session_detail`, `record_session_feedback`, `list_trace_events` |
| `observer_commands.rs` | Claude Code hooks | `ingest_claude_code_hook_event`, `get_claude_code_observer_status`, `preview/install/remove_claude_code_local_hooks` |
| `iteration_commands.rs` | Self-iteration | `create_self_iteration_session`, `dispatch_self_iteration_session` |
| `update_commands.rs` | App updates | `get_update_state`, `check_for_updates`, `restart_application`, `dismiss_update_reminder` |
| `model_commands.rs` | Model listing | `list_models` |
| `toast_commands.rs` | Toast/verification | `send_verification_toast`, `get_verification_result`, `mini_action`, `reset_verification` |
| `tests.rs` | Unit tests | |

---

### 8. `Sessions.js` (1494 lines) → `Sessions/`

**Crate**: `cozmio` (src-tauri, frontend)

This is a vanilla JS Tauri web component, not React. Uses ES module imports.

| Sub-module | Responsibility | Key Items |
|-----------|---------------|-----------|
| `index.js` | Main entry, component assembly | `createSessions()`, imports and wires sub-components |
| `adapter-cards.js` | Executor adapter status cards | `renderAdapterCards()`, connection status display |
| `session-list.js` | Session list | Session rendering, selection, refresh |
| `session-detail.js` | Session detail pane | Event timeline, session metadata |
| `shadow-proposals.js` | Shadow proposal panel | Shadow proposal list, accept/reject actions |
| `decision-queue.js` | Decision queue panel | Decision list, resolve actions |
| `utils.js` | Shared utilities | Time formatting, status color mapping, Tauri invoke helpers |

**Import path change**: Other files that import from `./Sessions.js` will need to change to `./Sessions/index.js`.

---

## Global Changes

### Rust Module Resolution

No changes needed for `mod` declarations in `main.rs` or `lib.rs`. Rust resolves `mod foo;` to either `foo.rs` or `foo/mod.rs` automatically.

### JS Import Paths

Files that import from `Sessions.js` need updating:

```js
// Before
import { createSessions } from './Sessions.js';

// After
import { createSessions } from './Sessions/index.js';
```

Or configure the bundler to resolve directory imports.

### Test Verification

After each file split:
1. `cargo check -p <crate>` — compilation passes
2. `cargo test -p <crate>` — all tests pass
3. `node --check <file>.js` — JS syntax valid (for Sessions.js)
4. Delete original file
5. Git commit

---

## Execution Order

```
Batch 1 (parallel):
  ├── agent_memory.rs → agent_memory/
  ├── evaluation.rs → evaluation/
  └── claude_code_observer.rs → claude_code_observer/
  Verify: cargo check + cargo test

Batch 2 (parallel, depends on Batch 1):
  ├── memory_consolidation.rs → memory_consolidation/
  ├── prompt_context.rs → prompt_context/
  └── distill_commands.rs → distill_commands/
  Verify: cargo check + cargo test

Batch 3 (sequential, depends on Batch 1+2):
  ├── commands.rs → commands/
  └── Sessions.js → Sessions/
  Verify: cargo check + cargo test + node --check
```

## Risks

1. **Re-export completeness**: Missing a `pub use` item breaks downstream code. Mitigation: `cargo check` catches immediately.
2. **Test migration**: Tests using `super::*` need adjustment when moving to separate files. Mitigation: `cargo test` catches failures.
3. **Circular dependencies**: Sub-modules within a directory might create cycles. Mitigation: types.rs has no imports from sibling modules; only logic modules import types.
4. **JS module resolution**: Tauri's dev server may need config for directory imports. Mitigation: test with `node --check` and live dev server.
