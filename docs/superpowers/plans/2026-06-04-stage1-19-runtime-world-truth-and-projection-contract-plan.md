# Stage 1.19 Runtime World Truth And Projection Contract Plan

> Date: 2026-06-04
> Status: READY_FOR_PICKUP
> Inputs:
> - `docs/superpowers/plans/2026-06-04-stage1-18-ocr-runtime-and-screen-memory-world-plan.md`
> - `docs/superpowers/specs/2026-06-04-vector-embedding-technology-report.md`
> - `claude-progress.txt`
> - `feature_list.json`
> - `verification/last_result.json`
> - Runtime data under `%LOCALAPPDATA%\cozmio`

## Decision

Do not add `vector_search` to Recall in this stage.

This stage repairs the runtime truth boundary first:

- `screen_memory.db` is Bronze.
- `world/current.md` and `world/days/<date>.md` are bounded mechanical projections over Bronze.
- A projection line is useful only when it contains a resolvable `screen_memory:` ref and a tool can read that ref.
- Full OCR text does not belong in `world/current.md` or `world/days/<date>.md`.
- Home page Running/Stopped state must disclose which capture loops it controls. Hidden always-on capture is not acceptable without an explicit UI label.

Vector remains representation infrastructure. Its allowed first use after this stage is near-duplicate/range clustering/noise-distance measurement over stable `screen_memory` ranges, not semantic Recall search.

## Current Truth

- `cozmio/src-tauri/src/main.rs` spawns screen memory capture in setup and immediately calls `supervisor.start()`. The loop then calls `supervisor.tick()` once per second.
- `cozmio/src-tauri/src/main.rs` also spawns `fact_stream::runner::spawn_sampler_loop` and `world_projector::spawn_world_projector_loop` during setup.
- `cozmio/src-tauri/src/commands/mod.rs` `start_running` and `stop_running` only call `set_running(...)`, record runtime state, emit UI events, and update tray state. They do not stop `fact_stream`, `screen_memory`, or `world_projector`.
- `cozmio/src-tauri/src/world_projector/runner.rs` now calls `project_current_index_md` and `project_day_index_md`.
- `cozmio/src-tauri/src/world_projector/project.rs` still contains legacy `project_current_md` / `project_day_md` and tests that assert fenced ` ```ocr` content exists.
- Runtime evidence shows `%LOCALAPPDATA%\cozmio\world\current.md` still contains fenced OCR blocks and is larger than the Stage 18 current-file budget.
- Runtime evidence shows `%LOCALAPPDATA%\cozmio\screen_memory\screen_memory.db` is fresh while `%LOCALAPPDATA%\cozmio\world\current.md` and `world\days\<today>.md` can lag behind it.
- `verification/last_result.json` records Stage 18 as `PASS_STATIC` with M3 pending.
- Claude Code memory design has two relevant constraints worth copying:
  - loaded entrypoints are capped and concise;
  - an entrypoint is an index, not the memory body, and each entry must point to a file/actionable location.

## Success Picture

After this stage:

- User opens the app, waits 30 seconds, and can see a runtime report proving whether raw capture, OCR, world projection, and ref reading are alive.
- `world/current.md` contains only mechanical refs and bounded counts. It contains zero fenced OCR blocks.
- `world/days/<today>.md` contains hourly range refs and bounded counts. It contains zero fenced OCR blocks.
- If the app says Running is stopped, UI also tells whether screen capture is still active. If screen capture remains active, the label says that explicitly.
- Recall can use existing generic file tools to read bounded world projection files and cite `screen_memory:frame:<id>` or `screen_memory:range:<start_ms>:<end_ms>` refs.
- A verifier can explain why `world/current.md` is small: it is a bounded table of refs, not a content store.
- A verifier can explain why `screen_memory.db` is large: it is the Bronze store.

## Acceptance Evidence

### Runtime World Truth

- Command:
  `powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_runtime_world_truth.ps1`
- Expected exit code: `0`
- Required output file:
  `verification/stage1/world_runtime/runtime_world_truth.json`
- Required JSON fields:
  - `screen_memory_db_size_bytes`
  - `screen_memory_latest_frame_ms`
  - `screen_memory_latest_ocr_done_ms`
  - `world_current_mtime_ms`
  - `world_current_size_bytes`
  - `world_current_projection_fn`
  - `world_current_fenced_ocr_blocks`
  - `world_day_size_bytes`
  - `world_day_projection_fn`
  - `world_day_fenced_ocr_blocks`
  - `projector_lag_ms`
  - `running_state_controls_capture`
  - `running_state_controls_fact_stream`
  - `running_state_controls_world_projector`
- Required values:
  - `world_current_projection_fn == "project_current_index_md"`
  - `world_day_projection_fn == "project_day_index_md"`
  - `world_current_fenced_ocr_blocks == 0`
  - `world_day_fenced_ocr_blocks == 0`
  - `world_current_size_bytes <= 65536`
  - `world_day_size_bytes <= 262144`

### Model Projection Readability

- Command:
  `powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_world_projection_readability.ps1`
- Expected exit code: `0`
- Required evidence:
  - model-facing context exposes `world/current.md` and `world/days/<today>.md`;
  - existing `read` can read `world/current.md`;
  - existing `grep` can find at least one `screen_memory:frame:<id>` in `world/current.md`;
  - existing `grep` can find at least one `screen_memory:range:<start_ms>:<end_ms>` in `world/days/<today>.md`;
  - projection lines include enough mechanical context to be useful without a database-specific tool: timestamp, ref, frame/range counts, OCR status/count fields, process/window strings when available;
  - projection files do not include code-generated semantic labels.

### Start/Stop Truth

- Command:
  `powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_capture_control_truth.ps1`
- Expected exit code: `0`
- Required evidence:
  - calling `stop_running` changes UI running state;
  - the verifier records whether frame count continues increasing after stop;
  - UI-facing state exposes the result as mechanical booleans, not semantic wording.

### Static Guards

- Command:
  `powershell -NoProfile -ExecutionPolicy Bypass -File verification/scan_stage1_no_field_protocols.ps1`
- Expected exit code: `0`
- Command:
  `cargo check -p cozmio --lib`
- Expected exit code: `0`
- Command:
  `cargo check -p cozmio --bin cozmio`
- Expected exit code: `0`

## RP-1: Runtime World Truth Verifier

### Current Truth

- Stage 18 verification records `PASS_STATIC`, but runtime data can still show old full-OCR projection.
- No single verifier currently answers: Bronze size, OCR freshness, projector freshness, projection shape, and start/stop control coverage.

### Implementation Shape

Create `verification/stage1/verify_runtime_world_truth.ps1`.

The script reads:

- `%LOCALAPPDATA%\cozmio\screen_memory\screen_memory.db`
- `%LOCALAPPDATA%\cozmio\world\current.md`
- `%LOCALAPPDATA%\cozmio\world\days\<today>.md`
- `%LOCALAPPDATA%\cozmio\world\projector_health.json`

The script writes:

- `verification/stage1/world_runtime/runtime_world_truth.json`
- `verification/stage1/world_runtime/runtime_world_truth.md`

The script fails when:

- `current.md` contains ` ```ocr`;
- day file contains ` ```ocr`;
- projection function is not index projection;
- file budgets are exceeded;
- projector lag exceeds the configured threshold;
- `screen_memory.db` has no frames;
- required runtime files are missing.

### Key Path Tracing

```
runtime files -> verifier -> mechanical report -> exit 0/1
```

### Risk To Detection

| Risk | Detection |
|---|---|
| stale old `current.md` passes because only size is checked | verifier parses `projection_fn` and counts fenced OCR blocks |
| `screen_memory.db` grows but projector is dead | verifier compares latest frame timestamp to world file mtime |
| projector writes thin refs but no frames exist | verifier requires `screen_memory` frame count and latest frame timestamp |

## RP-2: Projection Contract Cleanup

### Current Truth

- `runner.rs` calls thin index functions.
- `project.rs` keeps legacy full-OCR projection functions and tests that assert OCR fences.
- Runtime files can remain in old shape, so verification must reject old shape.

### Implementation Shape

Keep `project_current_index_md` and `project_day_index_md` as the only runtime projection functions.

Move legacy full-OCR projection functions behind test-only or archive them out of runtime imports. Runtime code must not import `project_current_md` or `project_day_md`.

Update tests:

- tests for runtime projection assert zero ` ```ocr`;
- tests for current index assert `screen_memory:frame:<id>` refs;
- tests for day index assert `screen_memory:range:<start_ms>:<end_ms>` refs;
- any legacy full-OCR tests are renamed with `legacy_` and cannot be used by runner.

### Key Path Tracing

```
ScreenMemoryReader.frame_index_rows/hourly_frame_summary
  -> project_current_index_md/project_day_index_md
  -> atomic_write current.md/day.md
  -> verifier rejects OCR fences
```

### Risk To Detection

| Risk | Detection |
|---|---|
| runner accidentally imports legacy projection | static Select-String check in verifier |
| old OCR dump remains after deploy | runtime verifier fails on fenced OCR count |
| file size grows under long window title lines | byte cap test and runtime verifier fail |

## RP-3: Projection Readability With Existing Tools

### Current Truth

- `world/current.md` can point to `screen_memory:frame:<id>`.
- `world/days/<date>.md` can point to `screen_memory:range:<start_ms>:<end_ms>`.
- The model already has generic `read`, `grep`, and `glob` style tools.
- Adding a database-specific tool only because Bronze is stored in SQLite would make storage shape leak into model UX.

### Implementation Shape

Do not add a new Recall tool in this RP.

Make `world/current.md` and `world/days/<date>.md` useful through existing file tools:

- `current.md` contains bounded recent frame lines with `screen_memory:frame:<id>` refs and mechanical context.
- `days/<date>.md` contains hourly `screen_memory:range:<start_ms>:<end_ms>` refs and mechanical context.
- Projection lines are one-line or short-block records. They include counts/status/source facts, not semantic conclusions.
- If detail beyond the projection is needed, defer a separate design decision: either create bounded materialized detail files under `world/ranges/` or intentionally keep raw details inaccessible to Recall until a product need proves it.

### Key Path Tracing

```
screen_memory.db -> world/current.md + world/days/<date>.md
  -> existing read/grep/glob
  -> model answer with frame/range refs
```

### Risk To Detection

| Risk | Detection |
|---|---|
| projection is too thin to be useful | `verify_world_projection_readability.ps1` requires timestamp/ref/count/status/window/process fields |
| projection becomes full OCR dump | runtime verifier fails on fenced OCR and file budget |
| implementation adds a database-specific Recall tool in this RP | static check fails on new tool registration |

## RP-4: Capture Control Truth Surface

### Current Truth

- `start_running` / `stop_running` only update app running state.
- `screen_memory`, `fact_stream`, and `world_projector` run from setup.
- The UI label can imply control it does not have.

### Implementation Shape

Expose mechanical capture-loop state in runtime UI state:

```json
{
  "running_state": "Running|Stopped",
  "capture_loops": {
    "screen_memory": {"spawned": true, "controlled_by_running_state": false},
    "fact_stream": {"spawned": true, "controlled_by_running_state": false},
    "world_projector": {"spawned": true, "controlled_by_running_state": false}
  }
}
```

This is a disclosure change, not a semantic state machine.

Do not stop capture loops in this RP. Physical pause/resume for capture is a separate plan because it changes privacy, buffering, and lifecycle semantics.

### Key Path Tracing

```
main.rs setup spawns loops -> runtime state exposes loop control facts -> UI renders disclosure
```

### Risk To Detection

| Risk | Detection |
|---|---|
| UI still implies stop means privacy pause | verifier reads UI state JSON and checks loop booleans |
| code invents semantic capture state | Gate-0 forbidden fields scan |

## RP-5: Vector Reclassification Gate

### Current Truth

- `docs/superpowers/specs/2026-06-04-vector-embedding-technology-report.md` correctly says vector is representation, not only retrieval.
- Stage 18 already added raw world vector index paths.
- Runtime world projection is not yet proven stable.

### Implementation Shape

Create `docs/superpowers/decisions/2026-06-04-vector-after-runtime-world-truth.md`.

Decision content:

- `vector_search` is blocked until RP-1 through RP-4 pass.
- Allowed first vector applications after this plan:
  - near-duplicate OCR range detection;
  - range clustering;
  - OCR noise-distance measurement;
  - embedding signature/version report.
- Disallowed first vector applications:
  - Recall semantic search over giant markdown;
  - Curator admission based on semantic importance;
  - automatic memory write based on vector score.

### Key Path Tracing

```
runtime truth pass -> stable screen_memory ranges -> vector representation over ranges -> later retrieval/fusion decision
```

### Risk To Detection

| Risk | Detection |
|---|---|
| vector becomes semantic workflow too early | decision file plus feature_list status blocks `vector_search` acceptance |
| vector embeds markdown dumps | verifier checks vector source refs are `screen_memory:range` |

## Out Of Scope

- Improving OCR model quality.
- Adding semantic `vector_search` to Recall.
- Curator memory admission scoring.
- Physical pause/resume implementation for screen capture.
- Database-specific Recall tools.
- New memory file taxonomy.
- New Agent OS task/state stack.

## Required Flywheel Updates

After implementation:

- Update `verification/last_result.json` with Stage 1.19 result.
- Update `feature_list.json` with Stage 1.19 status.
- Update `claude-progress.txt` with runtime truth findings and next handoff.

## A-F Self Review

- A. Spec inputs are listed: Plan 18, vector report, runtime evidence, Claude Code source observations.
- B. Current Truth comes from current repo files and runtime artifacts.
- C. Each RP traces source data to output evidence.
- D. Each known failure mode maps to a verifier.
- E. Plan closes implementation choices for this stage.
- F. Acceptance Evidence uses commands, JSON fields, sizes, timestamps, and exit codes.
