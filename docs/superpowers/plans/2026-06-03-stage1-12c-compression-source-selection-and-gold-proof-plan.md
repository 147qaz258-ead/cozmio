# Stage 1 Plan 12C: Compression Source Selection And Gold Proof

Status: ready_for_dispatch

This plan fixes the runtime compression flywheel where it currently fails in practice: old raw world files are repeatedly packed into backlog segments, the model sees a mechanically selected slice instead of a clean evidence packet, and no Gold memory is produced.

The goal is not to make code decide meaning. The goal is to make the program hand the model a bounded, traceable, non-duplicated evidence packet, then prove that model output becomes usable memory.

## Current Truth

As of the latest runtime check:

- `%LOCALAPPDATA%\cozmio\memory\packets\backlog\` has thousands of meg-sized files and tens of MB of data size, instead of being steadily consumed.
- `%LOCALAPPDATA%\cozmio\memory\chunks\` has no real Gold chunks.
- `%LOCALAPPDATA%\cozmio\memory\branches\` has no real branch summaries.
- `%LOCALAPPDATA%\cozmio\memory\tree_index.json` is missing.
- `%LOCALAPPDATA%\cozmio\memory\spine.md` exists, but it is bootstrap text, not a living summary of user history.
- `%LOCALAPPDATA%\cozmio\memory\runs\digestion\jobs\` contains failed jobs. The visible failure is model call failure before any Gold write.
- `%LOCALAPPDATA%\cozmio\memory\curator_runs\` contains run digests, but they are mostly failure/skip records, not useful learned memory.

Current code path:

- Source scan: `cozmio/src-tauri/src/memory_runtime/packet.rs`
- Backlog slice selection: `cozmio/src-tauri/src/memory_runtime/compression_slice.rs`
- Model prompt construction: `cozmio/src-tauri/src/memory_runtime/gold_writer.rs`
- Runtime compression orchestration: `cozmio/src-tauri/src/memory_runtime/scheduler.rs`
- Expected output: `%LOCALAPPDATA%\cozmio\memory\chunks\YYYY-MM-DD\*.md`
- Expected follow-up output: `memory/branches/**`, `memory/tree_index.json`, `memory/spine.md`, `memory/packets/consumed/**`

Current model input behavior:

- The compression model does not freely read files.
- It does not call tools.
- The program selects one backlog slice and sends that slice as `## New Evidence`.
- The prompt is English and generic. Its packet prompt currently says, in effect: compress the evidence, preserve source refs, write Chinese or English prose, focus on durable facts useful for future recall.

This means the current design is a bounded model rewrite call, not an exploratory agent.

That can be acceptable only if the selected slice is clean, fresh, non-duplicated, and traceable. Runtime evidence says it is not.

## Root Problems To Fix

1. `scan_day_files` uses one global day cursor.

   `packet.rs` stores only `latest_day_path` and `latest_day_byte_offset`. It then scans every `world/days/*.md` file. For any file that is not equal to the single cursor path, it reads from byte offset. This can re-ingest old day files repeatedly.

2. Split packet hashes are not unique per split.

   When a large day/session file is split, each part receives `content_hash(new_content)` instead of a hash of the part body or source byte range. This makes duplicate detection unreliable and makes packet identity too coarse.

3. Backlog dates use ingestion date, not evidence date.

   `append_to_backlog_segment` stores segments under the date derived from `packet.created_at`. Old evidence from `world/days/2026-05-28.md` can be written under a later ingestion date. This hides where the evidence came from and makes old input look fresh.

4. Dedup checks only nearby segments.

   Backlog append checks the current segment and a small local window of recent window of segments, not the full known pending/consumed identity set. With repeated old file scans, duplicates leak into backlog indefinitely times.

5. The first pending segment can block the whole pipeline.

   `select_next_backlog_slice` chooses the earliest pending segment by date/segment id. The cursor advances only after a successful Gold write. If the selected segment repeatedly fails model processing, new useful packets cannot prove the path.

6. The prompt has no runtime audit artifact.

   There is no required persisted `slice.md`, `prompt.md`, and `input_meta.json` per job. Without those, reviewers cannot tell what the model saw, what source file it came from, or whether the prompt is asking the right thing.

7. The current compression call is not a reading agent.

   It is a single model call over one selected string. That is not wrong by itself, but the design must admit it. If the input string is raw event noise, the model has no way to recover missing context by reading nearby files.

## Target Runtime Contract

After this plan:

- A model compression job always exposes what exact text went into the model.
- A job always records which source file and byte range produced that text.
- The same source byte range cannot be appended repeatedly as new pending work.
- Raw world files are never treated as already-consumable memory.
- Gold memory is written only after a successful model output with retained source references.
- Recall can consume `memory/spine.md` and branch index, not raw world files, by default.

## RP-1: Replace Single Day Cursor With Per-File Cursor Map

Change `PacketCursor` in `packet.rs` so day/session scanning remembers offsets per source file.

Required behavior:

- Store a map keyed by normalized source path.
- Each entry stores last observed byte size, file size, byte offset, and content hash or tail hash.
- When a file has never been seen, read it once only for explicit bootstrap/migration mode; regular runtime should start from current length of old files unless a rebuild command is explicitly invoked.
- When a file grows, read only `[old_offset..new_len]`.
- When a file shrinks, treat it as rotation/rewrite and record a cursor reset event without rereading the old full file silently.

Tests:

- Two day files scanned twice should not cause the first day file to be re-read on the second scan.
- Appending one line to one day file creates exactly one new packet.
- Restarting with an existing cursor does not duplicate old packets.
- File rewrite/shrink produces a visible cursor-reset record.

Acceptance:

- Running scan twice against fixed fixture days produces no duplicate packet IDs.
- Backlog segment count remains stable when source files do not change.

## RP-2: Make Packet Identity Based On Source Range

Update packet creation in `packet.rs`.

Required behavior:

- Each packet records `source_path`, `start_byte_offset`, `end_byte_offset`, `source_byte_start`, `source_byte_end`, and `content_hash(body)`.
- Split packet IDs include part index and source byte range.
- Split packet `content_hash` is computed from the split body, not the whole parent body.
- Backlog metadata records source byte ranges.

Tests:

- Splitting one large file yields unique hashes per part.
- Re-running scan with unchanged source ranges yields no new backlog segment.
- Two different source ranges with same body remain distinguishable by source range, while dedup still prevents identical range/body duplication.

Acceptance:

- Runtime sample backlog `.json` shows source file plus byte range.
- No segment contains repeated packet metadata for the same source range.

## RP-3: Fix Backlog Date And Dedup Ledger

Update `append_to_backlog_segment`.

Required behavior:

- Segment path date uses evidence date if available, not ingestion date.
- Keep append-only metadata, but add a compact local identity ledger under `memory/packets/backlog/_identity/`.
- Dedup checks pending, running, consumed, and failed identities before appending.
- Dedup is mechanical: source path, byte range, content hash. It must not inspect meaning.

Tests:

- Old evidence from `world/days/2026-05-28.md` is stored under `.../2026-05-28/`, not the ingestion day.
- Re-appending the same source range/body is skipped even if the original segment is far away from the current segment.
- Consumed identity prevents old evidence from returning as new work.

Acceptance:

- Backlog no longer grows when no source file changes.
- Runtime audit reports appended, skipped duplicate, pending, consumed, and failed counts.

## RP-4: Persist Compression Job Input Evidence

Update `scheduler.rs` and job records.

For every compression job, write:

- `memory/runs/digestion/jobs/YYYY-MM-DD/<job-id>.input.md`
- `memory/runs/digestion/jobs/YYYY-MM-DD/<job-id>.prompt.md`
- `memory/runs/digestion/jobs/YYYY-MM-DD/<job-id>.input.json`

`input.json` must include:

- job id
- source kind
- source paths
- source byte ranges
- selected byte range
- selected byte size
- source refs count
- estimated tokens
- prompt chars
- model route
- output path if successful
- failure reason if failed

Acceptance:

- A reviewer can open one job directory and see exactly what the model saw.
- Verification fails if a failed or successful job lacks input evidence files.

## RP-5: Add Minimal Gold Proof Fixture Before Runtime Ollama

Create a deterministic fixture that does not depend on Ollama:

- A small packet input containing one short real-looking screen/world episode with source refs.
- A mock model response containing a valid compact Markdown memory chunk.
- Expected outputs: one chunk, one source branch, one tree index, one spine refresh, one consumed segment.

Required command:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_compression_gold_proof_fixture.ps1
```

Acceptance:

- The fixture proves packet -> Gold chunk -> branch -> tree index -> spine -> consumed.
- If this fails, do not test runtime Ollama. The pipeline itself is not proven.

## RP-6: Make Runtime Failure Recoverable Without Hiding It

Update job recovery in `scheduler.rs` and `job.rs`.

Required behavior:

- A model failure releases the model coordinator permit promptly.
- A failed job records `failed_waiting_retry` with next retry.
- A later cycle can retry a job after its retry delay has elapsed.
- A job that has failed too many times can move to `failed` without deleting source evidence.
- A failed segment cannot block all other source kinds forever; selection can choose the next eligible segment while preserving the failed one for retry.

Tests:

- Simulated 502 creates a failed retry record and releases the permit.
- A retry time in future later picks the same job.
- A long failed job does not prevent a new fixture packet from producing Gold.

Acceptance:

- `cozmio.log` shows job queued, model wait, failure, retry time, and later successful chunk write in a readable chain.

## RP-7: Separate Raw World Intake From Model-Visible Memory

Do not let raw world files become the user-facing answer source by default.

Required behavior:

- Raw world files may be used as source evidence.
- Recall default context sees `spine.md` and branch index, not raw days files.
- Raw source drilldown remains available through explicit tools after the model asks for evidence.
- If no Gold memory exists, Recall should honestly say that long-term memory has not been produced yet, while it may still inspect raw evidence when the user asks for recent screen/world facts.

Acceptance:

- `verification/stage1/context_view.md` references `memory/spine.md`.
- It does not inject full `world/days/*.md`.
- A recall bench case proves Gold is used first when available.

## RP-8: Compression Prompt Review And Localization

Update `gold_writer.rs` prompt text only after RP-1 to RP-7 are in place.

Required behavior:

- Prompt can be Chinese by default because the current user-facing product and runtime traces are mostly Chinese.
- Prompt must ask for compact Markdown memory, not a fixed schema.
- Prompt must preserve source refs.
- Prompt must state that uncertain details should remain tied to source refs instead of being invented.
- Prompt must not require fields that encode meaning in code.

Acceptance:

- `prompt.md` from runtime job is readable by the product owner.
- The generated chunk is natural Markdown with source refs.
- Gate-0 passes.

## RP-9: Runtime M3 Verification

After implementation, run with the real app.

Required evidence:

- `%LOCALAPPDATA%\cozmio\memory\packets\backlog\` stops growing when source files are unchanged.
- `%LOCALAPPDATA%\cozmio\memory\chunks\YYYY-MM-DD\*.md` contains at least one fresh chunk.
- `%LOCALAPPDATA%\cozmio\memory\branches\**\*.md` contains at least one fresh branch summary.
- `%LOCALAPPDATA%\cozmio\memory\tree_index.json` exists and references the branch/chunk.
- `%LOCALAPPDATA%\cozmio\memory\spine.md` refreshes after branch creation.
- `%LOCALAPPDATA%\cozmio\memory\packets\consumed\` contains consumed segment evidence.
- `%LOCALAPPDATA%\cozmio\memory\runs\digestion\jobs\YYYY-MM-DD\` contains `.input.md`, `.prompt.md`, `.input.json`, and final job JSON.

Required verification commands:

```powershell
cargo check -p cozmio --lib
cargo check -p cozmio --bin cozmio
powershell -NoProfile -ExecutionPolicy Bypass -File verification/scan_stage1_no_field_protocols.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_compression_gold_proof_fixture.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_time_segmented_compression_backlog.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_compression_backlog_health.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/run_unified_agent_memory_eval.ps1 -Fast
```

## Dispatch Order

1. RP-1, RP-2, RP-3 must be done first. They fix repeated raw input.
2. RP-4 and RP-5 can run after RP-1 to RP. They create evidence and a deterministic proof.
3. RP-6 can run in parallel with RP-4/RP-5 if the executor does not touch packet identity code.
4. RP-7 and RP-8 must wait until Gold proof works.
5. RP-9 is final runtime proof.

## Non-Goals

- Do not add another visible memory directory.
- Do not make Recall depend on full raw world files by default.
- Do not parse model output into meaning-bearing code branches.
- Do not replace the whole system with vector search.
- Do not call the work complete on static compile alone.
