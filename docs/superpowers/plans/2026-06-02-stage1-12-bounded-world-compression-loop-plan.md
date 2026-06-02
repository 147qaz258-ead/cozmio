# Stage 1 Plan 12: Bounded World Compression Flywheel Trigger Integration

Date: 2026-06-02

Tier: 2 locked plan

Spec inputs:

- `docs/superpowers/specs/2026-06-01-world-digestion-pipeline-design.md`
- `docs/superpowers/plans/2026-06-01-stage1-11-world-digestion-pipeline-plan.md`
- `docs/superpowers/specs/2026-06-01-long-term-memory-redesign.md`
- `docs/superpowers/specs/2026-05-31-agent-loop-methodology.md`

This plan makes Gold compression a normal memory flywheel path.

Plan 11 made the raw world scanner, packet buffers, vector runtime, and a first
world digestion scheduler exist. Runtime evidence proves that the scheduler
starts and packet buffers grow. It does not yet prove that oversized raw-world
buffers become bounded, model-written memory.

The project already has a memory model main loop:
`memory_curator::trigger_monitor`. Plan 12 must use that existing trigger
authority instead of inventing a separate semantic trigger system. The world
compression executor becomes one action path of the memory flywheel.

Plan 12 turns the user's intuitive compression model into a deterministic
runtime contract:

```text
raw evidence stays raw
  -> mechanical packet buffer grows
  -> code cuts a bounded slice
  -> model writes a small historical chunk
  -> branch history is rewritten from previous branch + new chunk
  -> spine is refreshed from branches
  -> Recall consumes spine / tree / branches by default
  -> raw evidence remains drilldown material only
```

The product principle is unchanged:

> Code builds physical structure. Models write meaning.

## Current Runtime Evidence

Evidence collected on 2026-06-02 from the user's runtime root
`C:\Users\29913\AppData\Local\cozmio`:

- `cozmio.log` contains
  `[memory_vector] provider=fastembed model=fastembed-default compiled=true available=true dimension=384`.
- `cozmio.log` contains `[world_digestion] starting runtime`.
- `cozmio.log` contains `[world_digestion] cycle_start trigger=startup`.
- `cozmio.log` contains `[world_digestion] packet_written count=1054`.
- `cozmio.log` contains
  `[world_digestion] buffer_ready kind=world-current tokens=47786`.
- `cozmio.log` does not contain a later `[world_digestion] chunk_written` line
  for that ready buffer.
- `memory/vector/model_status.json` exists and reports FastEmbed available.
- `memory/vector/index.sqlite` exists.
- `memory/packets/buffers/world-current.md` exists and is about 167 KB.
- `memory/packets/buffers/world-day.md` exists and is about 26 MB.
- `memory/packets/buffers/model-trace.md` exists and is about 6 KB.
- `memory/tree_index.json` is absent.
- `memory/chunks/` and `memory/branches/` have no fresh Gold memory proving
  the latest buffer crossed into model-written memory.

Current code facts:

- `cozmio/src-tauri/src/memory_runtime/budget.rs` defines
  `PACKET_TRIGGER_TOKENS = 3000` and
  `MODEL_INPUT_HARD_REJECT_TOKENS = 2500`.
- `cozmio/src-tauri/src/memory_runtime/scheduler.rs:180` logs
  `buffer_ready`.
- `cozmio/src-tauri/src/memory_runtime/scheduler.rs:213` builds chunk input
  from the full `buffer_content`.
- `cozmio/src-tauri/src/memory_runtime/scheduler.rs:218` calls the model for
  Gold writing.
- `cozmio/src-tauri/src/memory_runtime/scheduler.rs:255` logs `chunk_written`
  only after a valid Gold chunk exists.
- `cozmio/src-tauri/src/memory_runtime/packet.rs:148` can read an entire
  buffer, and `packet.rs:159` can clear an entire buffer.
- There is no cursor that consumes part of an oversized buffer while keeping
  the remaining evidence for later cycles.

Conclusion:

Plan 11 currently moves raw evidence into oversized packet buffers. The missing
runtime step is bounded model compression under the existing memory flywheel
trigger system. Feeding a 47,786-token buffer into a 2,500-token model input
contract cannot be the main path. Plan 12 adds bounded slice consumption,
rolling history rewrite, and trigger integration.

## Existing Trigger Authority

The existing automatic memory loop lives in:

- `cozmio/src-tauri/src/memory_curator/trigger_monitor.rs`
- `cozmio/src-tauri/src/memory_curator/schema.rs`
- startup wiring in `cozmio/src-tauri/src/main.rs`

Runtime wiring facts:

- `main.rs` starts `memory_curator::trigger_monitor::spawn_trigger_loop`.
- The loop ticks every `TRIGGER_TICK_SECS = 60` seconds.
- The loop has debounce `TRIGGER_DEBOUNCE_SECS = 300` seconds.
- The loop calls `check_triggers`.
- When a trigger fires, it calls `reactor::run_curator_once`.

Current trigger priority in `check_triggers`:

1. `Bootstrap`
   - all six legacy memory dirs have no Markdown files;
   - curator ledger has no prior run.
2. `HighPriorityFeedback`
   - unconsumed Recall trace contains explicit `thumbs_down` or `follow_up`;
   - fires without idle gating.
3. `NightlySchedule`
   - local hour equals configured nightly hour;
   - default hour is `03:00`;
   - fires once per day.
4. `IdleReflection`
   - user idle time is at least `IDLE_DEEP_SECS = 3600`;
   - pending `fact_stream` rows or `screen_memory` frames exist.
5. `WorldProjection`
   - user idle time is at least `IDLE_TRIGGER_SECS = 600`;
   - new world projection events are at least `WORLD_EVENTS_THRESHOLD = 100`;
   - code comments call this the primary trigger for memory compression.
6. `MemoryFileOversized`
   - user idle time is at least `IDLE_THRESHOLD_SECS = 1800`;
   - a Markdown memory file exceeds `TRIGGER_MEMORY_FILE_TOKEN_THRESHOLD = 8000`
     estimated tokens;
   - legacy fallback only.

Legacy trace-token triggers are deliberately disabled in `check_triggers`. The
world projection is the primary source for the memory compression flywheel.

## Trigger Design For Gold Compression

Gold compression must be invoked by mechanical triggers only. The trigger says
"there is enough evidence or enough time pressure to run a memory job." It does
not say what the evidence means.

Allowed trigger facts:

- idle seconds;
- number of new world projection events;
- packet buffer estimated tokens;
- branch estimated tokens;
- spine estimated tokens;
- file mtime;
- explicit user feedback event;
- scheduled local hour;
- model slot availability;
- previous cursor position.

Forbidden trigger inputs:

- semantic labels inferred by code;
- code-decided work phase;
- code-decided user goal;
- vector score as meaning;
- raw OCR text category decisions;
- model output keyword parsing to choose a code path.

Locked trigger mapping:

| Existing trigger | Gold compression action |
|---|---|
| `WorldProjection` | Run bounded slice compression for world packet buffers. |
| `IdleReflection` | Run bounded slice compression first, then allow curator reflection over fresh Gold memory. |
| `NightlySchedule` | Drain bounded slices within a fixed background budget, rewrite branches near cap, refresh spine. |
| `HighPriorityFeedback` | Run curator feedback path first; then enqueue Gold refresh for affected memory entrance. |
| `MemoryFileOversized` | Rewrite oversized Gold branch or spine with bounded model input. |
| `Bootstrap` | Create directories and minimal spine; no heavy semantic compression. |

The independent `memory_runtime::scheduler` remains as a low-level executor
during transition. Its final role is execution, not trigger authority. Trigger
authority belongs to `memory_curator::trigger_monitor` so the project has one
memory flywheel clock.

## Product Type

Agent system.

Reason: this plan changes a background model loop, memory file lifecycle, model
input size policy, tree index refresh, Recall default context, and verification.

## Locked Design Decisions

1. Raw world files are never the default memory context.
2. Packet buffers are Silver evidence queues, not model-visible memory.
3. The model only receives bounded slices plus explicit source references.
4. Code never writes durable semantic prose into chunks, branches, or spine.
5. The 3000-token threshold is a trigger.
6. The target size after a model write is smaller than the trigger.
7. Oversized buffers are consumed incrementally by cursor, not by clearing the
   whole file after one attempt.
8. Branch files are the user's intuitive "history file" layer.
9. Branch rewrites receive previous branch text plus new chunks and source refs.
10. Spine is the single hot entrance for Recall.
11. Tree index is the navigation map for shallow-to-deep memory.
12. Vectors are kept as mechanical proximity support. They do not write memory.
13. Every Gold memory line must be traceable to source refs or inherited from a
    prior Gold file that itself has refs.
14. Failed model calls advance no cursor and write a run record.
15. Runtime completion requires M1, M2, and M3 evidence.
16. `memory_curator::trigger_monitor` is the trigger authority for automatic
    memory work.
17. `memory_runtime` provides compression execution primitives.
18. The startup digestion scheduler cannot become a second semantic memory
    authority.

## Runtime Shape

Canonical paths under `%LOCALAPPDATA%\cozmio\memory`:

```text
spine.md
tree_index.json
packets/
  buffers/
    world-current.md
    world-day.md
    world-session.md
    model-trace.md
  cursors/
    world-current.json
    world-day.json
    world-session.json
    model-trace.json
chunks/
  YYYY-MM-DD/
branches/
  source/
  topic/
  daily/
runs/
  digestion/
  compaction/
vector/
  index.sqlite
  model_status.json
```

`packets/buffers/*` may grow large. They are not consumed by Recall. The
consumer cursor decides which byte range or line range has been compacted into
Gold memory.

## Compression Levels

```text
L0 Bronze evidence
  world/current.md, world/days/*.md, world/sessions/*.md, traces/*.jsonl
  append-only, not default model memory

L1 Silver packet buffer
  mechanical queue grouped by source kind
  may be large
  no semantic summary

L2 Gold chunk
  model-written summary of one bounded slice
  target 800-1200 tokens
  hard reject 1500 tokens
  contains source refs

L3 Gold branch
  model-written rolling history for a source, day, or topic
  target 1200-1800 tokens
  hard reject 2200 tokens
  rewritten from previous branch + new chunks

L4 Memory spine
  hot entrance
  target 800-1200 tokens
  hard reject 1500 tokens
  names available branches and recent durable context

L5 Drilldown
  source ref -> packet -> Bronze file path and range
```

Shallow-to-deep contract:

```text
Recall sees spine
  -> opens tree_index
  -> opens one branch
  -> opens one chunk
  -> uses source ref to read raw evidence only when verification requires it
```

## Size Policy

Token estimate v1 remains:

```text
estimated_tokens = ceil(chars / 3.5)
```

Limits:

| Object | Trigger | Model input target | Output target | Hard reject |
|---|---:|---:|---:|---:|
| packet buffer | 3000 | n/a | n/a | no hard file cap |
| compression slice | n/a | 1800-2200 | n/a | 2500 |
| Gold chunk | 3000 | n/a | 800-1200 | 1500 |
| source branch | 3000 | 1800-2200 | 1200-1800 | 2200 |
| topic branch | 3000 | 1800-2200 | 1200-1800 | 2200 |
| daily branch | 3000 | 1800-2200 | 1200-1800 | 2200 |
| spine.md | 1500 | 1800-2200 | 800-1200 | 1500 |

The implementation must never pass a full packet buffer to the model. It must
cut a slice below the model input hard reject limit before building the prompt.

## Model Prompt Contract

The prompt must ask for natural Markdown, not JSON, not card fields, not a fixed
semantic form.

Required prompt content:

- source kind;
- source refs;
- time range when available;
- bounded evidence slice;
- prior branch text only during branch rewrite;
- instruction to write a compact historical memory in natural language;
- instruction to keep source refs attached to claims;
- instruction to preserve uncertainty in ordinary prose when evidence is thin;
- instruction that raw evidence remains available by source refs.

Forbidden prompt content:

- fixed semantic labels;
- card names;
- page anchors;
- schema fields that decide expression;
- instructions that force the model to invent memory when evidence is thin.

The validator may enforce only mechanical properties:

- non-empty output;
- estimated token cap;
- at least one source ref when the input had source refs;
- no references to legacy default memory entrances;
- file write succeeded;
- trace/run record written.

## Acceptance Evidence

### Gold compression closes from existing oversized buffers

- Command:
  `powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_bounded_world_compression_loop.ps1`
- Expected: exit code 0.
- File evidence:
  - `%LOCALAPPDATA%\cozmio\memory\packets\cursors\world-current.json` exists.
  - `%LOCALAPPDATA%\cozmio\memory\chunks\YYYY-MM-DD\*.md` exists.
  - `%LOCALAPPDATA%\cozmio\memory\branches\source\*.md` exists.
  - `%LOCALAPPDATA%\cozmio\memory\tree_index.json` exists.
  - `%LOCALAPPDATA%\cozmio\memory\runs\digestion\YYYY-MM-DD\*.json` exists.
- Size evidence:
  - every new chunk is `<= 1500` estimated tokens;
  - every rewritten branch is `<= 2200` estimated tokens;
  - `spine.md` is `<= 1500` estimated tokens.
- Log evidence:
  - `cozmio.log` contains `[world_compression] slice_ready`.
  - `cozmio.log` contains `[world_compression] chunk_written`.
  - `cozmio.log` contains `[world_compression] branch_rewritten`.
  - `cozmio.log` contains `[world_compression] tree_index_written`.
  - `cozmio.log` contains `[world_compression] buffer_cursor_advanced`.

### Existing memory trigger loop owns compression wakeups

- Command:
  `powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_memory_flywheel_trigger_integration.ps1`
- Expected: exit code 0.
- Code evidence:
  - `memory_curator::trigger_monitor::check_triggers` has a path that maps
    `WorldProjection` to bounded world compression execution.
  - `memory_runtime::scheduler` does not independently decide semantic memory
    work from model output.
  - `main.rs` starts one trigger authority for memory jobs.
- Runtime evidence:
  - `cozmio.log` contains `[memory_curator] trigger fired: WorldProjection`.
  - the same run writes `[world_compression] slice_ready`.
  - the same run writes `[world_compression] chunk_written`.
  - the run record contains the trigger reason and mechanical counts.

### Oversized buffer is not passed to the model

- Command:
  `cargo test -p cozmio memory_runtime::compression_slice`
- Fixture: a buffer with 50,000 estimated tokens.
- Expected:
  - selected slice is `<= 2500` estimated tokens;
  - cursor start and end are recorded;
  - source refs in the selected range are preserved;
  - remaining buffer content stays available for later cycles.

### Branch history is rolling model memory

- Command:
  `cargo test -p cozmio memory_runtime::branch_compactor::rolling_history`
- Fixture: previous branch text plus two fresh chunks.
- Expected:
  - model input contains previous branch text and the two chunks;
  - rewritten branch contains source refs from previous branch and fresh chunks;
  - rewritten branch is smaller than trigger threshold;
  - old branch is archived under `memory/runs/compaction/...`.

### Recall consumes Gold entrance first

- Command:
  `powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_recall_gold_memory_entrance.ps1`
- Expected:
  - `verification/stage1/context_view.md` contains `memory/spine.md`;
  - `verification/stage1/context_view.md` contains `memory/tree_index.json` when
    the file exists;
  - `verification/stage1/context_view.md` does not list `memory/profile.md` or
    `memory/skills/*.md` as default memory entrances;
  - a Recall trace for "你还记得我们之前看过什么" reads spine, tree, branch, or
    chunk before raw world evidence.

### Drilldown remains possible

- Command:
  `cargo test -p cozmio memory_runtime::source_ref_roundtrip`
- Expected:
  - every source ref in a chunk maps to packet metadata;
  - packet metadata maps to source path and byte or line range;
  - `read_evidence` can open the mapped evidence;
  - raw evidence file content is unchanged by compression.

### Runtime mainline proof

- M1:
  - master contains the commit for Plan 12.
- M2:
  - `main.rs` starts memory bootstrap and world compression runtime without a
    feature gate.
- M3:
  - after restarting `cozmio.exe`, fresh files exist under chunks, branches,
    cursors, runs, and tree index;
  - fresh logs contain the five `[world_compression] ...` lines listed above.

## RP-1: Add Compression Slice Cursor

**Current Truth**

- `packet.rs:148` reads a full buffer file.
- `packet.rs:159` clears a full buffer file.
- Runtime `world-current.md` buffer is about 167 KB.
- Runtime `world-day.md` buffer is about 26 MB.
- There is no per-buffer consumption cursor.

**Implementation Shape**

Add `memory_runtime/compression_slice.rs`.

Core types:

```rust
pub struct BufferCursor {
    pub source_kind: String,
    pub buffer_path: PathBuf,
    pub next_byte_offset: u64,
    pub last_consumed_at: Option<DateTime<Utc>>,
}

pub struct CompressionSlice {
    pub source_kind: String,
    pub buffer_path: PathBuf,
    pub start_byte_offset: u64,
    pub end_byte_offset: u64,
    pub estimated_tokens: u32,
    pub body: String,
    pub source_refs: Vec<String>,
}
```

Required functions:

```rust
pub fn cursor_path(paths: &MemoryRuntimePaths, source_kind: &str) -> PathBuf;
pub fn load_cursor(paths: &MemoryRuntimePaths, source_kind: &str) -> Result<BufferCursor, String>;
pub fn save_cursor(paths: &MemoryRuntimePaths, cursor: &BufferCursor) -> Result<(), String>;
pub fn select_next_slice(
    paths: &MemoryRuntimePaths,
    source_kind: &str,
    max_tokens: u32,
) -> Result<Option<CompressionSlice>, String>;
pub fn advance_cursor_after_success(
    paths: &MemoryRuntimePaths,
    slice: &CompressionSlice,
) -> Result<(), String>;
```

Selection rules:

- read from `next_byte_offset`;
- end on a UTF-8 boundary;
- prefer line boundaries;
- include whole source-ref footer lines that belong to the selected evidence;
- cap at `MODEL_INPUT_HARD_REJECT_TOKENS`;
- return `None` when no unread bytes remain;
- do not mutate cursor until a Gold chunk write succeeds.

**Key Path Tracing**

```text
buffer file
  -> load cursor
  -> select bounded slice
  -> model write succeeds
  -> advance cursor
  -> later cycle resumes at next byte
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Cursor advances after failed model call | run record has failure and cursor mtime unchanged |
| Slice cuts UTF-8 text | unit test with Chinese text and emojis passes |
| Slice exceeds model input cap | unit test with 50,000-token fixture passes |
| Source refs disappear | source ref roundtrip test passes |

**Acceptance Evidence**

- [ ] `cargo test -p cozmio memory_runtime::compression_slice` exits 0.
- [ ] Runtime cursor file exists after first successful compression.
- [ ] Unit-test fixtures use neutral Unicode sentinel text, not human activity
  descriptions or domain narratives.

## RP-2: Rewrite Scheduler To Consume One Bounded Slice Per Cycle

**Current Truth**

- `scheduler.rs:173` reads full buffer content.
- `scheduler.rs:213` builds chunk input from full buffer content.
- Runtime log proves `buffer_ready kind=world-current tokens=47786`.
- No matching runtime `chunk_written` proof exists.

**Implementation Shape**

Change scheduler from full-buffer digestion to bounded-slice digestion.

Required behavior:

- choose one ready source kind per cycle;
- call `select_next_slice(..., MODEL_INPUT_HARD_REJECT_TOKENS)`;
- build Gold prompt from the slice body, not the full buffer;
- validate model output;
- write chunk;
- embed chunk when vector provider is available;
- update source branch;
- rebuild tree index;
- refresh spine when branch index changed or spine crossed trigger;
- advance cursor only after all required writes complete;
- write a run record for success or failure.

Log names:

```text
[world_compression] slice_ready
[world_compression] chunk_written
[world_compression] branch_rewritten
[world_compression] tree_index_written
[world_compression] spine_refreshed
[world_compression] buffer_cursor_advanced
[world_compression] model_busy
[world_compression] output_rejected
```

**Key Path Tracing**

```text
idle/startup tick
  -> packet scan
  -> source kind ready
  -> select slice
  -> call model
  -> write chunk
  -> rewrite branch
  -> write tree_index
  -> refresh spine
  -> advance cursor
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Full buffer still reaches model prompt | verification script scans latest run prompt token count |
| Model busy causes data loss | cursor does not advance and run record records skip |
| Tree index stays missing | verification script requires fresh tree_index mtime |
| Branch missing after chunk | verification script requires source branch path from tree_index |

**Acceptance Evidence**

- [ ] `cargo check -p cozmio --lib` exits 0.
- [ ] `cargo check -p cozmio --bin cozmio` exits 0.
- [ ] `verify_bounded_world_compression_loop.ps1` exits 0.

## RP-2A: Route Existing Curator Triggers Into Compression

**Current Truth**

- `memory_curator::trigger_monitor` is the existing memory model loop.
- `check_triggers` already defines `WorldProjection` as the primary memory
  compression trigger.
- `memory_runtime::scheduler` currently has its own startup and idle tick.
- Two independent memory clocks make runtime diagnosis harder.

**Implementation Shape**

Add a small bridge from curator trigger execution into memory runtime:

```rust
pub async fn run_world_compression_for_trigger(
    data_dir: PathBuf,
    reason: &TriggerReason,
) -> Result<WorldCompressionRunRecord, String>
```

Bridge rules:

- `WorldProjection` calls bounded slice compression.
- `IdleReflection` calls bounded slice compression before curator reflection.
- `NightlySchedule` calls bounded slice compression with a larger cycle budget.
- `MemoryFileOversized` calls branch or spine rewrite by path.
- `HighPriorityFeedback` preserves the existing feedback path, then refreshes
  Gold memory entrance after user-confirmed or feedback-derived memory changes.
- `Bootstrap` does not call heavy compression.

The bridge passes only mechanical facts into compression:

- trigger variant;
- idle seconds;
- new event count;
- source paths;
- token estimates;
- cursor positions.

**Key Path Tracing**

```text
trigger_monitor tick
  -> check_triggers returns WorldProjection
  -> run_curator_once receives reason
  -> world compression bridge runs bounded slice executor
  -> chunk / branch / tree / spine written
  -> ledger records trigger reason and written paths
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| A second clock keeps writing memory separately | trigger integration verification scans startup wiring and log areas |
| Trigger carries semantic labels | Gate-0 and forbidden-field scan pass |
| Bootstrap starts heavy compression | test asserts Bootstrap creates minimal runtime only |
| IdleReflection skips fresh Gold memory | integration test expects compression before reflection |

**Acceptance Evidence**

- [ ] `cargo test -p cozmio memory_curator::trigger_monitor` exits 0.
- [ ] `verify_memory_flywheel_trigger_integration.ps1` exits 0.

## RP-3: Make Branches The Rolling History Layer

**Current Truth**

- Plan 11 branch code can route chunk pointers.
- Runtime does not yet prove source, daily, or topic branch rewrites.
- User's desired "history file" maps to branch summaries, not raw packet
  buffers.

**Implementation Shape**

Use branch files as rolling model-written histories.

For each new chunk:

1. update source branch for the source kind;
2. update daily branch for the date;
3. update topic branch only when vector proximity or prior branch names provide
   a mechanical candidate set; model names prose inside the branch text.

Branch rewrite input:

```text
previous branch text
fresh chunk text
source refs from both
size target
```

Branch rewrite output:

```text
# <natural title>

<compact historical prose written by model>

## Source refs
- ...
```

The heading is natural text written by the model. Code treats it as display text
only.

**Key Path Tracing**

```text
chunk
  -> route to source branch
  -> branch rewrite input
  -> model branch output
  -> validate size and source refs
  -> atomic branch write
  -> archive previous branch
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Branch becomes a pointer list only | test fixture verifies branch body contains model text before source refs |
| Branch grows beyond cap | branch validator rejects output and keeps previous branch |
| Branch loses source refs | source ref roundtrip test fails |

**Acceptance Evidence**

- [ ] `cargo test -p cozmio memory_runtime::branch_compactor` exits 0.
- [ ] `verify_branch_rewrite_chain.ps1` exits 0.

## RP-4: Rebuild Tree Index As The Shallow-To-Deep Map

**Current Truth**

- `memory/tree_index.json` is absent in current runtime.
- Recall cannot navigate from spine to branches without a fresh index.

**Implementation Shape**

Write `tree_index.json` on every successful chunk or branch update.

Required index facts:

- branch path;
- branch kind;
- estimated tokens;
- source refs count;
- chunk paths referenced by branch;
- newest source timestamp when available;
- vector provider/model/dimension when embedding exists;
- no semantic label generated by code.

The index is a map, not a memory writer.

**Key Path Tracing**

```text
branch write
  -> scan branches/chunks/vector rows
  -> build tree index
  -> atomic write tree_index.json
  -> Recall context bundle injects path and compact index summary
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Index missing after chunk | verification requires fresh file |
| Index invents semantic classification | Gate-0 and forbidden-field scan pass |
| Index points to missing files | model-visible literal replay test passes |

**Acceptance Evidence**

- [ ] `cargo test -p cozmio memory_runtime::tree_index` exits 0.
- [ ] `verify_recall_gold_memory_entrance.ps1` exits 0.

## RP-5: Refresh Spine From Branches Only

**Current Truth**

- Runtime `spine.md` previously contained legacy directions pointing to raw
  world paths and `profile.md`.
- Current code now filters some legacy evidence, but runtime proof requires a
  fresh spine after Gold branches exist.

**Implementation Shape**

Refresh `spine.md` from:

- previous spine text;
- branch index summary;
- newest branch summaries within model input budget.

Do not include packet buffers or raw world files as primary memory entrances.

The spine may mention raw evidence tools only as drilldown tools after Gold
memory has been checked.

**Key Path Tracing**

```text
branch rewrite complete
  -> build spine refresh input
  -> model rewrites spine
  -> validate size and source refs or branch paths
  -> atomic spine write
  -> Recall context bundle reads spine next turn
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Spine points back to raw world first | verification scans context view and spine text |
| Spine grows unbounded | spine validator rejects output above cap |
| Spine refresh blocks chat | scheduler uses Low priority and skips when foreground model owns slot |

**Acceptance Evidence**

- [ ] `verify_spine_refresh_from_branches.ps1` exits 0.
- [ ] Latest Recall context view shows spine and branch index as hot entrance.

## RP-6: Add Compression Run Records

**Current Truth**

- Existing traces show model and tool events.
- For compression, the missing diagnosis is whether the run selected a bounded
  slice, called the model, rejected output, wrote chunk, rewrote branch, or
  advanced cursor.

**Implementation Shape**

Every compression cycle writes one JSON run record under:

```text
memory/runs/digestion/YYYY-MM-DD/<run-id>.json
```

Mechanical facts:

- run id;
- trigger;
- source kind;
- buffer path;
- cursor start and end;
- input estimated tokens;
- output estimated tokens;
- model route facts;
- result status;
- written chunk path;
- written branch paths;
- tree index path;
- spine path when refreshed;
- error layer and message when failed.

No model-written prose is duplicated into the run record.

**Key Path Tracing**

```text
cycle start
  -> run record opened in memory
  -> each mechanical step appends facts
  -> final record atomic write
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Failure is invisible | verification requires run record for failed fixture |
| Run record leaks raw evidence | scan limits record size and prohibits slice body |
| Status says success without files | verification checks all written paths exist |

**Acceptance Evidence**

- [ ] `cargo test -p cozmio memory_runtime::digestion_run_records` exits 0.
- [ ] `verify_bounded_world_compression_loop.ps1` finds a fresh run record.

## RP-7: Keep Vectors As Proximity Support

**Current Truth**

- Runtime FastEmbed status is available.
- Vector index exists.
- The compression loop cannot depend on vector availability to create Gold
  memory.

**Implementation Shape**

For every written chunk and branch:

- attempt embedding via FastEmbed;
- store embedding row with path, kind, model, dimension, and source refs count;
- continue when embedding fails;
- write provider status facts.

Allowed vector effects:

- near-duplicate detection before selecting adjacent slices;
- candidate branch proximity;
- tree index proximity metadata.

Forbidden vector effects:

- writing memory prose;
- discarding evidence;
- deciding what an event means.

**Key Path Tracing**

```text
Gold file write
  -> embed attempt
  -> vector row written or status records unavailable
  -> tree index includes mechanical vector facts
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Missing vector blocks compression | fixture disables provider and still writes chunk |
| Fake vector enters runtime | model_status and row dimensions verify provider facts |
| Vector score becomes memory text | forbidden scan and prompt scan pass |

**Acceptance Evidence**

- [ ] `verify_memory_vector_runtime.ps1` exits 0.
- [ ] Compression fixture passes with vector unavailable.

## RP-8: Verification Scripts And Gate-0

**Current Truth**

- Plan 11 verification scripts were deferred.
- Current runtime has packet buffers but no Gold closure proof.

**Implementation Shape**

Add scripts:

```text
verification/stage1/verify_bounded_world_compression_loop.ps1
verification/stage1/verify_recall_gold_memory_entrance.ps1
verification/stage1/verify_branch_rewrite_chain.ps1
verification/stage1/verify_spine_refresh_from_branches.ps1
verification/stage1/verify_memory_vector_runtime.ps1
```

Each script prints:

- checked paths;
- mtimes;
- estimated tokens;
- missing evidence;
- exact next file to inspect.

Run Gate-0:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File verification/scan_stage1_no_field_protocols.ps1
```

**Key Path Tracing**

```text
implementation
  -> unit tests
  -> verification scripts
  -> last_result.json update
  -> feature_list.json update
  -> claude-progress.txt handoff
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Static pass hides runtime miss | scripts require fresh runtime mtimes |
| Old field protocol returns | Gate-0 exits non-zero |
| Context entrance regresses | recall gold entrance script fails |

**Acceptance Evidence**

- [ ] All new scripts exit 0 after restart.
- [ ] Gate-0 exits 0.
- [ ] `verification/last_result.json` records Plan 12 status and M1/M2/M3.

## Implementation Order

1. RP-1 compression slice cursor.
2. RP-2 scheduler bounded-slice rewrite.
3. RP-2A route existing curator triggers into compression.
4. RP-3 branch rolling history rewrite.
5. RP-4 tree index rebuild.
6. RP-5 spine refresh from branches.
7. RP-6 run records.
8. RP-7 vector proximity support.
9. RP-8 verification scripts and flywheel files.

RP-1 and RP-6 can be implemented in parallel. RP-2A can be implemented after
RP-2 exposes a bounded compression executor. RP-3 and RP-4 can be implemented
in parallel after RP-2 exposes chunk paths. RP-5 depends on RP-3 and RP-4.
RP-8 starts with fixture scaffolding at the beginning and finishes after all
runtime paths exist.

## Non-Goals

- No UI redesign.
- No new Recall tool family.
- No raw-world deletion.
- No graph database.
- No card protocol.
- No model output JSON schema for memory prose.
- No replacement of Recall ReAct loop.
- No dependency on cloud models for the compression baseline.

## A-F Self Review

**A. Spec Input Complete**

- [x] Read world digestion design spec.
- [x] Read Plan 11.
- [x] Preserved the design rule: code builds physical structure, model writes
  meaning.

**B. Current Truth Real**

- [x] Used runtime log evidence from `cozmio.log`.
- [x] Used runtime file evidence from `%LOCALAPPDATA%\cozmio\memory`.
- [x] Used code locations in `budget.rs`, `scheduler.rs`, `packet.rs`, and
  `digestion.rs`.

**C. Data Flow Closed**

- [x] Raw evidence flows to bounded slice.
- [x] Bounded slice flows to Gold chunk.
- [x] Chunk flows to branch.
- [x] Branch flows to tree index and spine.
- [x] Recall consumes Gold entrance.
- [x] Source refs drill back to raw evidence.

**D. Semantics Boundary Preserved**

- [x] Code enforces size, cursor, path, source ref, and trace facts only.
- [x] Model writes chunk, branch, and spine prose.
- [x] Vectors provide proximity only.

**E. Verification Mechanical**

- [x] Acceptance evidence uses commands, exit codes, mtimes, logs, and token
  caps.
- [x] M1/M2/M3 included.
- [x] Model-visible literal replay included.

**F. Pickup Ready**

- [x] Each RP has current truth, implementation shape, data flow, risk
  detection, and acceptance evidence.
- [x] Parallelizable tasks are named.
- [x] Non-goals are explicit.
