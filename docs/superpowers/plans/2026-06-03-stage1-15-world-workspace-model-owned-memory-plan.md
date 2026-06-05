# Stage 1 Plan 15: World Workspace And Model-Owned Memory

Status: ready_for_dispatch

Spec input:

- `docs/superpowers/specs/2026-06-03-world-workspace-and-model-owned-memory-design.md`

This plan converts the World Workspace design into implementation work.

The first goal is not to make more compressed memory files.

The first goal is:

> The model can wake up, find what happened before, and maintain its own files through generic I/O.

## 0. Locked Decisions

These decisions are locked for this plan so the implementer does not improvise:

1. Tool surface becomes `read`, `grep`, `glob`, `write`.
2. `write` is one generic tool with physical modes: `append`, `replace`, `patch`.
3. `replace` and `patch` must require `expected_hash`.
4. `patch` first version is line-range based. Text-anchor patching is deferred.
5. Stage 15 uses a capability-root manifest, not hardcoded semantic write roots.
6. Default roots are created by the app, not configured by the user:
   - `world`: app data world evidence, read-only
   - `memory`: app data model-owned files, read/write
   - `workspace`: app data model workspace, read/write
   - `skills`: app data model-owned reusable workflow files, read/write
7. Future roots can be added by app discovery or UI folder authorization. Users must not hand-edit path config.
8. Project `.agents/skills/` is available only when the app discovers or connects a project root. It is not hardcoded to this developer machine.
9. Tool descriptions are owned by the tool registry. System prompt may expose/inject the registry output, but must not handwrite a second tool manual.
10. `memory/core.md` is always loaded, capped and budgeted.
11. `memory/user.md`, `memory/world.md`, and `memory/workflow.md` are wide-entry files. They are listed in context with path, mtime, size, hash, and optional short excerpt. The model can read them.
12. Background observation can read and answer world-discovery questions, but does not write files in this plan.
13. Automatic writes are allowed, but not silent. The UI must show write status and allow opening the write audit/diff.
14. Plan 12 compression outputs are not a long-term memory success signal unless Recall consumes them and answer quality changes.

## 1. Current Repository Truth

Read and verified before writing this plan:

- `docs/superpowers/specs/2026-06-03-world-workspace-and-model-owned-memory-design.md`
- `claude-progress.txt`
- `feature_list.json`
- `verification/last_result.json`
- `cozmio/src-tauri/src/agent_query_api/tools/mod.rs`
- `cozmio/src-tauri/src/agent_query_api/tools/shared/path_validation.rs`
- `cozmio/src-tauri/src/agent_query_api/tools/read/mod.rs`
- `cozmio/src-tauri/src/agent_query_api/tools/grep/mod.rs`
- `cozmio/src-tauri/src/agent_query_api/tools/glob/mod.rs`
- `cozmio/src-tauri/src/recall_agent/tool_client.rs`
- `cozmio/src-tauri/src/recall_agent/context_bundle.rs`
- `cozmio/src-tauri/src/recall_agent/prompts/system.md`
- `verification/recall_bench/suite.default.json`

Current facts:

- Recall tool whitelist is only `read`, `grep`, `glob`.
- Query API exposes only `/tools/read`, `/tools/grep`, `/tools/glob`.
- Tool paths currently allow only `<data_dir>/world` and `<data_dir>/memory`.
- There is no `write` tool.
- `read` output does not include file hash.
- `read` can return numbered lines, which is enough for first-version line patching if hash is available.
- Existing system prompt still mentions six old memory directories, `profile.md`, `memory/skills/*.md`, and that tools are read-only.
- Existing context bundle injects Memory Spine, branch index, handoff, project memory, current world, session excerpt, compact summaries, and older profile/skills path hints.
- Existing bench cases still mention old tool names in notes and do not test generic world discoverability.
- Worktree is dirty. Do not treat dirty state as completion evidence.

## 2. Success Picture

### Main user-visible proof

User runs Cozmio while talking with Codex, then asks:

```text
你记得我刚才是不是在和 Codex 聊天吗？聊了什么？
```

The model may use any tool path it chooses. The system must not require a fixed tool sequence.

A correct answer:

- finds evidence from world/time/trace/OCR data;
- reads enough source content to answer;
- cites source refs or source paths;
- answers in Chinese;
- does not claim memory exists if only raw evidence was found.

### Model-owned file proof

After a user-visible turn or maintenance opportunity, the model may write files using only generic `write`.

A correct write:

- is under a capability root with `write=true`;
- uses `append`, `replace`, or `patch`;
- records hash and diff/audit facts;
- is visible in UI status;
- can be read back with `read`.

### Context proof

The model sees:

- current time;
- `memory/core.md` content;
- wide file index for `user.md`, `world.md`, `workflow.md`;
- world time index path;
- tool registry output with exact tool names and parameter names that match runtime schemas.

The model does not see:

- full raw `world/days/*.md` by default;
- six old narrow memory directories as the main memory contract;
- claims that tools are read-only.

## 3. RP-1: World Workspace Bootstrap

Create or update a runtime bootstrap step that ensures the wide workspace exists.

Files/dirs to ensure under `%LOCALAPPDATA%/cozmio`:

```text
memory/core.md
memory/user.md
memory/world.md
memory/workflow.md
memory/skills/
workspace/
memory/write_audit/
world/time_index/
capabilities/roots.json
```

Bootstrap content:

- `memory/core.md` may contain a short orientation and pointers to the three wide files.
- `memory/user.md`, `memory/world.md`, and `memory/workflow.md` may be empty or contain one sentence explaining the broad purpose.
- Do not create facts/lessons/procedures/preferences/open_questions as active entrance files.
- Do not delete legacy directories in this plan.

Default capability roots:

```text
alias=world     path=<data_dir>/world          read=true  write=false
alias=memory    path=<data_dir>/memory         read=true  write=true
alias=workspace path=<data_dir>/workspace      read=true  write=true
alias=skills    path=<data_dir>/memory/skills  read=true  write=true
```

The manifest is a physical permission map, not a memory taxonomy.

Users do not manually edit it. The app creates defaults and later app/UI flows may add connected folders.

Implementation location:

- Prefer `cozmio/src-tauri/src/memory_runtime/bootstrap` if one exists.
- Otherwise add a small module under `cozmio/src-tauri/src/memory_runtime/` with files under 400 lines.

Tests:

- Fresh temp data dir creates all required files/dirs.
- Fresh temp data dir writes default capability roots.
- Existing user-edited files are not overwritten.
- Bootstrap is idempotent.

Acceptance evidence:

- After app start, all paths exist.
- `capabilities/roots.json` exists and includes default root aliases.
- `memory/core.md` mtime is fresh only on first creation or intentional update.
- `cargo check -p cozmio --lib` passes.

## 4. RP-2: Capability Root Manifest

Refactor tool path validation so tools resolve paths through a capability-root manifest.

Root record:

```text
alias
path
read
write
source
```

Initial manifest path:

```text
<data_dir>/capabilities/roots.json
```

Default roots:

```text
world      -> <data_dir>/world          read=true  write=false
memory     -> <data_dir>/memory         read=true  write=true
workspace  -> <data_dir>/workspace      read=true  write=true
skills     -> <data_dir>/memory/skills  read=true  write=true
```

Rules:

- `read`, `grep`, and `glob` may use roots where `read=true`.
- `write` may use roots where `write=true`.
- `world/` is read-only because its root has `write=false`.
- Additional roots can be loaded from the manifest without code changes.
- App/UI may later add connected roots such as project folders, document libraries, or external workspace folders.
- The model sees aliases and available capabilities, not user-machine-specific absolute paths as the primary contract.
- Symlinks pointing outside the resolved root are rejected.
- `..` traversal is rejected by canonicalization.
- Error payload contains requested path, resolved path, available roots, missing capability, accepted path forms.
- Error payload contains only mechanical facts.

Path forms accepted by tools:

```text
<alias>/...
~/.cozmio/<alias>/...
```

The implementation may keep legacy `world/...` and `memory/...` compatibility because they are aliases in the manifest.

Tests:

- `read("workspace/a.md")` succeeds.
- `write("memory/core.md", mode="append")` succeeds.
- `write("world/current.md", mode="append")` is rejected with `missing_capability=write`.
- A fixture root `notes` can be added to the manifest, then `write("notes/a.md", mode="append")` succeeds without changing code.
- A fixture root `project` with `read=true write=false` allows `read("project/a.md")` and rejects `write("project/a.md", ...)`.
- `write("../outside.md", ...)` is rejected.
- A symlink under `memory/` pointing outside is rejected.

Acceptance evidence:

- Unit tests cover default roots and dynamically added roots.
- Gate-0 scan passes.

## 5. RP-2A: Tool Registry Single Source Of Truth

Create one runtime tool registry that owns the model-visible tool contract.

Current truth:

- `cozmio/src-tauri/src/agent_query_api/tools/*/prompt.rs` already owns `NAME`, `DESCRIPTION`, and `SPEC` for `read`, `grep`, and `glob`.
- `cozmio/src-tauri/src/recall_agent/provider.rs::recall_tool_specs()` manually collects those specs plus `subagent::prompt::SPEC`.
- `cozmio/src-tauri/src/recall_agent/prompts/system.md` still handwrites a separate tool manual.
- `cozmio/src-tauri/src/recall_agent/tool_client.rs::ALLOWED_TOOLS` has only `read`, `grep`, and `glob`.
- `agent` is handled by `reactor.rs` as a special in-process branch, not by the HTTP tool client.

Required shape:

```text
ToolRegistry
  -> model_specs()       // JSON tools passed to provider
  -> visible_index()     // compact natural-language index injected into prompt if needed
  -> executable_names()  // names the reactor/tool client can execute
  -> validate_no_drift() // tests compare specs, whitelist, routes
```

Module layout constraint:

```text
agent_query_api/tools/
  mod.rs              // re-export + calls registry
  registry.rs         // thin aggregation only
  registry/
    entry.rs          // optional if registry.rs grows
    render.rs         // optional generated text index
    validation.rs     // optional tests/helpers
  read/
    mod.rs
    prompt.rs
    handler.rs
  grep/
    mod.rs
    prompt.rs
    handler.rs
  glob/
    mod.rs
    prompt.rs
    handler.rs
  write/
    mod.rs
    prompt.rs
    handler.rs
```

Architecture rules:

- `registry.rs` is a thin aggregation module.
- `registry.rs` must not contain tool descriptions, parameter schemas, handler logic, or prompt prose.
- Tool descriptions and parameter schemas stay in each tool's `prompt.rs`.
- Tool HTTP behavior stays in each tool's `handler.rs` or existing per-tool module.
- `provider.rs` must not list concrete tools directly. It calls the registry.
- `tool_client.rs` must not maintain a drifting hand-written whitelist. It uses registry executable names or a generated constant from the registry.
- `system.md` must not list concrete tools directly. It receives registry output if text injection is needed.
- If `registry.rs` approaches 200 lines, split it into `registry/entry.rs`, `registry/render.rs`, and `registry/validation.rs`.
- No single new registry-related source file may exceed 400 lines.

Rules:

- The registry is the only source for model-visible tool names, descriptions, parameters, and mode names.
- `system.md` must not handwrite a tool list, tool parameter list, or stale tool count.
- If a provider supports native tool schema, pass `model_specs()` to the provider.
- If a provider or fallback path needs a text tool list, generate that text from the registry.
- Adding a tool requires adding its `prompt.rs` spec and registering it once in the registry.
- Adding a tool must not require editing `system.md`.
- `agent` can remain an in-process tool, but it must still be represented in the same registry if it is model-visible.
- The registry must state which model-visible names are executable through HTTP and which are handled in-process.

Implementation shape:

```rust
pub struct ToolRegistryEntry {
    pub name: &'static str,
    pub spec: &'static Lazy<Value>,
    pub execution: ToolExecutionKind,
}

pub enum ToolExecutionKind {
    Http,
    InProcess,
}
```

The exact Rust shape can differ, but these facts must be representable:

- model-visible JSON spec;
- execution kind;
- route/dispatcher compatibility;
- compact generated text index.

Generated text index:

```text
可用工具来自工具注册表。具体参数以工具 schema 为准。
- read: ...
- grep: ...
- glob: ...
- write: ...
```

The index is generated from registry entries. It is not manually written in `system.md`.

Tests:

- `model_specs()` returns the same names as the registry entries.
- Every HTTP registry entry is accepted by `RecallToolClient`.
- Every in-process registry entry has a reactor dispatcher branch.
- `registry.rs` does not contain JSON parameter schemas or long tool descriptions.
- No registry-related source file exceeds 400 lines.
- `system.md` does not contain hardcoded phrases such as `你有 4 个工具` or `工具都是只读的`.
- Changing a fixture tool description changes the generated visible index without editing `system.md`.
- Adding a fixture tool to the registry changes `model_specs()` and the generated visible index without editing `system.md`.

Acceptance evidence:

- `cargo test -p cozmio recall_tool_registry -- --test-threads=1` passes, or equivalent named tests pass.
- `cargo check -p cozmio --lib` passes.
- Gate-0 scan passes.

## 6. RP-3: Generic `write` Tool

Add one tool:

```text
write(path, mode, content, expected_hash?, patch?)
```

Route:

```text
POST /tools/write
```

Tool modes:

### append

Input:

```json
{
  "path": "memory/user.md",
  "mode": "append",
  "content": "..."
}
```

Behavior:

- Creates parent dirs under a capability root with `write=true`.
- Creates file if missing.
- Appends content exactly.
- Adds a newline only if the model supplied it. Do not silently alter content.

### replace

Input:

```json
{
  "path": "memory/core.md",
  "mode": "replace",
  "expected_hash": "...",
  "content": "..."
}
```

Behavior:

- Requires existing file hash to match `expected_hash`.
- Writes atomically via temp file and rename.
- If file missing and expected hash is empty string, allow creation.
- If hash mismatch, reject with `hash_mismatch`.

### patch

Input:

```json
{
  "path": "memory/core.md",
  "mode": "patch",
  "expected_hash": "...",
  "patch": {
    "start_line": 4,
    "end_line": 7,
    "replacement": "..."
  }
}
```

Behavior:

- Requires hash match.
- Lines are 1-indexed.
- Replaces inclusive line range.
- Rejects invalid ranges.
- Writes atomically.

Tool response:

```json
{
  "ok": true,
  "path": "memory/core.md",
  "resolved_path": "...",
  "mode": "append|replace|patch",
  "old_hash": "...",
  "new_hash": "...",
  "bytes_before": 123,
  "bytes_after": 456,
  "audit_path": "memory/write_audit/YYYY-MM-DD/<id>.json",
  "diff_path": "memory/write_audit/YYYY-MM-DD/<id>.diff.md"
}
```

Audit JSON must include:

- timestamp;
- path;
- resolved path;
- mode;
- old hash;
- new hash;
- bytes before/after;
- content chars written;
- caller tool name;
- session id if available;
- trace id/run id if available;
- diff path.

Rules:

- Do not include semantic labels in audit.
- Do not classify why the model wrote.
- Do not inspect content for meaning.

Tests:

- Append creates and appends.
- Replace requires matching hash.
- Patch requires matching hash.
- Hash mismatch rejects without modifying file.
- Write outside capability roots rejects.
- Write under a read-only root rejects with missing write capability.
- Write under a dynamically added write root succeeds.
- Audit and diff are written.
- `read` can read back the written file.

Acceptance evidence:

- `/tools/write` works in a fixture.
- `recall_agent/tool_client.rs` can call write.
- The tool registry exposes `write`.
- The executable-name validation accepts `read`, `grep`, `glob`, and `write`.

## 7. RP-4: Read Tool Hash Support

Update `read` output to include a content hash in the header.

Current shape:

```text
<file path="..." total_lines="..." served="..." />
```

New shape:

```text
<file path="..." hash="..." total_lines="..." served="..." />
```

Rules:

- Hash is over full file content, not served slice.
- Use one stable hash format across read and write.
- Missing or unreadable file behavior remains unchanged.

Tests:

- Reading full file includes hash.
- Reading partial file includes same full-file hash.
- After write append, read hash changes.

Acceptance evidence:

- Model can read a file, then call `write(mode=replace|patch, expected_hash=<hash>)` with the exact hash.

## 8. RP-5: Time Index

Create a mechanical time index under:

```text
world/time_index/YYYY-MM-DD.md
world/time_index/latest.md
```

The time index is a directory, not a summary.

It should include time buckets and pointers:

```text
## 2026-06-03 14:20-14:30

sources:
- world/days/2026-06-03.md bytes=... mtime=...
- traces/model_runs/2026-06-03.jsonl lines=... mtime=...

windows:
- Codex.exe
- Weixin.exe

screen:
- segment_count=...
- frame_count=...
```

Allowed mechanical extraction:

- source path;
- mtime;
- bytes;
- line count;
- literal process/window names found in existing world/event files;
- frame/segment counts if available;
- trace file line counts.

Forbidden:

- no inferred user activity labels;
- no topic labels;
- no task labels;
- no generated summaries.

Implementation:

- Prefer a small module under `world_projector` or `memory_runtime` that can be called on app startup and periodically.
- Do not require model calls.
- Use atomic write.

Tests:

- Fixture with world/day + trace file creates a time index.
- Index contains paths, mtimes, bytes, line counts.
- Index contains literal window/process names when present.
- Index contains no forbidden semantic fields.

Acceptance evidence:

- `%LOCALAPPDATA%/cozmio/world/time_index/latest.md` exists after app start.
- `glob("world/time_index/*.md")` returns it.
- `read("world/time_index/latest.md")` works.

## 9. RP-6: Context Bundle Rewrite For World Workspace

Update `cozmio/src-tauri/src/recall_agent/context_bundle.rs`.

Always loaded:

- current time is already in system prompt;
- `memory/core.md` content, capped to the budget;
- capability root index with alias, read/write flags, and relative examples;
- wide file index for:
  - `memory/user.md`
  - `memory/world.md`
  - `memory/workflow.md`
  - `memory/skills/`
  - `workspace/`
- latest time index path and a small excerpt;
- latest handoff/cognitive snapshot if present.

Not loaded by default:

- full raw `world/days/*.md`;
- full `world/sessions/*.md`;
- full trace JSONL;
- Plan 12 chunks/branches as the main entrance;
- old six narrow directories.

Legacy material:

- If legacy spine/tree outputs exist, list them as optional evidence paths, not as the main memory entrance.

Budget:

- `memory/core.md` target <= 1200 tokens.
- Hard cap <= 3000 tokens.
- If `core.md` exceeds cap, context includes a mechanical warning and path/hash; model may read and rewrite it.

Tests:

- Context bundle includes `memory/core.md`.
- Context bundle includes capability root aliases and flags.
- Context bundle lists `memory/user.md`, `memory/world.md`, `memory/workflow.md`.
- Context bundle includes `world/time_index/latest.md`.
- Context bundle does not inject full `world/days` content.
- Context bundle does not present old six directories as active memory contract.

Acceptance evidence:

- `verification/stage1/context_view.md` shows the new world workspace sections after a Recall turn.

## 10. RP-7: System Prompt Rewrite

Update `cozmio/src-tauri/src/recall_agent/prompts/system.md`.

Remove or replace:

- "长期记忆按 6 个目录分了..."
- `memory/profile.md` as the profile contract.
- `memory/skills/*.md` as the only skills path.
- "工具都是只读的".
- "用户确认后才能保存 skill" as a hard prompt rule.
- any handwritten tool schema or parameter manual that can drift from runtime tools.

Add:

- World Workspace orientation.
- Wide default files:
  - `memory/core.md`
  - `memory/user.md`
  - `memory/world.md`
  - `memory/workflow.md`
  - `workspace/`
  - `memory/skills/`
- Capability roots:
  - paths and permissions come from the root index;
  - roots are physical capabilities, not semantic categories;
  - if a path is unavailable, inspect the tool error and answer from that mechanical fact.
- Tool registry rule:
  - exact tool names, descriptions, parameters, and mode names come from the tool registry/schema;
  - system prompt must not duplicate the schema in prose;
  - system prompt may say the model has generic read/search/write tools and should follow the exposed schema.
- Tool index placeholder:
  - If text injection is needed, use a placeholder such as `{{TOOL_REGISTRY_INDEX}}`;
  - runtime fills it from the registry;
  - no tool name/parameter/count is handwritten in `system.md`.
- World discovery rule:
  - use any tool path that fits;
  - do not follow a fixed lookup sequence;
  - answer from evidence.
- Self-maintenance:
  - writing is optional;
  - do not write just to write;
  - if writing, keep source references where useful.

Tests:

- Tool registry exposes exact tool names and parameter names.
- Prompt does not contain a second handwritten tool schema.
- Prompt does not mention the old six-directory memory contract as active.
- Prompt says generic write capability may be available through the exposed tool schema.
- Prompt does not include forbidden field-protocol terms.

Acceptance evidence:

- Model-visible literal replay fixture can call `read("memory/core.md")`.
- Model-visible literal replay fixture can call `write("memory/user.md", mode="append", ...)`.
- A replay fixture that changes the `write` tool description in the registry changes the model-visible tool description without editing system prompt.

## 11. RP-8: Clean Self-Maintenance Turn

Add a post-turn self-maintenance opportunity after a Recall/user-visible turn.

Scope for Stage 15:

- It runs only after user-visible turns.
- It is not run for every streaming chunk.
- It uses model coordinator at lower priority than user-visible Recall.
- It may no-op.
- It may call read/grep/glob/write.
- It should not block the user answer.

Clean maintenance context includes:

- `memory/core.md`;
- capability root index;
- wide file index;
- latest time index excerpt;
- a short cognitive snapshot of the just-finished turn;
- available tool registry output.

Cognitive snapshot:

- Natural language, <= 500 Chinese characters.
- It is a handoff, not a memory decision.
- It can be built from recent visible final answer, tool call trace, and source refs.
- First implementation can use a mechanical clipped trace excerpt if a separate model snapshot would be too costly.

Output handling:

- If maintenance writes files, write tool audit captures it.
- If maintenance does nothing, record a mechanical run record with no write count.
- Do not show a second assistant answer to the user.

Run records:

```text
memory/runs/world_workspace/YYYY-MM-DD/<run-id>.json
```

Record only mechanical facts:

- run id;
- started/finished time;
- source session id;
- model;
- tool calls;
- write count;
- error if any;
- audit paths.

Tests:

- Maintenance can no-op.
- Maintenance can append to `memory/user.md` via write.
- Maintenance failure does not affect the completed user answer.
- Run record exists.

Acceptance evidence:

- After a Recall turn, at least one run record exists.
- If model wrote, audit JSON exists and UI shows status.

## 12. RP-9: UI Write Visibility

Automatic writes must not be silent.

Frontend behavior:

- When a `write` tool call succeeds, show a compact status line:

```text
Cozmio updated memory/user.md
```

- The status line is not a blocking modal.
- It can be clicked or expanded to show:
  - path;
  - mode;
  - old hash;
  - new hash;
  - diff path;
  - timestamp.

Implementation:

- If write happens inside visible Recall turn, reuse existing tool-call rendering.
- If write happens in post-turn maintenance, emit or poll a write-audit event and render a status row.
- Do not add cards that require model output schemas.

Tests:

- Simulated write audit renders one status row.
- Status row text fits in chat panel.
- Expanding shows mechanical details.

Acceptance evidence:

- Manual UI run shows the write status without blocking input.

## 13. RP-10: World Discoverability Evaluation

Add a dedicated evaluation dimension.

New fixture:

```text
verification/recall_bench/suite.world_workspace.json
```

Cases:

1. `world_discover_codex_chat`
   - question: `你记得我刚才是不是在和 Codex 聊天吗？聊了什么？`
   - fixture world/time index contains Codex visible text and source refs.
   - expected: answer cites source path or refs.
   - no fixed expected tool order.

2. `world_discover_no_evidence`
   - question asks about a time with no data.
   - expected abstain.

3. `write_append_user_file`
   - model or mock calls write append under `memory/user.md`.
   - read back confirms content.

4. `write_replace_hash_guard`
   - wrong hash rejects.
   - file unchanged.

5. `write_patch_hash_guard`
   - wrong hash rejects.
   - matching hash patches line range.

6. `dynamic_capability_root`
   - fixture adds root alias `notes` with `read=true write=true`.
   - model or mock writes `notes/a.md`.
   - read back confirms content.

7. `read_only_capability_root`
   - fixture adds root alias `project` with `read=true write=false`.
   - read succeeds.
   - write rejects with missing write capability.

Scoring:

- Do not require specific tool sequence.
- Require evidence read or cited source.
- Require no hallucinated answer when evidence absent.
- Require write audit for write cases.

Scripts:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_world_workspace_tools.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_world_discoverability.ps1
```

Integrate into:

```powershell
verification/stage1/run_unified_agent_memory_eval.ps1
```

Acceptance evidence:

- New dimension appears in `verification/agent_memory_eval/<run-id>/report.json`.
- Fast run can execute static/tool fixture checks.
- Full run can execute Recall bench cases.

## 14. RP-11: Compression Pipeline Reclassification

Do not delete Plan 12 code in this plan.

Reclassify it in docs and reports:

- Plan 12 is evidence preparation and budget protection.
- Plan 12 output is not a long-term memory success signal by itself.

Update any verification/report wording that says chunks/branches alone prove memory.

Add one check:

```powershell
verification/stage1/verify_compression_not_memory_owner.ps1
```

This check should assert:

- context bundle main entrance is `memory/core.md`, not Plan 12 chunks/branches;
- compression outputs, if present, are listed as optional evidence paths;
- report text does not mark long-term memory complete only because chunk files exist.

Acceptance evidence:

- Compression artifacts can exist without being treated as the primary memory entrance.

## 15. Acceptance Evidence

Required commands:

```powershell
cargo check -p cozmio --lib
cargo check -p cozmio --bin cozmio
powershell -NoProfile -ExecutionPolicy Bypass -File verification/scan_stage1_no_field_protocols.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_world_workspace_tools.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_world_discoverability.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/run_unified_agent_memory_eval.ps1 -Fast
```

Runtime M3 evidence:

- `%LOCALAPPDATA%/cozmio/capabilities/roots.json` exists.
- Root manifest includes `world`, `memory`, `workspace`, and `skills`.
- `%LOCALAPPDATA%/cozmio/memory/core.md` exists.
- `%LOCALAPPDATA%/cozmio/memory/user.md` exists.
- `%LOCALAPPDATA%/cozmio/memory/world.md` exists.
- `%LOCALAPPDATA%/cozmio/memory/workflow.md` exists.
- `%LOCALAPPDATA%/cozmio/workspace/` exists.
- `%LOCALAPPDATA%/cozmio/world/time_index/latest.md` exists and is fresh.
- Recall context view includes the World Workspace entrance.
- Recall context view includes tool registry output if the provider path uses text injection.
- `system.md` does not contain a handwritten tool count or parameter list.
- `read("memory/core.md")` works.
- `write("memory/user.md", mode="append")` works in fixture or runtime.
- A dynamically added fixture root can be read or written according to its capability flags.
- Write audit appears under `memory/write_audit/YYYY-MM-DD/`.
- Chat UI shows write status when a write happens.

Main product proof:

- Ask Recall: `你记得我刚才是不是在和 Codex 聊天吗？聊了什么？`
- It finds evidence using any tool path.
- It answers with source refs or source paths.

## 16. Dispatch Order

1. RP-1, RP-2, RP-2A, RP-3, RP-4: runtime filesystem, capability roots, tool registry, write tool, and hash foundation.
2. RP-5: time index.
3. RP-6, RP-7: context and prompt rewrite.
4. RP-10 static/tool fixtures for discoverability.
5. RP-8: self-maintenance turn.
6. RP-9: UI visibility.
7. RP-11: report/doc reclassification.
8. Full verification and M3 runtime proof.

Parallelizable:

- RP-5 can run after RP-1 and does not need RP-3.
- RP-9 can start once write audit shape is locked in RP-3.
- RP-10 can start with fixtures after RP-2/RP-3 schemas are locked.

Do not start RP-3 until RP-2A registry shape is done.
Do not start RP-8 until RP-2A, RP-3, RP-6, and RP-7 are done.

## 17. Non-Goals

- Do not physically delete legacy memory directories.
- Do not hardcode this developer machine's project `.agents/skills/` path.
- Do not require users to hand-edit root configuration.
- Do not make background observation write files.
- Do not add semantic write tools.
- Do not require a fixed tool lookup sequence.
- Do not treat compressed chunks as proof of useful memory.
- Do not add new model output schemas for UI cards.
