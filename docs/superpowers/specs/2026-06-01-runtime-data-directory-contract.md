# Cozmio Runtime Data Directory Contract

Date: 2026-06-01

Runtime root:

`%LOCALAPPDATA%\cozmio`

This is the whole application runtime directory. It is not a memory directory. It contains capture evidence, world projection, model traces, logs, old protocol artifacts, current memory candidates, API runtime state, and verification results.

The first design error to correct is treating every file under this root as if it might be model memory. It is not.

## Current Audit Result

Snapshot from 2026-06-01:

| Path | Files | Approx Size | Last Update | Current Meaning | Model Visibility |
|---|---:|---:|---|---|---|
| `fact_stream` | 4614 | 2.9 GB | 2026-06-01 18:11 | raw/high-frequency screen/window facts | never default |
| `screen_memory` | 352 | 1.4 GB | 2026-06-01 18:11 | video + OCR/index database | never default |
| `world` | 10 | 6.8 MB | 2026-06-01 08:08 | projected world Markdown/JSONL | evidence only |
| `memory` | 651 | 122 MB | 2026-06-01 13:09 | mixed old memory db/git/traces + two md files | only after redesign |
| `memory_curator` | 2 | 121 KB | 2026-06-01 03:00 | curator ledger/cursor | audit only |
| `memory_compaction` | 4 | 162 KB | 2026-05-21 | old stable-guide compaction artifact | no |
| `memory_protocol` | 44 | 28 KB | 2026-05-24 | old checkpoints/status files | no |
| `recall_agent` | 91 | 987 KB | 2026-06-01 12:37 | old/new recall traces | debug only |
| `traces` | 1 | 3.8 KB | 2026-06-01 12:37 | new unified model run trace | debug/audit |
| `cozmio.log` | 1 | 7.8 MB | 2026-06-01 17:20 | app log | debug only |
| `cozmio` | 2 | 78 B | 2026-06-01 03:49 | API endpoint/token | program runtime |
| `verification` | 1 | 635 B | 2026-06-01 02:17 | stage report | audit only |
| `docs` | 1 | 974 B | 2026-05-06 | stale `docs/context/human_context.md` | no |
| `decisions` | 1 | 1.2 MB | 2026-05-24 | old decision jsonl | legacy/audit |
| `event-log` | 5 | 2.0 MB | 2026-05-06 | old event jsonl | legacy/audit |
| `recovery` | 1 | 351 KB | 2026-05-24 | old recovery records | legacy/audit |
| `shadow-mode` | 1 | 1.3 KB | 2026-05-13 | old shadow proposals | legacy/audit |
| `trace-ledger` | 1 | 123 KB | 2026-05-24 | old trace ledger | legacy/audit |
| `claude-code-events` | 2 | 66 KB | 2026-05-22 | imported Claude Code event logs | legacy/audit |
| `content-store` | 1 | 4.7 KB | 2026-05-05 | old content blob | legacy/audit |

## Directory Classes

### Class A: Active Evidence

These are live facts captured by the program. They should be consumed by programmatic digestion and compacted over time. They should not be inserted into model context by default.

- `fact_stream`
- `screen_memory`
- `world`

Rules:

- Keep append-only or database-backed evidence intact.
- Build indexes and summaries from them.
- Recall may read small slices only after choosing to verify.
- Long-term memory loop consumes deltas, not full files.

### Class B: Model-Visible Memory

This class is currently missing in a healthy form.

Target first version:

- `memory/spine.md`
- `memory/branches/*.md`
- `memory/chunks/*.md` or SQLite rows mirrored to Markdown
- `memory/tree_index.json`
- `memory/skill_candidates/*.md`

Current files that should be superseded:

- `memory/profile.md`
- `memory/context_spine.md`

Rules:

- Only `spine.md` is loaded by default.
- Branches are loaded on demand.
- Chunks/evidence are reached through branch refs or search.
- No old directory should become model-visible just because it is under `memory`.

### Class C: Runtime State

Program state needed for local APIs, locks, cursors, or current service health.

- `cozmio/api_endpoint`
- `cozmio/api_token`
- `runtime_state.json`
- `memory_curator/world_cursor.json`
- SQLite WAL/SHM files such as `screen_memory.db-wal`

Rules:

- Never expose to the model.
- Never delete while app is running.
- Document ownership in a manifest.

### Class D: Traces And Audit

These files explain what the system did. They are for debugging, evaluation, and later training data. They are not memory entrances.

Preferred current path:

- `traces/model_runs/YYYY-MM-DD.jsonl`

Legacy/older trace paths:

- `recall_agent/traces`
- `memory/recall_traces`
- `trace-ledger`
- `cozmio.log`
- `verification`

Rules:

- Keep one canonical trace path going forward.
- Old trace paths can be archived after the canonical trace path has one full verified cycle.
- The model does not receive traces unless the user asks for debugging or a memory loop consumes a bounded summary.

### Class E: Legacy Artifacts

These exist because old designs wrote files there. They must not be silently used by new memory design.

- `docs/context/human_context.md`
- `memory_compaction`
- `memory_protocol`
- `decisions`
- `event-log`
- `recovery`
- `shadow-mode`
- `claude-code-events`
- `content-store`

Rules:

- Default status is "quarantine candidate", not "delete immediately".
- A path can be archived only after code search and runtime trace prove nothing loads it as model context.
- A path can be deleted only after an archive cycle and one successful verification cycle.

## Top-Level Folder Contract

Every top-level folder under `%LOCALAPPDATA%\cozmio` must have an owner and a manifest. The manifest may be a generated `_cozmio_manifest.json` or a human-readable `_README.md`.

Required manifest fields:

- owner module
- data class
- model visibility
- retention policy
- safe cleanup rule
- canonical replacement if legacy
- last verified timestamp

Example:

```json
{
  "owner": "memory_runtime",
  "class": "model_visible_memory",
  "model_visibility": "spine_default_branches_on_demand",
  "retention": "bounded_rewrite_with_archived_evidence_refs",
  "safe_cleanup": "do_not_delete_spine; compact branches above size cap",
  "canonical_replacement": null,
  "last_verified_at": "2026-06-01T18:00:00+08:00"
}
```

This solves the current problem where the user opens the directory and sees many unexplained folders.

## Current Specific Findings

### `memory`

This folder is misleading today.

Breakdown:

- `.git`: 375 files, about 87 MB.
- `cozmio.db`: 32 MB.
- `memory.db`: 1.6 MB.
- `recall_traces`: 271 old JSON trace files.
- `profile.md`: 974 bytes, stale old profile copy.
- `context_spine.md`: 502 bytes, stale command-like context entry.
- `facts`, `lessons`, `procedures`, `preferences`, `decisions`, `open_questions`, `skills`: empty directories.

Conclusion:

This is not a healthy long-term memory store. It is a mixed runtime/legacy folder. New memory design must carve out a clean shape inside it or replace it with `memory_runtime`.

### `memory_compaction`

Purpose in old design:

- Build a packet from old evidence.
- Ask a model to produce `compact_summary` and `run_guide`.
- Replace an old stable guide.

Observed state:

- `latest_execution.json` says `status: failed`.
- `failure_reason` is `execution_in_progress`.
- `compact_summary_path` is null.
- `run_guide_path` points to a file that does not exist in the folder.

Conclusion:

Old failed compaction artifact. Do not use as memory.

### `memory_protocol`

Purpose in old design:

- Save checkpoints for compaction, synthesis, and self-iteration.

Observed state:

- Mostly small JSON checkpoint files from 2026-05-15 and self-iteration files up to 2026-05-24.
- Status files: `compaction_status.json`, `synthesis_status.json`, `self_iteration_status.json`.

Conclusion:

Old protocol artifacts. Not model memory. Archive candidate.

### `memory_curator`

Purpose:

- Stage 1 memory curator ledger and world cursor.

Observed state:

- `consumption.jsonl` exists and updates.
- Recent entries show `actions: []`, `consumed_traces: []`, `abstain.reason: no_op_gate`.

Conclusion:

The loop wakes up but does not create durable memory. Keep for audit, but redesign the loop.

### `world`

Purpose:

- Projected evidence layer built from raw capture.

Observed state:

- `current.md`: 16 KB, last modified 2026-06-01 08:08.
- `days/2026-06-01.md`: 522 KB.
- `days/2026-05-28.md`: 3 MB.
- `days/2026-05-29.md`: 2.8 MB.
- `sessions/*.md/jsonl`: session projection.

Conclusion:

Useful evidence, too noisy and large for default model context. Must be consumed by memory tree builder.

### `fact_stream`

Purpose:

- Raw/high-frequency window + screenshot fact stream.

Observed state:

- Largest active directory.
- Continuously updating on 2026-06-01.
- Contains thousands of PNG screenshots and JSONL snapshots.

Conclusion:

Bronze evidence. Program digestion input only.

### `screen_memory`

Purpose:

- Video/OCR memory store.

Observed state:

- `screen_memory.db` and WAL are fresh.
- `videos` contains hundreds of `.mp4` and `.tmp` files.

Conclusion:

Bronze/Silver evidence. Program digestion input only.

## Cleanup First Version

### Phase 0: No Deletion

Before cleanup, add the verifier:

- list all top-level folders
- show class/owner/model visibility
- fail if a legacy path is loaded into Recall context
- fail if a top-level folder has no manifest

### Phase 1: Quarantine Legacy

Move, do not delete:

- `docs/context`
- `memory_compaction`
- `memory_protocol`
- `content-store`
- `shadow-mode`

Target:

`%LOCALAPPDATA%\cozmio\archive\legacy-2026-06-01\...`

Only after code search shows no runtime reader.

### Phase 2: Canonicalize Traces

Keep:

- `traces/model_runs`
- `cozmio.log`
- `verification`

Archive after migration:

- `recall_agent/traces`
- `memory/recall_traces`
- `trace-ledger`

### Phase 3: Memory Reshape

Create:

- `memory/spine.md`
- `memory/branches`
- `memory/chunks`
- `memory/tree_index.json`
- `memory/skill_candidates`
- `memory/dreams`

Supersede:

- `memory/profile.md`
- `memory/context_spine.md`
- empty six-class directories as model entrances

### Phase 4: Evidence Retention

Do not delete raw evidence by hand. Add retention:

- `fact_stream`: compact old screenshots after daily digest and index.
- `screen_memory/videos`: expire or archive old videos after OCR/segments are safely indexed.
- `world/days`: compact old large day files into summaries plus evidence refs.

## Main Principle

The app root is not the agent's mind.

The agent's mind starts at:

`memory/spine.md`

Everything else is a room, archive, evidence shelf, database, or debug trace. The runtime directory must make that obvious to both developers and future agents.
