# Stage 1 Plan 11: World Digestion Pipeline And Vector-Backed Memory Tree

Date: 2026-06-01

Tier: 2 locked plan

Spec inputs:

- `docs/superpowers/specs/2026-06-01-world-digestion-pipeline-design.md`
- `docs/superpowers/specs/2026-06-01-long-term-memory-redesign.md`
- `docs/superpowers/specs/2026-06-01-runtime-data-directory-contract.md`
- `docs/superpowers/specs/2026-05-31-agent-loop-methodology.md`

This plan continues Stage 1 Plan 10. Plan 10 created the runtime directory
contract and memory runtime skeleton. Plan 11 turns that skeleton into an
automatic world digestion loop.

The plan is not a Recall-only plan. The chat page is one verification surface.
The target is Cozmio's raw world becoming a continuously maintained inner world.

## Current Truth

- `cozmio/src-tauri/src/memory_runtime/mod.rs` only runs bootstrap. It ensures
  directories, reads `memory/profile.md` and `memory/context_spine.md` as
  migration evidence, writes `memory/spine.md`, runs audit, and writes runtime
  manifests.
- `cozmio/src-tauri/src/memory_runtime/sleep_loop.rs` has `SleepCursor`,
  `SleepRunRecord`, `MAX_DELTA_CHARS = 4096`, `MAX_SOURCE_REFS = 25`, cursor
  persistence, and run record persistence. It does not scan Bronze, call a
  model, embed packets, write chunks, update branches, or refresh the spine.
- `cozmio/src-tauri/src/memory_runtime/chunk.rs` enforces
  `CHUNK_MAX_TOKENS = 3000` by estimating tokens as `chars / 3.5`. It writes one
  chunk file atomically. It does not trigger compaction when an existing file
  reaches 3000 tokens.
- `cozmio/src-tauri/src/memory_runtime/branch.rs` enforces a 12 KB byte cap.
  This does not match the new model-visible token policy.
- `cozmio/src-tauri/src/memory_runtime/spine.rs` enforces a 12 KB byte cap and
  8 KB target. This does not match the new living-spine target.
- `cozmio/src-tauri/src/memory_runtime/paths.rs` does not include packet buffers
  or vector runtime paths.
- `cozmio/src-tauri/Cargo.toml` depends on
  `cozmio_memory = { path = "../cozmio_memory", default-features = false, features = ["fastembed"] }`.
  The application already compiles the memory crate with FastEmbed support.
- `cozmio/cozmio_memory/src/embed_provider.rs` exposes
  `create_provider(ProviderType::FastEmbed)` and the `EmbeddingProvider` trait.
- `cozmio/cozmio_memory/src/embed_fastreembed.rs` initializes
  `fastembed::TextEmbedding::try_new(Default::default())`, reports dimension
  384, model name `fastembed-default`, and exposes availability facts.
- `cozmio/cozmio_memory/src/search.rs` already contains embedding blob encode,
  decode, and cosine similarity helpers.
- `cozmio/src-tauri/src/model_call_coordinator.rs` already provides priority
  coordination. Background memory jobs must acquire Low priority and skip work
  when a foreground request owns the model slot.
- `verification/last_result.json` reports Plan 10 as
  `pass_static_runtime_pending`. M1 is pending merge, M2 has bootstrap wiring,
  and M3 depends on runtime files after restart.
- `git status --short` shows many Stage 1 files modified or untracked. This
  plan must not assume master contains Plan 6-10 implementation.

## Product Type

Agent system.

Reason: the change affects raw-world ingestion, memory, model calls, vector
structure, background scheduling, context entrances, and verification traces.

## Locked Design Decisions

1. The feature name is World Digestion Pipeline.
2. Raw world files remain Bronze evidence.
3. Silver is mechanical structure: packets, cursors, hashes, token estimates,
   vectors, similarity groups, run records, and path indexes.
4. Gold is model-written Markdown memory.
5. Code never writes durable semantic prose.
6. FastEmbed is a default runtime resource for this pipeline.
7. Vectors are stored for packets and Gold memory outputs in Stage 1 Plan 11.
8. Vectors only drive mechanical grouping, duplicate proximity, cluster
   candidates, and tree maintenance.
9. Vectors never decide what the user means, what phase the work is in, what
   deserves durable emphasis, or the content of memory prose.
10. The 3000-token number is a compression trigger threshold.
11. Model-visible Gold files must be rewritten below their target size after a
    trigger fires.
12. The compression loop maintains meaning by giving the model the previous
    summary plus new evidence, then replacing the summary with a smaller
    model-written version.
13. The pipeline runs automatically at startup, idle ticks, session end, and raw
    evidence threshold crossings.
14. Background digestion never blocks user-visible model calls.

## Runtime Shape

Canonical runtime paths under `%LOCALAPPDATA%\cozmio\memory`:

```text
spine.md
tree_index.json
runtime_audit.json
sleep_cursor.json
branches/
  source/
  topic/
  daily/
chunks/
  YYYY-MM-DD/
packets/
  buffers/
  YYYY-MM-DD/
vector/
  index.sqlite
  model_status.json
runs/
  digestion/
  compaction/
```

Legacy `sleep_runs/` and `dreams/` remain readable. Plan 11 writes new run
records under `runs/` and can keep aliases for compatibility.

## Compression Semantics

Compression is a rolling model-maintained chain.

```text
raw evidence
  -> canonical packet buffer
  -> trigger at 3000 estimated tokens
  -> model writes compact chunk
  -> affected branch appends chunk reference
  -> branch trigger at 3000 estimated tokens
  -> model rewrites branch from old branch + new chunks
  -> spine trigger at 1500 estimated tokens or branch index change
  -> model rewrites spine from old spine + branch summaries
```

Code provides the physical operation:

- detect size threshold;
- collect previous summary text;
- collect new packet or chunk evidence;
- call the model;
- validate output size and source refs;
- atomically write the new file;
- write trace records.

The model provides the semantic operation:

- decide what survives in the summary;
- name the topic branch from evidence;
- preserve uncertainty in natural language;
- phrase durable memory.

## Size Policy

The verifier must report estimated tokens and characters.

Token estimate v1:

```text
estimated_tokens = ceil(chars / 3.5)
```

Limits:

| Object | Trigger | Target after write | Hard reject |
|---|---:|---:|---:|
| packet buffer | 3000 tokens | consumed into chunk | 3600 tokens |
| Gold chunk | 3000 tokens | 800-1200 tokens | 1500 tokens |
| source branch | 3000 tokens | 1200-1800 tokens | 2200 tokens |
| topic branch | 3000 tokens | 1200-1800 tokens | 2200 tokens |
| daily branch | 3000 tokens | 1200-1800 tokens | 2200 tokens |
| spine.md | 1500 tokens | 800-1200 tokens | 1500 tokens |
| model input packet | 2200 tokens | n/a | 2500 tokens |

If a model output exceeds the hard reject limit, code must not truncate it into a
valid memory file. The run record stores `output_rejected_oversize` and the next
cycle retries with smaller input.

## Acceptance Evidence

### Automatic raw-world digestion

- Command: `cargo check -p cozmio --lib`
- Command: `cargo check -p cozmio --bin cozmio`
- Command: `powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_world_digestion_pipeline.ps1`
- Expected: exit code 0.
- File evidence:
  - `%LOCALAPPDATA%\cozmio\memory\packets\YYYY-MM-DD\*.jsonl` exists with fresh
    mtime.
  - `%LOCALAPPDATA%\cozmio\memory\chunks\YYYY-MM-DD\*.md` exists with fresh
    mtime.
  - `%LOCALAPPDATA%\cozmio\memory\branches\source\*.md` exists with fresh mtime.
  - `%LOCALAPPDATA%\cozmio\memory\tree_index.json` lists the new chunk and
    branch.
  - `%LOCALAPPDATA%\cozmio\memory\runs\digestion\YYYY-MM-DD\*.json` exists.
- Log evidence:
  - `cozmio.log` contains `[world_digestion] cycle_start`.
  - `cozmio.log` contains `[world_digestion] packet_written`.
  - `cozmio.log` contains `[world_digestion] chunk_written`.
  - `cozmio.log` contains `[world_digestion] branch_written`.

### Vector model default resource

- Command: `cargo test -p cozmio memory_runtime::vector`
- Command: `powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_memory_vector_runtime.ps1`
- Expected: exit code 0.
- File evidence:
  - `%LOCALAPPDATA%\cozmio\memory\vector\index.sqlite` exists.
  - `%LOCALAPPDATA%\cozmio\memory\vector\model_status.json` contains
    `provider=fastembed`, `compiled=true`, `dimension=384`, and
    `available=true` on a machine where FastEmbed initializes.
  - At least one packet row has `embedding_model=fastembed-default`,
    `embedding_dim=384`, and non-empty embedding bytes.
- Negative evidence:
  - No Gold memory prose is generated from vector scores alone.
  - A vector initialization failure records `available=false` and does not
    prevent packet creation.

### Rolling compression threshold

- Command: `powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_memory_compression_threshold.ps1`
- Fixture: create a packet buffer larger than 3000 estimated tokens.
- Expected:
  - the buffer is consumed into a chunk;
  - the chunk output is below 1500 estimated tokens;
  - the branch update is below 2200 estimated tokens;
  - the run record contains `trigger_reason=packet_buffer_over_3000_tokens`;
  - the raw Bronze fixture remains unchanged.

### Branch rewrite chain

- Command: `powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_branch_rewrite_chain.ps1`
- Fixture: create a branch file above 3000 estimated tokens and two related
  chunk files.
- Expected:
  - model input contains old branch text plus chunk summaries and source refs;
  - branch file is rewritten below 2200 estimated tokens;
  - old branch content is archived under `memory/runs/compaction/...`;
  - source refs survive in the rewritten branch.

### Spine refresh

- Command: `powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_spine_refresh_from_branches.ps1`
- Expected:
  - `spine.md` is rewritten from previous spine plus branch summaries;
  - `spine.md` remains below 1500 estimated tokens;
  - `spine.md` names branch paths instead of directing the model to raw
    `world/days/*.md` as the primary memory entrance.

### Model-visible literal replay

- Command: `cargo test -p cozmio memory_runtime_model_visible_literals`
- Expected:
  - every path literal written into `spine.md` and `tree_index.json` can be
    opened by `read_memory` or `read_evidence`;
  - failure payloads include requested path, resolved path, allowed roots, and
    accepted path forms.

### M1 / M2 / M3

- M1: `git -C D:\C_Projects\Agent\cozmio log master --since="2026-06-01" -- cozmio/src-tauri/src/memory_runtime cozmio/cozmio_memory verification/stage1 docs/superpowers/plans/2026-06-01-stage1-11-world-digestion-pipeline-plan.md`
  returns at least one commit after implementation merge.
- M2: `Select-String -Path cozmio/src-tauri/src/main.rs -Pattern "world_digestion|memory_runtime::start|digestion"`
  returns the default startup wiring outside any default-off feature gate.
- M3: after launching `cozmio.exe`, the runtime files listed in this section
  have mtimes newer than process start.

## RP-1: Memory Runtime Paths And Token Budget Contract

**Current Truth**

- `paths.rs` lacks `packets`, `vector`, and `runs` paths.
- `chunk.rs` has `CHUNK_MAX_TOKENS = 3000`.
- `branch.rs` uses `BRANCH_MAX_BYTES = 12288`.
- `spine.rs` uses byte limits of 12 KB and target 8 KB.

**Implementation Shape**

Add `memory_runtime::budget`:

```rust
pub const TOKEN_CHARS_DIVISOR: f32 = 3.5;
pub const PACKET_TRIGGER_TOKENS: u32 = 3_000;
pub const PACKET_HARD_REJECT_TOKENS: u32 = 3_600;
pub const GOLD_CHUNK_TARGET_TOKENS: u32 = 1_200;
pub const GOLD_CHUNK_HARD_REJECT_TOKENS: u32 = 1_500;
pub const BRANCH_TRIGGER_TOKENS: u32 = 3_000;
pub const BRANCH_TARGET_TOKENS: u32 = 1_800;
pub const BRANCH_HARD_REJECT_TOKENS: u32 = 2_200;
pub const SPINE_TRIGGER_TOKENS: u32 = 1_500;
pub const SPINE_TARGET_TOKENS: u32 = 1_200;
pub const MODEL_INPUT_HARD_REJECT_TOKENS: u32 = 2_500;
```

Extend `MemoryRuntimePaths` with:

```rust
pub packets_dir: PathBuf,
pub packet_buffers_dir: PathBuf,
pub vector_dir: PathBuf,
pub vector_index_path: PathBuf,
pub vector_model_status_path: PathBuf,
pub runs_dir: PathBuf,
pub digestion_runs_dir: PathBuf,
pub compaction_runs_dir: PathBuf,
```

Make `ensure_dirs()` create all new directories.

Replace branch and spine byte-only validation with token-budget validation from
`budget`.

**Key Path Tracing**

```text
memory_runtime::bootstrap
  -> MemoryRuntimePaths::ensure_dirs
  -> budget constants available to chunk/branch/spine/pipeline/verifiers
```

**Risk → Detection**

| Risk | Detection |
|---|---|
| branch/spine keep old 12 KB behavior | `verify_memory_size_contract.ps1` fails |
| new dirs not created at startup | `verify_world_digestion_pipeline.ps1` fails |
| token estimator diverges across modules | unit test imports one `budget::estimate_tokens` |

**Acceptance Evidence**

- `cargo test -p cozmio memory_runtime::budget`
- `cargo test -p cozmio memory_runtime::paths`
- `verify_memory_size_contract.ps1` exit 0

## RP-2: Canonical Packet Buffers From Bronze Sources

**Current Truth**

- Plan 10 has no packet module.
- `sleep_loop.rs` stores cursor line counts but does not scan Bronze.
- Bronze sources exist under `world`, `traces/model_runs`, `fact_stream`, and
  `screen_memory`.

**Implementation Shape**

Add `memory_runtime::packet`.

Types:

```rust
pub struct CanonicalPacket {
    pub packet_id: String,
    pub created_at: String,
    pub source_kind: String,
    pub source_paths: Vec<String>,
    pub source_refs: Vec<String>,
    pub time_start: Option<String>,
    pub time_end: Option<String>,
    pub body: String,
    pub content_hash: String,
    pub estimated_tokens: u32,
}

pub struct PacketCursor {
    pub world_current_hash: Option<String>,
    pub latest_day_path: Option<String>,
    pub latest_day_byte_offset: u64,
    pub latest_session_path: Option<String>,
    pub latest_session_byte_offset: u64,
    pub latest_model_trace_path: Option<String>,
    pub latest_model_trace_line: usize,
}
```

Stage 1 source order:

1. `world/sessions/*.md`
2. `world/days/YYYY-MM-DD.md`
3. `traces/model_runs/YYYY-MM-DD.jsonl`
4. `world/current.md`

Do not consume raw SQLite screen/frame stores in RP-2. Screen evidence reaches
this pipeline through world projections and sessions first.

Packet buffer behavior:

- append canonical packet bodies to
  `memory/packets/buffers/<source-kind>.md`;
- each appended packet has mechanical header lines for packet id, source paths,
  source refs, time range, content hash, and estimated tokens;
- when a buffer reaches 3000 estimated tokens, emit a digestion trigger;
- if a single packet exceeds 2000 tokens, split it by paragraph or line while
  preserving source refs;
- if a packet still exceeds 2500 tokens after splitting, reject it and write a
  run error record.

**Key Path Tracing**

```text
world/session/day/trace files
  -> PacketCursor
  -> CanonicalPacket
  -> memory/packets/YYYY-MM-DD/*.jsonl
  -> memory/packets/buffers/<source-kind>.md
  -> trigger packet_buffer_over_3000_tokens
```

**Risk → Detection**

| Risk | Detection |
|---|---|
| raw day file is copied as one giant packet | packet split test fails |
| cursor advances after failed write | crash-safety test fails |
| source refs disappear | source-ref verifier fails |
| code filters semantic content | static scan checks forbidden labels in packet module |

**Acceptance Evidence**

- `cargo test -p cozmio memory_runtime::packet`
- `verify_world_digestion_pipeline.ps1` packet section PASS

## RP-3: FastEmbed Vector Runtime As Default Resource

**Current Truth**

- `cozmio_memory` already has `EmbeddingProvider`.
- `FastEmbedProvider` reports model facts and embeds text when available.
- The Tauri crate already depends on `cozmio_memory` with `features = ["fastembed"]`.
- No memory_runtime vector index exists.

**Implementation Shape**

Add `memory_runtime::vector`.

Use existing provider:

```rust
let provider = cozmio_memory::embed_provider::create_provider(
    cozmio_memory::embed_provider::ProviderType::FastEmbed,
)?;
```

Create SQLite file:

```text
memory/vector/index.sqlite
```

Tables:

```sql
CREATE TABLE IF NOT EXISTS memory_vectors (
  id TEXT PRIMARY KEY,
  kind TEXT NOT NULL,
  path TEXT NOT NULL,
  content_hash TEXT NOT NULL,
  embedding_model TEXT NOT NULL,
  embedding_dim INTEGER NOT NULL,
  embedding BLOB NOT NULL,
  created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_memory_vectors_kind
ON memory_vectors(kind);

CREATE INDEX IF NOT EXISTS idx_memory_vectors_hash
ON memory_vectors(content_hash);
```

Kinds:

- `packet`
- `chunk`
- `branch`
- `spine`

Write `memory/vector/model_status.json` on startup:

```json
{
  "provider": "fastembed",
  "model": "fastembed-default",
  "compiled": true,
  "available": true,
  "dimension": 384,
  "last_checked_at": "..."
}
```

Embedding rules:

- every packet gets an embedding after packet file write;
- every Gold chunk gets an embedding after chunk write;
- every branch gets an embedding after branch write;
- spine gets an embedding after spine refresh;
- embedding failure never prevents packet or Gold write;
- embedding failure is recorded in run record and model status.

Mechanical similarity helpers:

```rust
pub fn nearest_neighbors(kind: &str, vector: &[f32], limit: usize)
    -> Result<Vec<VectorNeighbor>, String>;

pub fn near_duplicate_candidates(vector: &[f32])
    -> Result<Vec<VectorNeighbor>, String>;
```

Similarity thresholds:

- `>= 0.94`: near duplicate candidate;
- `>= 0.82`: branch/topic neighbor candidate;
- `< 0.82`: no neighbor candidate.

These thresholds do not delete evidence and do not write semantic labels. They
only select nearby items to show the model or route to the topic-branch proposal
step.

**Key Path Tracing**

```text
CanonicalPacket / Gold file
  -> FastEmbedProvider.embed(text)
  -> memory/vector/index.sqlite row
  -> nearest_neighbors for grouping hints
  -> run trace records vector facts
```

**Risk → Detection**

| Risk | Detection |
|---|---|
| FastEmbed not compiled into desktop binary | model_status compiled=false |
| embeddings are never written | vector verifier row count fails |
| vector failure blocks digestion | packet/chunk verifier passes with model_status available=false fixture |
| vector scores become semantic labels | static scan rejects forbidden fields and semantic words in vector row schema |

**Acceptance Evidence**

- `cargo test -p cozmio memory_runtime::vector`
- `verify_memory_vector_runtime.ps1` exit 0
- `cozmio.log` contains `[memory_vector] provider=fastembed compiled=true`

## RP-4: Model Prompt And Provider Path For Gold Memory Writing

**Current Truth**

- Plan 10 has no model call path in `memory_runtime`.
- `memory_curator` has a model loop, but Plan 11 needs a bounded Gold memory
  writer for packet-to-chunk, branch rewrite, and spine refresh.
- `model_call_coordinator.rs` supports Low priority background calls.

**Implementation Shape**

Add `memory_runtime::gold_writer`.

Public operations:

```rust
pub enum GoldWriteKind {
    PacketToChunk,
    BranchRewrite,
    SpineRefresh,
}

pub struct GoldWriteInput {
    pub kind: GoldWriteKind,
    pub previous_summary: Option<String>,
    pub evidence_markdown: String,
    pub source_refs: Vec<String>,
    pub target_tokens: u32,
    pub hard_reject_tokens: u32,
}

pub struct GoldWriteOutput {
    pub markdown: String,
    pub estimated_tokens: u32,
    pub source_refs_found: Vec<String>,
}
```

Use the same provider route as `memory_curator` through the existing model route
registry. The request source for model coordinator is:

```text
memory_runtime.gold_writer
priority=Low
allow_wait=false
```

Prompt contract:

- natural language Markdown output;
- use only supplied evidence and previous summary;
- preserve source refs;
- write concise future-use memory;
- mention uncertainty in prose;
- no JSON schema output;
- no fixed recap card;
- no workflow stage fields.

Rejected output rules:

- empty output -> reject;
- output above hard cap -> reject;
- no source refs for chunk/branch -> reject;
- contains legacy path refs in spine -> reject.

**Key Path Tracing**

```text
trigger
  -> GoldWriteInput
  -> model_call_coordinator Low permit
  -> provider /api/chat
  -> GoldWriteOutput validation
  -> chunk/branch/spine atomic write
```

**Risk → Detection**

| Risk | Detection |
|---|---|
| background memory call blocks user chat | coordinator trace shows Low allow_wait=false |
| output becomes schema/card format | static scan for forbidden protocol words |
| model output lacks provenance | source-ref verifier fails |
| oversized output is truncated into memory | oversize fixture expects rejected run |

**Acceptance Evidence**

- `cargo test -p cozmio memory_runtime::gold_writer`
- `verify_memory_gold_writer_contract.ps1` exit 0

## RP-5: Packet Buffer To Gold Chunk Digestion

**Current Truth**

- Packet buffers do not exist before RP-2.
- `chunk.rs` writes a chunk but does not call the model.
- No chain records link raw packet buffers to Gold chunks.

**Implementation Shape**

Add `memory_runtime::digestion`.

When `packet_buffer.estimated_tokens >= 3000`:

1. read the packet buffer;
2. load nearest vector neighbors for context hints;
3. build `GoldWriteInput { kind: PacketToChunk }`;
4. call `gold_writer`;
5. write chunk to `memory/chunks/YYYY-MM-DD/<ulid>.md`;
6. embed the chunk;
7. archive consumed buffer text under
   `memory/runs/digestion/YYYY-MM-DD/<run-id>.buffer.md`;
8. clear the live buffer only after chunk write and run record write succeed.

Chunk Markdown footer:

```text
---
sources:
- ...
packets:
- ...
generated_at: ...
---
```

The footer is mechanical provenance. The model-written body remains free-form
Markdown.

**Key Path Tracing**

```text
memory/packets/buffers/world-session.md
  -> trigger at 3000 estimated tokens
  -> model packet-to-chunk write
  -> memory/chunks/YYYY-MM-DD/<chunk-id>.md
  -> memory/vector/index.sqlite kind=chunk
  -> memory/runs/digestion/YYYY-MM-DD/<run-id>.json
```

**Risk → Detection**

| Risk | Detection |
|---|---|
| buffer lost after failed model call | crash test verifies buffer remains |
| chunk has no source refs | verifier fails |
| chunk exceeds hard cap | verifier fails |
| vector not written for chunk | vector row count fails |

**Acceptance Evidence**

- `cargo test -p cozmio memory_runtime::digestion`
- `verify_memory_compression_threshold.ps1` exit 0

## RP-6: Branch Routing And Branch Rewrite Chain

**Current Truth**

- `branches/` exists, but no automatic writer updates it.
- `tree_index.rs` indexes existing files only.
- No code reads old branch plus new chunks and rewrites the branch.

**Implementation Shape**

Add `memory_runtime::branch_compactor`.

Branch routing:

1. source branch is deterministic from packet source kind;
2. daily branch is deterministic from date;
3. topic branch is proposed from vector neighbors plus model-written chunk text.

Topic branch creation:

- vector neighbors provide candidate paths;
- if no candidate path has similarity >= 0.82, the model proposes a branch title
  from chunk text;
- code slugifies the model-written title;
- code does not choose semantic topic names.

Branch update:

- append a short chunk pointer to the branch candidate buffer;
- when branch candidate buffer or branch file reaches 3000 tokens, call
  `GoldWriteKind::BranchRewrite`;
- input contains old branch summary plus new chunk summaries and source refs;
- output replaces the branch file atomically and stays below 2200 tokens;
- old branch text is archived under `memory/runs/compaction`.

**Key Path Tracing**

```text
Gold chunk
  -> vector neighbors
  -> source branch update
  -> daily branch update
  -> topic branch candidate
  -> branch trigger at 3000 tokens
  -> model branch rewrite
  -> memory/branches/<kind>/<slug>.md
```

**Risk → Detection**

| Risk | Detection |
|---|---|
| code hard-codes topic semantics | static scan rejects forbidden names in branch routing |
| branch grows forever | branch threshold verifier fails |
| old branch lost after failed rewrite | archive verifier fails |
| source refs lost in rewrite | source-ref verifier fails |

**Acceptance Evidence**

- `cargo test -p cozmio memory_runtime::branch_compactor`
- `verify_branch_rewrite_chain.ps1` exit 0

## RP-7: Spine Refresh From Branch Summaries

**Current Truth**

- `spine.rs` builds initial spine from legacy evidence.
- The spine cap is too large for the new living-memory policy.
- Bootstrap refresh checks mtime and size, but no background branch-driven spine
  refresh exists.

**Implementation Shape**

Update `spine.rs`:

- use token limits from `budget`;
- remove byte-only target from write validation;
- add `build_spine_refresh_input(previous_spine, branch_summaries, tree_index)`;
- call `GoldWriteKind::SpineRefresh`;
- reject outputs above 1500 estimated tokens;
- reject legacy path refs;
- reject instructions that make raw `world/days/*.md` the primary memory
  entrance.

Refresh triggers:

- any branch rewritten;
- `spine.md` estimated tokens >= 1500;
- tree index changes from zero branches to one or more branches.

**Key Path Tracing**

```text
branch rewrite
  -> tree_index update
  -> spine refresh input
  -> model spine rewrite
  -> memory/spine.md
  -> vector row kind=spine
```

**Risk → Detection**

| Risk | Detection |
|---|---|
| spine remains legacy migration text | spine refresh verifier fails |
| spine directs model back to raw world | negative scan fails |
| spine exceeds cap | size verifier fails |
| vector row missing for spine | vector verifier fails |

**Acceptance Evidence**

- `cargo test -p cozmio memory_runtime::spine`
- `verify_spine_refresh_from_branches.ps1` exit 0

## RP-8: Tree Index Rewrite For Source, Topic, Daily, Chunk, Vector Facts

**Current Truth**

- `tree_index.rs` indexes branch/chunk files with mechanical facts.
- It does not include packet, vector, source/topic/daily categories, or
  threshold state.

**Implementation Shape**

Extend `tree_index.rs` with:

```rust
pub struct TreeNode {
    pub path: String,
    pub kind: String,
    pub estimated_tokens: u32,
    pub updated_at: String,
    pub source_ref_count: usize,
    pub packet_count: usize,
    pub chunk_count: usize,
    pub embedding_model: Option<String>,
    pub embedding_dim: Option<usize>,
    pub near_cap: bool,
}
```

Allowed `kind` values:

- `spine`
- `source_branch`
- `topic_branch`
- `daily_branch`
- `chunk`

`near_cap` is mechanical:

```text
estimated_tokens >= 80% of hard cap
```

It is not a semantic label.

Update index after every chunk, branch, and spine write.

**Key Path Tracing**

```text
chunk/branch/spine write
  -> tree_index::rebuild
  -> memory/tree_index.json
  -> context bundle branch index
```

**Risk → Detection**

| Risk | Detection |
|---|---|
| tree index missing new branch | roundtrip verifier fails |
| tree index contains semantic labels | static scan fails |
| context bundle cannot open listed paths | literal replay test fails |

**Acceptance Evidence**

- `cargo test -p cozmio memory_runtime::tree_index`
- `verify_memory_tree_roundtrip.ps1` exit 0

## RP-9: Automatic Background Scheduler

**Current Truth**

- `memory_runtime::bootstrap` is called at startup.
- `sleep_loop.rs` does not run automatically.
- Plan 10 M2 proves bootstrap is wired, not digestion.

**Implementation Shape**

Add `memory_runtime::scheduler`.

Public API:

```rust
pub fn start_world_digestion_runtime(app_handle: tauri::AppHandle, data_dir: PathBuf);
pub async fn run_one_cycle(data_dir: PathBuf, trigger: DigestionTrigger) -> DigestionRunRecord;
```

Triggers:

- startup after bootstrap;
- idle tick every 60 seconds;
- session end event from Recall;
- packet buffer over 3000 tokens;
- branch over 3000 tokens.

Concurrency:

- one digestion cycle at a time through a process-wide mutex;
- foreground user model calls preempt digestion through
  `ModelCallCoordinator`;
- Low priority background request uses `allow_wait=false`;
- skipped cycle writes `no_write_reason=model_busy`.

Wire in `main.rs` outside default-off feature gates.

**Key Path Tracing**

```text
main.rs startup
  -> memory_runtime::bootstrap
  -> memory_runtime::scheduler::start_world_digestion_runtime
  -> run_one_cycle
  -> packet/vector/gold/branch/spine/tree_index
```

**Risk → Detection**

| Risk | Detection |
|---|---|
| scheduler hidden behind feature flag | M2 grep fails |
| cycles overlap | scheduler unit test with lock fails |
| user chat blocked | coordinator trace shows Low skip on busy |
| no runtime artifact after restart | M3 verifier fails |

**Acceptance Evidence**

- `cargo test -p cozmio memory_runtime::scheduler`
- M2 grep command returns startup wiring
- M3 runtime files fresh after `cozmio.exe` launch

## RP-10: Verification Scripts And Bench Fixtures

**Current Truth**

- Existing verification scripts cover Plan 10 architecture and freshness.
- No script proves raw world is consumed into packet, chunk, branch, vector, and
  spine outputs.

**Implementation Shape**

Add scripts:

```text
verification/stage1/verify_world_digestion_pipeline.ps1
verification/stage1/verify_memory_vector_runtime.ps1
verification/stage1/verify_memory_size_contract.ps1
verification/stage1/verify_memory_compression_threshold.ps1
verification/stage1/verify_branch_rewrite_chain.ps1
verification/stage1/verify_spine_refresh_from_branches.ps1
verification/stage1/verify_memory_gold_writer_contract.ps1
```

Add fixture directory:

```text
verification/stage1/fixtures/world_digestion/
```

Fixtures:

- raw world session over 3000 tokens;
- repeated OCR-like lines for duplicate grouping;
- two related chunks for branch rewrite;
- stale branch over 3000 tokens;
- previous spine plus branch summaries.

Scripts must write:

```text
verification/stage1/world_digestion_report.json
```

Report fields:

- generated_at;
- packet_count;
- chunk_count;
- branch_count;
- vector_row_count;
- spine_estimated_tokens;
- oversized_model_visible_files;
- source_ref_failures;
- raw_bronze_modified;
- status.

**Key Path Tracing**

```text
fixtures
  -> run one digestion cycle
  -> inspect runtime files
  -> write world_digestion_report.json
  -> verification/last_result.json update
```

**Risk → Detection**

| Risk | Detection |
|---|---|
| verifier only checks file existence | report must include counts and token sizes |
| vectors exist but have zero rows | vector_row_count fails |
| Bronze fixture modified | raw_bronze_modified=true fails |
| no model-written Gold output | chunk_count/branch_count fails |

**Acceptance Evidence**

- every script exits 0 on passing fixture;
- `world_digestion_report.json` contains `status=pass`;
- `verification/last_result.json` records Plan 11 status.

## RP-11: Flywheel State Updates And Legacy Boundary

**Current Truth**

- `feature_list.json` current task points to Plan 10.
- `claude-progress.txt` current focus points to Plan 10.
- Plan 11 introduces a new runtime subsystem and changes memory limits.

**Implementation Shape**

Update:

- `feature_list.json`
- `claude-progress.txt`
- `verification/last_result.json`

Do not update `AGENTS.md` unless implementation changes project-wide rules
outside this plan's existing anchors.

Legacy boundary:

- keep `memory_compaction/*` read-only until Plan 11 M3 passes;
- keep `profile.md` and `context_spine.md` as evidence-only migration files;
- no hard delete in Plan 11;
- legacy quarantine remains Plan 10 verifier territory.

**Key Path Tracing**

```text
Plan 11 implementation
  -> verification report
  -> last_result.json
  -> feature_list.json status
  -> claude-progress.txt next handoff
```

**Risk → Detection**

| Risk | Detection |
|---|---|
| runtime changed but flywheel files still say Plan 10 | status verifier fails |
| implementation deletes legacy evidence | legacy quarantine verifier fails |
| AGENTS.md gets stale if rules change | reviewer checks touched cross-cutting anchors |

**Acceptance Evidence**

- `feature_list.json` has Plan 11 entry.
- `claude-progress.txt` has Plan 11 handoff.
- `verification/last_result.json` has Plan 11 result.

## Implementation Order

1. RP-1 budget and paths.
2. RP-3 vector runtime.
3. RP-2 packet buffers.
4. RP-4 gold writer.
5. RP-5 packet-to-chunk digestion.
6. RP-6 branch rewrite chain.
7. RP-7 spine refresh.
8. RP-8 tree index.
9. RP-9 scheduler.
10. RP-10 verification.
11. RP-11 flywheel updates.

RP-3 precedes RP-2 usage wiring because FastEmbed is a locked default runtime
resource in this plan.

## Not In This Plan

- graph database sidecar;
- GraphRAG community extraction;
- deleting legacy runtime directories;
- UI redesign of the memory page;
- training a model from traces;
- replacing Recall agent loop;
- external vector server;
- hidden semantic classifiers.

## A-F Self Review

A. Spec input complete:

- Read: `2026-06-01-world-digestion-pipeline-design.md`.
- Read: long-term memory redesign and runtime data contract specs.
- Success picture translated into command/file/log evidence.

B. Current Truth real:

- Current files inspected: `memory_runtime/mod.rs`, `sleep_loop.rs`, `paths.rs`,
  `chunk.rs`, `branch.rs`, `spine.rs`, `cozmio_memory/embed_provider.rs`,
  `cozmio_memory/embed_fastreembed.rs`, `cozmio_memory/search.rs`,
  `model_call_coordinator.rs`, `Cargo.toml`.

C. Data flow closed:

- Bronze source -> packet -> vector -> model chunk -> branch -> spine ->
  tree_index -> audit/report.

D. Risk mapped:

- Every RP has Risk -> Detection.
- M1/M2/M3 evidence included.
- Feature flag, schema-without-caller, semantic-threshold, dirty-worktree,
  and log-without-spawn risks are covered.

E. Mouth-word scan:

- Forbidden mouth words are absent from this plan.

F. Verification mechanical:

- Acceptance is commands, exit code, files, mtimes, log lines, row counts,
  token counts, and report JSON.
