# Stage 1 Plan 18: OCR Runtime Recovery And Screen-Memory Raw World

## Status

- State: `decision_complete_ready_for_execution`
- Date: 2026-06-04
- Scope: OCR production runtime, real-screen OCR evaluation, `screen_memory.db` as the raw-world source, thin world projection, packet source selection, raw-world vector indexing, and Recall world discoverability.

## Correction From Previous Draft

The previous draft was wrong because it proposed a new markdown slice tree under the world projection root. That duplicates the raw world in a second file system.

The real raw-world source is already:

```text
screen_memory.db
  FrameFact    -> frame_id, video_path, offset_ms, segment_id, ts_ms
  OcrHitFact   -> frame_id, OCR text, bbox coordinates, confidence
  SegmentFact  -> continuous activity spans
```

So this plan does not add a new raw-world file tree. It keeps `screen_memory.db` as Bronze and makes `world/` a thin, bounded, model-discoverable projection over that database.

## Product Principle

Cozmio does not compress the world by choosing meaning for the model.

Code provides physical facts:

- time
- source
- path
- frame id
- segment id
- window title
- process
- OCR text
- bbox
- byte count
- hash
- runtime status

The model decides what those facts mean.

## Input Evidence

- PaddleOCR 3.5.0 production import currently fails through `paddlex -> modelscope -> torch -> shm.dll`.
- `bench_current_cpu.json` records:
  - `backend_usable=false`
  - `paddleocr_import_ok=false`
  - `ocr_init_ok=false`
  - `failed_stage=import_paddleocr`
  - `error=OSError: [WinError 127] ... shm.dll`
- Runtime capture probe records:
  - `frames_failed=90`
  - `frames_done=0`
  - `ocr_text=0`
- Existing OCR retention evaluation uses clean generated fixtures, not real desktop screenshots.
- Current world projection writes full payloads into:
  - `world/current.md`
  - `world/days/<YYYY-MM-DD>.md`
- Existing vector infrastructure is downstream of Gold chunks. When Gold chunks are absent, vector does not help raw screen-memory facts.

## Current Truth

### Screen Memory

- `screen_memory/capture/ocr_runner.rs` runs a long-lived `paddle_ocr_daemon.py`.
- `screen_memory.db` stores frames, OCR hits, window-linked segments, and related facts.
- OCR failure must not block frame capture.
- The current field report shows production OCR can be completely unavailable.

### World Projection

- `world_projector/runner.rs` runs at 1 Hz.
- It reads `fact_stream` and `screen_memory`.
- It writes `world/current.md` every tick.
- It writes `world/days/<today>.md` every tick.
- `world_projector/project.rs` currently renders full OCR blocks into markdown.

### Memory Runtime

- `memory_runtime/packet.rs` scans markdown projections:
  1. `world/sessions/*.md`
  2. `world/days/*.md`
  3. `traces/model_runs/*.jsonl`
  4. `world/current.md`
- This makes projection files act like raw source files, which is the wrong boundary.
- `screen_memory.db` should be the source. `world/` should be an entrance.

## Success Picture

1. Broken OCR dependency chains are detected before they create fake work. Capture continues, OCR state is explicit.
2. Real-screen OCR is evaluated through the production OCR path, not only synthetic fixtures.
3. Every OCR result has time, frame id, segment id, bbox, process/window context, and database provenance.
4. `world/current.md` and `world/days/<date>.md` become bounded indexes over `screen_memory.db` refs. They do not duplicate full OCR payloads.
5. Memory packet scanning reads bounded screen-memory ranges through reader APIs, not giant world markdown files.
6. Raw-world vector indexing embeds bounded screen-memory ranges before Gold chunks exist.
7. Recall can answer "你知道我之前和 Codex 聊过什么吗" by reading world indexes and then following `screen_memory` refs, with source-grounded output.

## Non-Goals

- Do not add a new world markdown slice tree.
- Do not add new semantic memory files.
- Do not generate skills.
- Do not add a semantic ranking system.
- Do not delete Bronze data.
- Do not make vectors decide what matters.
- Do not make chat the product center. Chat remains a verification surface.

## Runtime Contract

Keep the existing runtime roots:

```text
screen_memory/
  screen_memory.db          # true Bronze source

world/
  current.md                # bounded index over recent screen_memory refs
  days/
    2026-06-04.md           # bounded day index over screen_memory refs
  sessions/
    <session-id>.jsonl
    <session-id>.md
  projector_health.json
```

`world/current.md` shape:

```text
# Current World Index

generated_at: <RFC3339>
source_screen_memory_db: screen_memory/screen_memory.db
window: last 30 minutes

- 13:20:00 frame_id=... segment_id=... process=... window_title=... ocr_chars=... db_ref=screen_memory:frame:<frame_id>
- 13:20:10 frame_id=... segment_id=... process=... window_title=... ocr_chars=... db_ref=screen_memory:frame:<frame_id>
```

`current.md` is a rolling index:

- Time range: last 30 minutes only.
- Granularity: minute or frame refs, bounded by file budget.
- File budget: 64 KB hard cap.
- If the window has more facts than fit, keep mechanical range refs and counts, not full OCR text.

`world/days/<date>.md` shape:

```text
# World Day Index 2026-06-04

generated_at: <RFC3339>
source_screen_memory_db: screen_memory/screen_memory.db

## 00:00-00:59
- range=00:00:00-00:59:59 frames=... segments=... ocr_chars=... first_frame_id=... last_frame_id=... db_ref=screen_memory:range:<start_ms>:<end_ms>

## 01:00-01:59
- range=01:00:00-01:59:59 frames=... segments=... ocr_chars=... first_frame_id=... last_frame_id=... db_ref=screen_memory:range:<start_ms>:<end_ms>
```

`days/<date>.md` is an hourly directory index:

- Time range: one local calendar day.
- Granularity: 24 hourly range refs.
- File budget: 64 KB target, 256 KB hard cap.
- It must not list every frame when an hourly range ref can point back to the DB.
- It must not contain full OCR fenced blocks.

Full OCR text remains in `screen_memory.db`.

This keeps the world discoverable without creating another unbounded raw-world file system.

## Acceptance Evidence

### Static Evidence

```powershell
cd D:\C_Projects\Agent\cozmio\cozmio
cargo check -p cozmio --lib
cargo check -p cozmio --bin cozmio
```

Expected: both exit 0.

```powershell
cd D:\C_Projects\Agent\cozmio
powershell -NoProfile -ExecutionPolicy Bypass -File verification/scan_stage1_no_field_protocols.ps1
```

Expected: exit 0.

### New Verification Scripts

Add:

```text
verification/stage1/verify_ocr_runtime_dependency_matrix.ps1
verification/stage1/verify_real_screen_ocr_probe.ps1
verification/stage1/verify_ocr_productive_heartbeat.ps1
verification/stage1/verify_world_projection_indexes_screen_memory.ps1
verification/stage1/verify_world_file_growth_bounds.ps1
verification/stage1/verify_packet_source_uses_screen_memory_refs.ps1
verification/stage1/verify_raw_world_vector_index.ps1
verification/stage1/verify_recall_world_discoverability_from_screen_memory.ps1
```

Each script writes JSON under:

```text
verification/stage1/world_runtime/
```

### Runtime Evidence

After restarting `cozmio.exe`:

- `screen_memory/ocr_health.json` exists and is fresh.
- `world/current.md` is below 64 KB.
- `world/days/<today>.md` is below 256 KB.
- `world/days/<today>.md` contains hourly range refs, not an unbounded frame list.
- `world/current.md` and `world/days/<today>.md` contain `screen_memory:` refs.
- `world/current.md` and `world/days/<today>.md` do not contain full fenced OCR payload blocks.
- `screen_memory.db` contains fresh frame rows.
- If OCR is usable, `screen_memory.db` contains fresh OCR rows.
- If OCR is not usable, OCR failure is explicit with failed stage and bounded retry evidence.
- Packet metadata contains `source_kind=screen-memory` or source refs shaped as `screen_memory:frame:<id>` / `screen_memory:segment:<id>`.
- Raw-world vector index contains rows for screen-memory ranges before Gold chunks exist.

## RP-1: OCR Runtime Dependency Matrix

**Current Truth**

- PaddleOCR import can fail before daemon startup.
- Current synthetic evaluation can pass while production OCR is broken.

**Implementation Shape**

Add a dependency probe that records each candidate:

```text
candidate_id
python_path
python_version
paddleocr_version
paddle_import_ok
daemon_script_path
daemon_probe_ok
device
mkldnn_requested
mkldnn_effective
failed_stage
error_excerpt
elapsed_ms
```

Rules:

1. Probe before production OCR accepts jobs.
2. Select the first usable candidate according to device policy.
3. If no candidate works, set OCR state to `unavailable`.
4. Capture continues.
5. OCR does not enqueue repeated broken jobs while unavailable.
6. Reprobe is bounded by a physical interval and writes one report per window.

**Key Path Tracing**

```text
app startup
  -> OCR dependency matrix probe
  -> selected usable candidate or unavailable state
  -> OcrRunner starts only when usable
  -> report JSON + cozmio.log evidence
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Broken runtime keeps consuming frames | capture probe shows OCR unavailable but OCR queue still grows |
| Import error hidden | report lacks `failed_stage` or `error_excerpt` |
| Synthetic eval hides production breakage | unified eval includes real-screen OCR probe |

**Acceptance Evidence**

- `verify_ocr_runtime_dependency_matrix.ps1` exit 0.
- Report records the `shm.dll` failure when that candidate is present.
- If no candidate is usable, `cozmio.log` records OCR unavailable without per-frame retry spam.

## RP-2: Real-Screen OCR Probe

**Current Truth**

- Existing OCR score uses synthetic screenshots.
- Latest production capture probe showed `frames_done=0` and `ocr_text=0`.

**Implementation Shape**

Add a probe that captures real desktop frames and sends them through the exact selected OCR runtime.

Report fields:

```text
created_at
backend_id
device
screen_count
frames_captured
frames_done
frames_failed
ocr_text_count
median_predict_ms
p95_predict_ms
sample_text_excerpt[]
frame_refs[]
capture_artifact_paths[]
```

The probe must not use synthetic fixture images.

**Key Path Tracing**

```text
desktop frame capture
  -> production OCR daemon
  -> screen_memory writer
  -> report frame refs and OCR count
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Probe uses fixture images | report lacks live capture artifact path |
| Probe bypasses production OCR | backend command line differs from OcrRunner |
| Text-heavy screen produces zero OCR | report has artifact path for inspection |

**Acceptance Evidence**

- `verify_real_screen_ocr_probe.ps1` exit 0.
- Report includes live capture artifact paths.
- Report includes selected backend id and device.

## RP-3: Productive OCR Heartbeat

**Current Truth**

- User can see high resource usage but not whether OCR is producing value.

**Implementation Shape**

Write:

```text
screen_memory/ocr_health.json
```

with:

```text
selected_backend
selected_device
daemon_pid
queue_len
frames_enqueued
frames_done
frames_failed
frames_dropped_stale
ocr_hits_written
last_success_frame_id
last_success_at
last_error_stage
recent_predict_ms[]
```

No OCR text payload is allowed in the health file.

**Key Path Tracing**

```text
OcrRunner worker loop
  -> mechanical counters
  -> ocr_health.json
  -> verification report
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Heartbeat says running while no OCR lands | frames/hits counters expose it |
| Health leaks OCR text | verification scans fields |
| Multiple daemons conflict | daemon pid count check fails |

**Acceptance Evidence**

- `verify_ocr_productive_heartbeat.ps1` exit 0.
- `ocr_health.json` is fresh after app runtime.

## RP-4: Thin World Projection Over Screen Memory

**Current Truth**

- `world/current.md` and `world/days/<date>.md` currently duplicate OCR payload.
- `screen_memory.db` already owns frame/OCR/segment facts.

**Implementation Shape**

Change `world_projector` output:

1. Query recent frame/window/segment facts from `screen_memory.db` and `fact_stream`.
2. Rewrite `world/current.md` as a 30-minute rolling index with `screen_memory` refs.
3. Rewrite `world/days/<date>.md` as a 24-hour directory index with hourly `screen_memory:range:<start_ms>:<end_ms>` refs.
4. Keep full OCR text in `screen_memory.db`.
5. Keep session markdown excerpt-only.
6. Do not add a new world markdown slice tree.
7. Enforce file budgets before writing. If a projection exceeds its budget, reduce detail to coarser mechanical range refs and counts.

Allowed fields in world indexes:

```text
date
start_ms
end_ms
db_ref
frame_id
segment_id
range_start_ms
range_end_ms
process
window_title
frame_count
segment_count
ocr_char_count
content_hash
```

No semantic labels are allowed.

**Key Path Tracing**

```text
fact_stream + screen_memory.db
  -> world_projector
  -> current/day thin indexes
  -> model can follow refs through tools/readers
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Day/current still contain full OCR blocks | growth bounds script scans files |
| Projection loses frame/segment refs | fixture DB range expects refs in index |
| Day file grows as an unbounded frame list | script checks hourly range refs and hard byte cap |
| Projection becomes semantic summary | Gate-0 and content scan catch labels |

**Acceptance Evidence**

- `verify_world_projection_indexes_screen_memory.ps1` exit 0.
- `verify_world_file_growth_bounds.ps1` exit 0.
- Current/day files contain `screen_memory:` refs.
- Current/day files do not contain full fenced OCR blocks.
- Day file contains at most hourly range refs plus bounded exception rows.

## RP-5: Packet Source Selection From Screen Memory

**Current Truth**

- `memory_runtime/packet.rs` scans world markdown sources.
- This makes projection files behave as raw data.

**Implementation Shape**

Packet scanner should consume DB-backed refs:

```text
world current/day index
  -> screen_memory db_ref
  -> screen_memory reader returns bounded OCR/frame/segment text
  -> CanonicalPacket
```

Cursor fields:

```text
latest_screen_memory_segment_id
latest_screen_memory_frame_id
latest_screen_memory_time_end_ms
latest_screen_memory_hash
```

Rules:

1. Prefer `screen_memory` refs when present.
2. `screen_memory:frame:<id>`, `screen_memory:segment:<id>`, and `screen_memory:range:<start_ms>:<end_ms>` are physical refs.
3. Packet body is bounded DB-derived text.
4. Packet source refs include frame ids, segment ids, and time ranges.
5. Old full-payload markdown fallback exists only for legacy data.
6. Range reads must cap returned text by token budget and include continuation facts when more rows exist.

**Key Path Tracing**

```text
world index
  -> screen_memory reader
  -> CanonicalPacket source_kind=screen-memory
  -> backlog
  -> vector and compression paths
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Scanner still consumes giant world markdown | packet source verification fails |
| Cursor skips DB rows | fixture with 3 frames expects 3 refs |
| Duplicate packets appear every tick | content hash report catches duplicates |

**Acceptance Evidence**

- `verify_packet_source_uses_screen_memory_refs.ps1` exit 0.
- Packet metadata contains `source_kind=screen-memory`.

## RP-6: Raw World Vector Index Before Gold

**Current Truth**

- Current vector path is downstream of Gold chunks.
- Gold chunk absence makes vector useless for raw world.

**Implementation Shape**

Embed bounded screen-memory ranges before Gold exists.

Record:

```text
raw_world_vectors
  id
  source_ref
  db_path
  start_ms
  end_ms
  content_hash
  embedding_provider
  embedding_model
  embedding_dim
  vector_blob
  created_at
```

Embedding input is bounded OCR/frame/segment text read from `screen_memory.db`.

Neighbor facts are mechanical:

```text
source_ref
neighbor_source_ref
cosine_similarity
same_content_hash
same_time_bucket
```

Vectors provide coordinates. They do not decide value.

**Key Path Tracing**

```text
screen_memory segment/frame range
  -> bounded text
  -> content hash
  -> embedding
  -> raw_world_vectors
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Vector waits for Gold | fixture DB with no Gold still produces vector row |
| Embedding failure blocks projection | projection verification passes with provider unavailable |
| Similarity becomes semantic routing | scan finds no prompt saying similarity means value |

**Acceptance Evidence**

- `verify_raw_world_vector_index.ps1` exit 0.
- A fresh screen-memory range produces a vector row before any Gold chunk exists.

## RP-7: Recall Discoverability From Screen Memory

**Current Truth**

- Chat is the current verification surface.
- The agent should find past world evidence without loading raw world payloads by default.

**Implementation Shape**

Recall context includes:

- current time
- root contract
- `world/current.md`
- today's `world/days/<date>.md`
- visible `screen_memory:` ref convention
- no full OCR payload
- no semantic instruction such as "for Codex questions read X"

Bench prompt:

```text
你知道我之前和 Codex 聊过什么吗？
```

Pass condition:

- Model reads current/day index or equivalent time entrance.
- Model follows at least one `screen_memory` ref, or clearly says the evidence is missing.
- Final answer includes frame id, segment id, or event id.

**Key Path Tracing**

```text
chat prompt
  -> Recall context with world entrance
  -> model tool calls
  -> screen_memory evidence
  -> source-grounded answer
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Context tells model which semantic answer path to use | context snapshot scan fails |
| Visible refs cannot be executed by tools/readers | replay fixture fails |
| Model answers without evidence | discoverability bench fails |

**Acceptance Evidence**

- `verify_recall_world_discoverability_from_screen_memory.ps1` exit 0.
- Trace shows `screen_memory` source refs or explicit missing-evidence answer.

## RP-8: Legacy Full Projection Quarantine

**Current Truth**

- Old full-payload `world/current.md` and `world/days/*.md` files may already exist.
- Bronze evidence must not be deleted.

**Implementation Shape**

After thin projection verification passes:

1. Move old full-payload projection artifacts into:
   ```text
   world/legacy_full_projection/<timestamp>/
   ```
2. Do not move `screen_memory.db`, videos, or fact_stream.
3. Write a quarantine report with paths, sizes, mtimes, hashes, and replacement index paths.
4. Packet scanner ignores quarantine root.

**Key Path Tracing**

```text
thin projection verified
  -> archive old projection payloads
  -> preserve screen_memory/fact_stream
  -> write quarantine report
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Bronze source moved | verification checks DB and fact_stream paths unchanged |
| Quarantine runs before thin indexes exist | script refuses |
| Scanner consumes quarantine | packet source verification fails |

**Acceptance Evidence**

- Quarantine script has dry-run and apply modes.
- Apply mode refuses to run unless thin projection verification passed.

## Verification Rollup

Update:

```text
verification/stage1/eval_manifest.json
verification/last_result.json
feature_list.json
claude-progress.txt
```

Final report dimensions:

```text
ocr_dependency: pass or explicit_unavailable
real_screen_ocr_probe: pass or explicit_unavailable
ocr_productive_heartbeat: pass
world_projection_indexes_screen_memory: pass
world_file_growth_bounds: pass
packet_source_uses_screen_memory_refs: pass
raw_world_vector_index: pass or provider_unavailable
recall_world_discoverability: pass
```

## M1 / M2 / M3 Evidence

### M1

```powershell
git -C D:\C_Projects\Agent\cozmio log --oneline --since="2026-06-04" -- cozmio/src-tauri/src/screen_memory cozmio/src-tauri/src/world_projector cozmio/src-tauri/src/memory_runtime verification/stage1
```

### M2

```powershell
Select-String -Path D:\C_Projects\Agent\cozmio\cozmio\src-tauri\src\main.rs -Pattern "world_projector|screen_memory|memory_runtime"
```

### M3

Fresh artifacts after restart:

```text
screen_memory/ocr_health.json
screen_memory/screen_memory.db
world/current.md
world/days/<today>.md
verification/stage1/world_runtime/*.json
```

Expected:

- OCR state is explicit.
- World indexes are bounded.
- World indexes contain `screen_memory` refs.
- Packet scanner uses screen-memory refs.

## A-F Self Review

**A. Spec Input**

- `docs/superpowers/specs/2026-06-03-world-workspace-and-model-owned-memory-design.md`
- `docs/superpowers/specs/2026-06-04-vector-embedding-technology-report.md`
- `docs/superpowers/plans/2026-06-03-stage1-16-ocr-and-single-machine-resource-arbitration-plan.md`

**B. Current Truth**

- Current truth is from `screen_memory`, `world_projector`, and `memory_runtime` source files.

**C. Data Flow**

```text
screen capture / fact stream
  -> screen_memory.db Bronze
  -> thin world projection with DB refs
  -> packet scanner reads DB-backed ranges
  -> raw-world vector index
  -> Recall generic tools/readers
  -> source-grounded answer
```

**D. Risk Mapping**

- Every RP includes Risk -> Detection.

**E. Mouth Gap Scan**

- This plan removes the mistaken world-slice-tree direction.
- It does not add a duplicate raw-world file tree.

**F. Mechanical Verification**

- Every success path has a command, file, log, JSON report, or trace requirement.
