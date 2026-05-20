# Memory Observability and Multi-Source Recall Plan

Date: 2026-05-19

## Human Direction

Cozmio's memory direction, in plain language:

> Let the computer remember factual things that happened, make those facts searchable later, and show why a retrieved fact was used before an agent relies on it.

This is not "the code knows what the user is doing".

This is:

- the computer records factual traces;
- retrieval brings back candidate facts from many sources;
- code shows mechanical evidence for retrieval;
- the agent/user decides whether those facts matter.

The current user concern is correct: if recall only admits `agent_memories`, Cozmio loses the broader desktop reality. If recall admits everything without trace/eval, Cozmio becomes noisy and nobody knows what it is doing.

The product target for this slice:

> Cozmio should make memory retrieval observable before making it more powerful.

## External Reference

MIRIX is a relevant reference, but Cozmio should borrow the architecture idea, not the exact taxonomy.

- MIRIX paper: https://arxiv.org/abs/2507.07957
- MIRIX GitHub: https://github.com/Mirix-AI/MIRIX

Useful MIRIX ideas:

- capture on-screen activity into structured memories;
- separate memory types rather than treating "memory" as one bucket;
- coordinate update/retrieval through memory agents;
- use both lexical and embedding retrieval.

Cozmio adaptation:

- keep code-owned facts and model-owned interpretation separate;
- use broad source capture, but do not let code labels define semantic relevance;
- expose recall health and recall trace first, then expand admission.

## Current Truth

Repository state was checked on 2026-05-19.

Relevant files:

- `cozmio/cozmio_memory/src/memory_events.rs`
- `cozmio/cozmio_memory/src/search.rs`
- `cozmio/cozmio_memory/src/agent_memory.rs`
- `cozmio/cozmio_memory/src/embed_provider.rs`
- `cozmio/cozmio_memory/src/embed_fastreembed.rs`
- `cozmio/src-tauri/src/memory_commands.rs`
- `cozmio/src-tauri/src/prompt_context.rs`
- `cozmio/src-tauri/src/components/StatusPanel.js`
- `cozmio/src-tauri/src/components/MemoryInspector.js`

Current facts:

1. `memory_events` already exists as a broad factual event table.
   - Fields include `timestamp`, `source`, `window_title`, `content`, `raw_ref`, `embedding`, `thread_id`, `evidence_source`.
   - FTS5 exists for `memory_events`.
   - Optional vector table is present behind feature `vec`, but `src-tauri` does not enable `vec`.

2. `agent_memories` already exists as consolidated memory.
   - It has `layer`, `lifecycle`, `source_refs_json`, `embedding`, `embedding_model`, `embedding_dimension`, `embedding_generated_at`.
   - Runtime observer recall currently goes mainly through `AgentMemoryStore::recall_active_hybrid_with_status`.

3. Embedding provider is configured but not visibly observable.
   - `src-tauri/Cargo.toml` enables `cozmio_memory` feature `fastembed`.
   - `FastEmbedProvider::new()` returns an available provider only if `fastembed::TextEmbedding::try_new(Default::default())` succeeds.
   - If FastEmbed fails, `create_provider(ProviderType::FastEmbed)` returns a disabled provider rather than surfacing a hard runtime error.
   - Current UI does not clearly show whether embedding is initialized, disabled, falling back, or actually used in the last recall.

4. There is already a hybrid search engine for `memory_events`.
   - `SearchEngine::search()` combines FTS5 and vector search if the provider is available.
   - Vector search falls back to in-memory scan when the `vec` feature is not enabled.
   - Existing IPC `search_memory` uses this path.

5. Observer prompt context currently does not use broad `memory_events` recall.
   - Recent fix intentionally restricted prompt admission to avoid noisy low-level records leaking straight into observer prompt.
   - That was a safety stopgap, not the final memory architecture.

6. Latest verification state:
   - `verification/last_result.json` is `PASS_WITH_CAVEAT` for observer context boundary cleanup.
   - Caveats include one old `dispatch blocked` wording and missing live desktop fault-injection test.

## Non-Negotiable Boundary

Code may use mechanical metadata:

- source kind;
- source reference;
- capture time;
- window title;
- process name;
- raw content excerpt;
- embedding availability;
- embedding model/dimension;
- BM25 score;
- vector score;
- recency;
- source table;
- byte/token budget;
- user-confirmed accept/reject feedback.

Code must not use semantic labels to decide relevance:

- user intent;
- task stage;
- stuck/not stuck;
- important/not important;
- current workflow phase;
- "this is useful for the current task";
- "this is the user's goal".

Embedding model output is also not final truth. It is only a candidate generator.

## Architecture Shape

The memory pipeline must become:

```text
fact sources
  -> memory_events / raw factual stores
  -> multi-source candidate retrieval
  -> recall trace
  -> mechanical admission budget
  -> agent interpretation
  -> user feedback / eval
```

The important distinction:

- **candidate retrieval** may be broad and noisy;
- **prompt admission** must be small, traceable, and measured;
- **semantic interpretation** belongs to the agent/user, not code.

## RP-0: Define Memory Observability Contract

### Goal

Create one factual status object that answers:

> Is vector memory actually running, and what did the last recall use?

### Current Truth

The information exists in fragments:

- provider creation in `prompt_context.rs` and `memory_commands.rs`;
- batch status from `recall_active_hybrid_with_status`;
- embedding counts in `agent_memories`;
- event embeddings in `memory_events`;
- current UI has no coherent memory health surface.

### Implementation Shape

Add a Rust DTO in `ui_state.rs`:

```rust
pub struct MemoryRetrievalHealthInfo {
    pub provider_requested: String,
    pub provider_available: bool,
    pub provider_model: Option<String>,
    pub provider_dimension: Option<usize>,
    pub checked_at: i64,
    pub agent_memory_total: i64,
    pub agent_memory_embedded: i64,
    pub memory_event_total: i64,
    pub memory_event_embedded: i64,
    pub last_recall_mode: Option<String>,
    pub last_recall_fallback_reason: Option<String>,
    pub last_recall_result_count: Option<usize>,
    pub last_recall_trace_ref: Option<String>
}
```

Allowed values:

- `provider_requested`: `"fastembed"`
- `provider_available`: true/false from `EmbeddingProvider::is_available`
- `last_recall_mode`: only mechanical values:
  - `"agent_memory_hybrid_vector"`
  - `"agent_memory_text_fallback"`
  - `"memory_events_hybrid_vector"`
  - `"memory_events_fts_only"`
  - `"no_recall_run"`

Do not add fields such as `task_relevance`, `intent_match`, `is_useful`, `is_current_task`.

### Key Path Tracing

Data sources:

- `agent_memories`: count rows and count `embedding IS NOT NULL`.
- `memory_events`: count rows and count `embedding IS NOT NULL`.
- provider status: instantiate `create_provider(ProviderType::FastEmbed)` once per status read or via a cached probe.
- last recall trace: read latest trace file from RP-1.

Output:

- Add `memory_retrieval_health` to `StateUpdate`.
- Render a compact "记忆检索状态" panel in `StatusPanel.js` or `MemoryInspector.js`.

### Tests

- provider disabled fixture returns `provider_available=false`.
- empty DB returns counts 0 and no recall run.
- DB with embedded agent memory returns correct coverage.

## RP-1: Persist Recall Trace v0

### Goal

Every runtime recall must leave a trace explaining mechanically:

- what query facts were used;
- which retrieval routes ran;
- which candidates were found;
- which candidates were admitted to prompt;
- which were rejected due to budget/source availability, not semantics.

### Current Truth

`prompt_context.rs` already has `MemoryRecallFacts`, `MemoryAdmission`, and channels, but the trace is only partly visible in prompt/debug and not saved as a durable artifact.

### Implementation Shape

Add:

```rust
pub struct RecallTrace {
    pub trace_id: String,
    pub captured_at: i64,
    pub query_facts: Vec<RecallQueryFact>,
    pub routes: Vec<RecallRouteTrace>,
    pub admitted: Vec<RecallAdmissionTrace>,
    pub not_admitted: Vec<RecallNonAdmissionTrace>,
}
```

Use files:

```text
%LOCALAPPDATA%/cozmio/recall_traces/latest_runtime_recall_trace.json
%LOCALAPPDATA%/cozmio/recall_traces/YYYY-MM-DD/<trace_id>.json
```

`RecallQueryFact` may contain:

- `source_ref`
- `source_type`
- `text_excerpt`
- `captured_at`
- `window_title`
- `process_name`

`RecallRouteTrace` may contain:

- `route_name`
- `source_table`
- `provider`
- `vector_available`
- `fallback_reason`
- `candidate_count`
- `duration_ms`

`RecallAdmissionTrace` may contain:

- `candidate_ref`
- `source_table`
- `source_type`
- `score_text`
- `score_vector`
- `score_final`
- `admission_reason`
- `prompt_channel`

`RecallNonAdmissionTrace` may contain only mechanical reasons:

- `budget_exhausted`
- `duplicate_source_ref`
- `empty_content`
- `source_unavailable`
- `provider_unavailable`
- `candidate_layer_not_runtime_admissible`

Do not use:

- `not_relevant`
- `not_current_task`
- `low_importance`
- `user_not_interested`

### Key Path Tracing

Initial trace is written by `prompt_context.rs` because this is where runtime recall is assembled.

Later, other paths such as chat and MemoryInspector can use the same trace writer.

### Tests

- building popup context writes latest trace.
- trace includes provider status and fallback reason.
- trace contains no forbidden semantic keys.
- trace survives empty DB.

## RP-2: Add Broad Candidate Retrieval From `memory_events`

### Goal

Stop treating `agent_memories` as the only runtime recall source.

Runtime recall should retrieve candidates from:

1. `agent_memories`
2. `memory_events`

The code must not decide which is semantically useful. It only creates candidates with scores and provenance.

### Current Truth

`memory_events` already has FTS/vector search via `SearchEngine`, but observer runtime recall does not use it.

### Implementation Shape

In `prompt_context.rs`, add a second candidate route:

```text
route: memory_events_hybrid
query: same factual query string currently used for agent memory
limit: candidate_limit, e.g. 12
```

Use `SearchEngine::search()` with:

```rust
SearchQuery {
    text: Some(query.to_string()),
    time_range: None,
    thread_id: None,
    limit: 12,
}
```

This returns candidates, not admitted prompt lines.

Candidate DTO:

```rust
RuntimeRecallCandidate {
    candidate_ref: String,       // memory_event:<id>
    source_table: String,        // memory_events
    source_type: String,         // existing event.source
    captured_at: String,
    window_title: Option<String>,
    content_excerpt: String,
    raw_ref: Option<String>,
    evidence_source: String,
    text_score: Option<f32>,
    vector_score: Option<f32>,
    final_score: f32,
    retrieval_route: String,
}
```

### Admission Rule

For v0, admit at most:

- `max_agent_memories = 4`
- `max_memory_events = 4`
- `max_total_recall_chars = existing MAX_MEMORY_ADMISSION_BLOCK_CHARS + new event block budget`

Admission is mechanical:

1. sort by route score;
2. deduplicate by `raw_ref` or `candidate_ref`;
3. clip excerpt;
4. record trace.

No code check such as "does this match current task".

### Prompt Wording

Memory event block must say:

```text
这些是按机械检索找回的历史事实片段。它们可能无关，只能作为候选证据，不能当成用户意图或任务结论。
```

### Tests

- memory event candidate with vector score appears in trace.
- memory event can be admitted without being converted to agent memory.
- prompt block labels it as candidate evidence, not conclusion.
- forbidden semantic key scan passes.

## RP-3: Embedding Backfill for `memory_events`

### Goal

Make the broad factual pool searchable by vectors, not only text.

### Current Truth

`agent_memories` have a backfill path. `memory_events` have an `embedding` column, but there is no obvious runtime periodic backfill for event embeddings.

### Implementation Shape

Add to `MemoryEventsStore`:

```rust
pub fn pending_embedding_rows(&self, limit: usize) -> Result<Vec<MemoryEvent>, MemoryError>
pub fn set_event_embedding(&self, event_id: i64, embedding: &[f32]) -> Result<(), MemoryError>
pub fn embedding_counts(&self) -> Result<(i64, i64), MemoryError>
```

Add to `memory_commands.rs`:

```rust
pub(crate) fn embed_pending_memory_events_impl(limit: usize) -> Result<EventEmbeddingBackfillResult, String>
pub fn schedule_event_embedding_backfill_if_due()
```

Call `schedule_event_embedding_backfill_if_due()` near the existing `schedule_embedding_backfill_if_due()` in `main_loop.rs`.

Result DTO:

```rust
EventEmbeddingBackfillResult {
    pub embedded: usize,
    pub skipped: usize,
    pub failed: usize,
    pub provider: String,
    pub model: String,
    pub dimension: usize,
    pub rows: Vec<EventEmbeddingRowResult>
}
```

### Boundary

Embedding event content is allowed because it is mechanical indexing.

Do not create semantic summaries during this backfill.

### Tests

- pending event rows with no embedding are embedded.
- disabled provider returns factual failure.
- dimensions are checked.
- count coverage updates.

## RP-4: Memory Inspector Observability UI

### Goal

Make it visually obvious whether memory is alive.

### UI Surface

Add a "记忆检索状态" area:

- provider: fastembed / disabled
- model/dimension
- agent memory vector coverage
- memory event vector coverage
- last recall route
- last fallback reason
- latest trace link / copy button

Add a "最近一次召回 Trace" panel:

- query facts
- routes
- candidates
- admitted
- not admitted

### User-Facing Language

Use factual language:

- "向量提供器可用"
- "本次召回使用文本回退"
- "候选来自 memory_events"
- "进入 prompt 的片段"

Do not use:

- "相关任务"
- "用户正在"
- "系统判断你需要"
- "重要记忆"

### Tests

- `node --check StatusPanel.js`
- `node --check MemoryInspector.js`
- fixture state renders disabled provider without crashing.

## RP-5: Recall Admission Eval v0

### Goal

Define the 98% target in a way that can be measured.

The target is not:

> vector search is always right.

The target is:

> admitted context shown to the observer should be judged useful/non-misleading in at least 98% of labeled admission lines.

### Eval Data

Create:

```text
verification/recall_admission_eval/cases/*.json
verification/recall_admission_eval/expected/*.json
verification/recall_admission_eval/run_recall_admission_eval.ps1
verification/recall_admission_eval/result.json
```

Case format:

```json
{
  "case_id": "debug_ollama_busy_001",
  "current_facts": {
    "window_title": "...",
    "process_name": "...",
    "recent_records": []
  },
  "memory_events": [],
  "agent_memories": [],
  "expected_admitted_refs": [],
  "expected_forbidden_refs": []
}
```

Metric:

```text
admission_precision = useful_admitted / total_admitted
forbidden_admission_count = number of expected_forbidden_refs admitted
trace_completeness = trace files with query/routes/candidates/admitted
```

Gate:

- `admission_precision >= 0.98`
- `forbidden_admission_count == 0`
- `trace_completeness == 1.0`

For first implementation, use at least 10 cases. Do not claim 98% until there are at least 50 real cases.

### Tests

- eval script exits non-zero if precision under threshold.
- result JSON records counts, not only pass/fail.
- eval cases include both event-only and agent-memory-only useful facts.

## RP-6: Feature/Flywheel Updates

### Goal

Record the feature as incomplete until observability and eval exist.

### Updates

Add/update `feature_list.json` entry:

```text
MEMORY-OBSERVABILITY-MULTISOURCE-RECALL
status: planned / in_progress / pass_with_caveat
```

Update `verification/last_result.json` after implementation.

Update `claude-progress.txt` with:

- what was implemented;
- whether vectors are actually available;
- latest eval result;
- next required action.

## Risk -> Detection

| Risk | Detection |
| --- | --- |
| Vector provider silently disabled | MemoryRetrievalHealthInfo shows provider_available=false and fallback reason |
| Recall becomes noisy after adding memory_events | Recall Admission Eval precision drops below threshold |
| Code starts using semantic filters | Forbidden key scan on DTOs/traces/prompt_context |
| Prompt becomes too large | Trace records admitted char counts and budget exhaustion |
| Agent treats candidates as truth | Prompt wording says candidates may be unrelated; eval includes misleading candidate cases |
| Event embeddings never get generated | memory_event_embedded / memory_event_total stays near 0 |
| sqlite-vec unavailable causes confusion | health shows in-memory vector fallback vs sqlite-vec route clearly |

## Forbidden Semantic Scan

Scan changed files for these terms:

```text
user_intent
task_stage
workflow_stage
is_stuck
stuck
important
relevant_to_task
should_interrupt
just_arrived
is_oscillating
last_switch_direction
```

Allowed only in:

- docs explaining forbidden terms;
- tests that assert absence;
- legacy unrelated code explicitly recorded as caveat.

## Verification Commands

Required after implementation:

```powershell
cargo test --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio_memory memory_events
cargo test --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio_memory search
cargo test --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio prompt_context
cargo test --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio memory_commands
cargo check --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio
node --check D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/components/StatusPanel.js
node --check D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/components/MemoryInspector.js
python -m json.tool D:/C_Projects/Agent/cozmio/feature_list.json
python -m json.tool D:/C_Projects/Agent/cozmio/verification/last_result.json
powershell -ExecutionPolicy Bypass -File D:/C_Projects/Agent/cozmio/verification/recall_admission_eval/run_recall_admission_eval.ps1
```

## Self Review

A. Current truth grounded in repo: yes.

B. Decision entropy removed: yes. The plan fixes exact source tables, DTOs, file paths, admission reasons, and verification gates.

C. Semantic boundary preserved: yes. Code can use mechanical metadata only.

D. User's concern addressed: yes. The plan does not restrict recall to agent memories and does not let vector search become hidden truth.

E. MIRIX reference adapted: yes. Multi-source memory and specialized memory surfaces are borrowed; broad marketing claims are not.

F. Remaining caveat: This plan creates observability and broad retrieval. It does not yet create the later Task Proposal Queue.
