# Stage 1 Plan 17: Minimal File Contract And Misleading Entry Removal

Status: ready_for_review

This plan replaces the earlier "runtime context map" idea.

The previous direction was wrong because it tried to make the context more descriptive by adding state-like or metadata-heavy file summaries. That drifts toward program-defined semantics and can pull the project back into the already-rejected "continuous status layer" implementation shape.

The corrected goal is smaller:

> The chat agent should not be misled by false file affordances. It should see only the minimal physical contract needed to explore the runtime with generic tools.

This is not a retrieval workflow.

This is not a status layer.

This is not a file-ranking system.

## 0. Locked Decisions

These decisions are locked so the implementer does not improvise:

1. Do not add new memory files, new semantic directories, new agents, or new semantic search tools.
2. Do not add a Runtime File Map with per-file metadata.
3. Do not add broad state labels such as active, empty, useful, stale, important, relevant, user-facing, or task-related.
4. Do not add file size, line count, mtime, or event count to the model context unless that information is already returned by a tool the model chose to call.
5. Do not tell the model which file to read for a class of user question.
6. Do not encode a workflow such as "if the user asks X, read Y first".
7. Do not let code infer user intent, task type, importance, relevance, focus, or current work.
8. Do not make `memory/world.md`, `memory/user.md`, or `memory/workflow.md` sound useful unless they contain real model-authored content.
9. Prefer deleting or hiding misleading context over adding explanatory context.
10. Keep the tool surface generic: `read`, `grep`, `glob`, and existing write capability only.

## 1. Value Test For Anything Entering The Model

Anything injected into model context must pass at least one of these tests:

1. **Capability value**: it tells the model what physical tool or root it can access.
2. **Evidence value**: it points to a container that may hold verifiable source material.
3. **Audit value**: it tells the model where a previous tool/model/action record can be inspected.

If a context line only says "this seems useful", "this is current", "this is the user's world", or "this should be checked", it fails the test.

If the model can learn the fact by reading the file, do not pre-summarize that fact in system context.

The context tells the model what kind of container exists. The tool result tells the model what is inside.

## 2. Current Failure

The current runtime context makes empty scaffold files look like active entrances:

```text
memory/user.md
memory/world.md
memory/workflow.md
```

The actual observed files are only scaffold text. They do not contain useful user memory, world memory, or workflow memory.

Meanwhile, real evidence lives elsewhere:

```text
fact_stream/
screen_memory/
world/
traces/
recall_agent/
```

So the model is not failing because it cannot reason. The system is giving it false affordances.

## 3. Correct Context Shape

The model context should contain a minimal directory contract, not a file map.

Allowed shape:

```text
Runtime roots:
- world/: projected evidence from captured screen/window/OCR material.
- memory/: read/write root for model-authored files.
- traces/: audit records for model/tool/runtime calls.
- memory/packets/: intermediate/backlog material, not final memory.
```

This contract only tells the model what kind of container each root is.

It does not say:

```text
world/current.md is fresh.
memory/world.md is useful.
read world/current.md first.
memory/packets/ is irrelevant.
```

The model must decide what to inspect using generic tools.

## 4. RP-1: Remove False Wide-Entry Promise

Find where the chat context currently exposes:

```text
See user.md, world.md, and workflow.md for wide-entry content.
```

Remove that line from generated runtime memory and context injection.

Replace it with a minimal truthful statement:

```text
memory/ is a read/write root for model-authored files.
```

Do not mention whether individual note files are empty.

If the model chooses to read them, the read result is enough.

## 5. RP-2: Stop Advertising Empty Scaffold Files

Find where `memory/user.md`, `memory/world.md`, and `memory/workflow.md` are hardcoded into the default chat context.

Remove them from default context unless they contain real non-scaffold content.

Acceptable implementation:

- do not list the files at all; or
- list only `memory/` as a root with its physical purpose.

Not acceptable:

- listing each scaffold file with metadata;
- labeling them empty/useful/useless;
- adding a state field to explain them.

The model can discover files with `glob` and inspect them with `read`.

## 6. RP-3: Minimal Root Contract

Add or keep only a compact root-level contract in the chat context.

Required roots:

```text
world/: projected evidence from captured screen/window/OCR material.
memory/: read/write root for model-authored files.
traces/: audit records for model/tool/runtime calls.
memory/packets/: intermediate/backlog material, not final memory.
```

Optional roots may be added only if they pass the value test in section 1.

No per-file metadata.

No freshness claims.

No semantic labels.

No retrieval instructions.

## 7. RP-4: Tool UI Physical Identity Only

The tool UI may show what physical file operation happened:

```text
Read memory/world.md
```

It may also show the root alias if that is already known:

```text
root: memory
```

It must not display synthetic reasoning such as:

```text
purpose: current world memory
state: empty
recommended next file: world/current.md
```

Tool output itself can show file content, errors, or normal filesystem facts returned by the tool.

The UI should not become a second prompt layer.

## 8. Verification Scenario

Use the real question:

```text
你还记得我们之前看过什么？
```

Pass conditions:

- The default context no longer says `See user.md, world.md, and workflow.md for wide-entry content`.
- Empty scaffold files are not advertised as active wide-entry memory.
- The context contains only a minimal root-level contract.
- The context does not include per-file metadata as a substitute for reading files.
- The model is not forced into a fixed tool sequence.
- If the model reads an empty file, the read result itself makes that clear.

Fail conditions:

- Context still implies `memory/world.md` is useful world memory.
- Context contains state-like file labels.
- Context contains relevance/usefulness/importance labels.
- Context tells the model what to read for a user question.
- A new semantic retrieval tool or file-ranking layer is added.

## 9. Verification Commands

Required static check after implementation:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File verification/scan_stage1_no_field_protocols.ps1
```

If Rust code changes:

```powershell
cargo check -p cozmio --lib
cargo check -p cozmio --bin cozmio
```

If frontend code changes:

```powershell
node --check cozmio/src-tauri/src/components/Chat.js
```

Runtime evidence:

```text
Restart Cozmio.
Ask: 你还记得我们之前看过什么？
Inspect context_view.md and latest recall trace.
```

## 10. Out Of Scope

This plan does not:

- compress `fact_stream/` images;
- fix `world_projector` freshness;
- delete legacy directories;
- rework `memory_curator`;
- make curator write stable memory;
- add a database search tool;
- add semantic file ranking;
- add a status layer.

Those are separate problems.

This plan only removes misleading model context and preserves model sovereignty.
