# Stage 1 Plan 10: Runtime Directory Contract And Long-Term Memory Redesign

Date: 2026-06-01

Tier: 2

## Spec Inputs

- `docs/superpowers/specs/2026-06-01-long-term-memory-redesign.md`
- `docs/superpowers/specs/2026-06-01-runtime-data-directory-contract.md`
- Related active baseline: `docs/superpowers/plans/2026-06-01-stage1-09-inhabited-world-and-memory-consumption-plan.md`

## Plan Goal

Turn `%LOCALAPPDATA%\cozmio` from a mixed runtime folder into a documented application data root, and replace the current scattered memory entrances with one bounded living spine, branch memory, chunk/tree index, and evidence-only raw stores.

This plan does not continue the old `human_context.md`, `profile.md`, `context_spine.md`, six empty memory directories, or `memory_compaction` direction as model-facing memory. It creates the first clean runtime contract and memory flywheel that later work can extend.

## Current Truth

### Runtime Data Root

Runtime root: `%LOCALAPPDATA%\cozmio`

Observed on 2026-06-01:

- `fact_stream`: 4614 files, about 2.9 GB, fresh at 2026-06-01 18:11.
- `screen_memory`: 352 files, about 1.4 GB, fresh at 2026-06-01 18:11.
- `world`: 10 files, about 6.8 MB, latest `world/current.md` at 2026-06-01 08:08.
- `memory`: 651 files, about 122 MB, mostly `.git`, DB files, old recall traces, empty directories, and two small md files.
- `memory_curator`: `consumption.jsonl` and `world_cursor.json`; recent runs have `actions: []`, `consumed_traces: []`, `abstain.reason: no_op_gate`.
- `memory_compaction`: 4 files; `latest_execution.json` says `status: failed`, `failure_reason: execution_in_progress`.
- `memory_protocol`: old compaction/synthesis/self_iteration checkpoints.
- `docs/context/human_context.md`: stale legacy file from 2026-05-06.

### Code State

- `cozmio/src-tauri/src/main.rs:719-802` spawns `memory_curator` trigger loop.
- `cozmio/src-tauri/src/main.rs:744-749` still runs `human_context.md -> memory/profile.md` migration.
- `cozmio/src-tauri/src/main.rs:830-858` spawns `fact_stream` and `world_projector`.
- `cozmio/src-tauri/src/recall_agent/context_bundle.rs:73` loads `memory/context_spine.md`.
- `cozmio/src-tauri/src/recall_agent/context_bundle.rs:224` reads `memory/profile.md`.
- `cozmio/src-tauri/src/recall_agent/context_bundle.rs:254` exposes `~/.cozmio/world/current.md`.
- `cozmio/src-tauri/src/recall_agent/context_spine.rs:1` writes the old `memory/context_spine.md` entry point.
- `cozmio/src-tauri/src/recall_agent/context_spine.rs:160` references `profile.md`.
- `cozmio/src-tauri/src/recall_agent/context_spine.rs:180` instructs recent questions to read raw `world/current.md`.
- `cozmio/src-tauri/src/stage1_report.rs:123` reports `context_spine.md`.
- `cozmio/src-tauri/src/memory_curator/reactor.rs:228` writes run digest, but durable memory writes remain empty in runtime data.
- `cozmio/src-tauri/src/memory_curator/tools.rs:248` exposes `read_memory`.
- `cozmio/src-tauri/src/memory_curator/tools.rs:262` exposes `grep_memory`.
- `cozmio/src-tauri/src/agent_query_api/tools/mod.rs:36-40` allows world and memory roots.
- `cozmio/src-tauri/src/agent_query_api/tools/shared/path_validation.rs:57-70` accepts bare `world/` and `memory/` forms.

Large files that must not receive more logic:

- `recall_agent/provider.rs`: 1906 lines.
- `memory_curator/reactor.rs`: 1872 lines.
- `memory_curator/storage.rs`: 1869 lines.
- `recall_agent/reactor.rs`: 1762 lines.
- `memory_curator/trigger_monitor.rs`: 1273 lines.
- `recall_agent/session.rs`: 1007 lines.
- `recall_agent/context_bundle.rs`: 831 lines.

### Worktree State

`git status --short` shows many modified and untracked files from prior Stage 1 work. This plan must be implemented on a clean branch or after the owner commits/stashes existing work. Do not revert these files.

Latest commits:

- `7e2368f5 feat(stage1-plan04): runtime markdown skill store + single profile.md`
- `ab4eea28 @ chore: batch commit — memory flywheel, unified routing, box display, relay, flywheel sync`
- `d25e09a1 @ fix(recall): increase token/step limits to prevent premature 4-round stopping`

## Success Picture

1. The user opens `%LOCALAPPDATA%\cozmio` and every top-level directory has an ownership manifest explaining what it is, whether the model sees it, and how it is cleaned.
2. Recall starts from one living memory entrance: `memory/spine.md`.
3. Recall does not preload full raw `world/days`, raw OCR, videos, old traces, `human_context.md`, `profile.md`, `context_spine.md`, or `memory_compaction`.
4. The memory loop consumes small deltas and updates `spine.md`, branches, chunks, and trace files with fresh timestamps.
5. Old memory artifacts are quarantined only after verifier evidence proves they are not runtime model entrances.
6. A later Recall answer can be traced back to a memory round trip: evidence delta -> chunk/branch/spine update -> Recall consumption -> final answer.
7. Implementation does not add more logic into current giant files.

## Acceptance Evidence

### Directory Contract

- Command: `powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_runtime_data_contract.ps1`
- Expected exit: 0
- Required file evidence:
  - `%LOCALAPPDATA%\cozmio\_cozmio_manifest.json`
  - one `_cozmio_manifest.json` per top-level runtime directory
  - `verification/stage1/runtime_data_contract_report.json`
- Required report facts:
  - each top-level directory has `owner`, `class`, `model_visibility`, `retention`, `cleanup_rule`, `legacy_replacement`, `last_verified_at`
  - `docs/context`, `memory_compaction`, and `memory_protocol` are classified as legacy
  - `fact_stream`, `screen_memory`, and `world` are classified as evidence
  - `memory/spine.md` is the only default model-visible memory file

### Memory Spine And Tree

- Command: `cargo test -p cozmio memory_runtime --lib`
- Expected exit: 0
- Required runtime files after running the app or fixture builder:
  - `%LOCALAPPDATA%\cozmio\memory\spine.md`
  - `%LOCALAPPDATA%\cozmio\memory\branches\`
  - `%LOCALAPPDATA%\cozmio\memory\chunks\`
  - `%LOCALAPPDATA%\cozmio\memory\tree_index.json`
  - `%LOCALAPPDATA%\cozmio\memory\dreams\`
- Required size checks:
  - `spine.md` is <= 12288 bytes
  - each branch md is <= 12288 bytes
  - each chunk is <= 3000 estimated tokens

### Recall Consumption

- Command: `cargo test -p cozmio recall_agent::context_bundle --lib`
- Expected exit: 0
- Required assertions:
  - context bundle contains `memory/spine.md`
  - context bundle contains branch index summary
  - context bundle does not contain `memory/profile.md`
  - context bundle does not contain `memory/context_spine.md`
  - context bundle does not contain `memory_compaction`
  - context bundle does not contain full `world/days`

### Model-Visible Literal Replay Gate

- Command: `cargo test -p cozmio model_visible_memory_literals_replay --lib`
- Expected exit: 0
- Required fixture behavior:
  - literal `memory/spine.md` passed to `read_memory` returns file content
  - literal `memory/branches/projects/cozmio.md` passed to `read_memory` returns file content
  - literal `world/current.md` passed to evidence read tool returns content
  - bad literal returns requested path, resolved path, allowed roots, and accepted path forms

### Memory Flywheel Round Trip

- Command: `powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_memory_tree_roundtrip.ps1`
- Expected exit: 0
- Required report:
  - `verification/stage1/memory_tree_roundtrip_report.json`
- Required report facts:
  - input evidence delta id exists
  - chunk id exists
  - branch path exists
  - spine mtime is later than delta mtime
  - Recall context includes spine
  - Recall tool trace shows `grep_memory` or `read_memory` against branch/chunk
  - final assistant answer exists

### Legacy Quarantine

- Command: `powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_legacy_memory_quarantine.ps1`
- Expected exit: 0
- Required report:
  - `verification/stage1/legacy_memory_quarantine_report.json`
- Required report facts:
  - legacy paths are not loaded by Recall context builder
  - legacy paths are not exposed in system prompt
  - legacy paths are absent from model-visible tool examples
  - archive target exists after quarantine phase

### M1 / M2 / M3

- M1 command: `git -C D:\C_Projects\Agent\cozmio log master --since=2026-06-01 -- docs/superpowers cozmio/src-tauri/src verification/stage1`
- M1 expected: non-empty after merge.
- M2 command: `Select-String -Path cozmio/src-tauri/src/main.rs -Pattern "memory_runtime|spawn_memory|memory_curator|fact_stream|world_projector"`
- M2 expected: startup path includes memory runtime or explicit spine/tree initialization without feature gate.
- M3 command: `powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_memory_runtime_freshness.ps1`
- M3 expected: `memory/spine.md`, `memory/tree_index.json`, `traces/model_runs/YYYY-MM-DD.jsonl`, and runtime manifests have fresh mtimes.

## RP-1: Runtime Data Contract Manifest

**Current Truth**

- Runtime root contains many top-level directories with no owner manifest.
- The app root mixes evidence, model memory candidates, runtime state, traces, and legacy artifacts.
- `docs/superpowers/specs/2026-06-01-runtime-data-directory-contract.md` defines classes A-E.

**Implementation Shape**

Add a new module:

```rust
// cozmio/src-tauri/src/runtime_data_contract/mod.rs
pub mod audit;
pub mod manifest;
pub mod classify;
pub mod report;
```

Core types:

```rust
pub enum RuntimeDataClass {
    ActiveEvidence,
    ModelVisibleMemory,
    RuntimeState,
    TraceAndAudit,
    LegacyArtifact,
}

pub struct RuntimeManifest {
    pub owner: String,
    pub class: RuntimeDataClass,
    pub model_visibility: String,
    pub retention: String,
    pub cleanup_rule: String,
    pub legacy_replacement: Option<String>,
    pub last_verified_at: String,
}
```

Create static classification for current top-level folders:

- `fact_stream`: owner `fact_stream`, class `ActiveEvidence`, model visibility `never_default`.
- `screen_memory`: owner `screen_memory`, class `ActiveEvidence`, model visibility `never_default`.
- `world`: owner `world_projector`, class `ActiveEvidence`, model visibility `evidence_only`.
- `memory`: owner `memory_runtime`, class `ModelVisibleMemory`, model visibility `spine_default_branches_on_demand`.
- `memory_curator`: owner `memory_runtime`, class `TraceAndAudit`, model visibility `audit_only`.
- `memory_compaction`: owner `legacy_memory_v1`, class `LegacyArtifact`, replacement `memory/spine.md + memory/branches`.
- `memory_protocol`: owner `legacy_memory_v1`, class `LegacyArtifact`, replacement `traces/model_runs + memory_runtime`.
- `docs`: owner `legacy_context`, class `LegacyArtifact`, replacement `memory/spine.md`.
- `recall_agent`: owner `recall_agent`, class `TraceAndAudit`, replacement `traces/model_runs`.
- `traces`: owner `model_run_trace`, class `TraceAndAudit`, canonical.
- `cozmio`: owner `agent_query_api`, class `RuntimeState`.
- `verification`: owner `verification`, class `TraceAndAudit`.
- remaining observed legacy folders map to `LegacyArtifact`.

Write manifests:

- `%LOCALAPPDATA%\cozmio\_cozmio_manifest.json`
- `%LOCALAPPDATA%\cozmio\<top-level>\_cozmio_manifest.json`

**Key Path Tracing**

```
app start / verifier command
  -> runtime_data_contract::audit_runtime_root(data_dir)
  -> classify each top-level entry
  -> write root manifest + child manifests
  -> write verification/stage1/runtime_data_contract_report.json
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| New folder appears without contract | `verify_runtime_data_contract.ps1` exits 1 |
| Legacy folder marked active by accident | report asserts legacy folders match allowlist |
| Runtime state exposed to model | report checks model_visibility for `cozmio`, db, WAL paths |

**Acceptance Evidence**

- [ ] `verify_runtime_data_contract.ps1` exits 0.
- [ ] Root manifest exists.
- [ ] Every current top-level folder has child manifest.
- [ ] Report classifies `memory_compaction`, `memory_protocol`, `docs/context` as legacy.

## RP-2: Memory Runtime Module Skeleton

**Current Truth**

- No `memory_runtime` module exists.
- `context_compactor`, `daily_context_summary`, `memory_curator`, and `recall_agent/context_spine.rs` contain overlapping memory concepts.
- `memory_curator/reactor.rs` and `memory_curator/storage.rs` are over 1800 lines.

**Implementation Shape**

Add:

```rust
// cozmio/src-tauri/src/memory_runtime/mod.rs
pub mod paths;
pub mod spine;
pub mod branch;
pub mod chunk;
pub mod tree_index;
pub mod audit;
pub mod sleep_loop;
pub mod dream_loop;
pub mod tools;
```

Module responsibilities:

- `paths.rs`: all canonical memory paths.
- `spine.rs`: build/read/write bounded `memory/spine.md`.
- `branch.rs`: read/write bounded branches.
- `chunk.rs`: create chunks with source refs.
- `tree_index.rs`: mechanical branch/chunk index.
- `audit.rs`: topology and freshness checks.
- `sleep_loop.rs`: small delta digestion.
- `dream_loop.rs`: daily compaction.
- `tools.rs`: memory tool handlers for spine/branches/chunks.

Canonical paths:

```rust
memory/spine.md
memory/branches/
memory/chunks/
memory/tree_index.json
memory/skill_candidates/
memory/dreams/
memory/runtime_audit.json
```

Compatibility:

- Do not remove `memory_curator` in this RP.
- Do not delete `profile.md` or `context_spine.md` in this RP.
- New code reads old files only as migration evidence through an explicit migration function.

**Key Path Tracing**

```
memory_runtime::ensure_dirs(data_dir)
  -> creates canonical dirs
  -> writes runtime_audit.json
  -> no model call
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| New module silently unused | M2 check requires startup invocation |
| Logic added to giant files | file-size scan rejects net new large logic in listed files |
| Old files become direct runtime source | migration tests assert old files are evidence-only |

**Acceptance Evidence**

- [ ] `cargo test -p cozmio memory_runtime --lib` exits 0.
- [ ] `memory_runtime::paths` tests cover every canonical path.
- [ ] `runtime_audit.json` fixture includes canonical dirs and old files as evidence-only.

## RP-3: Spine Builder And First Migration

**Current Truth**

- `memory/profile.md` contains stale path-migration and browsing observation content.
- `memory/context_spine.md` points model toward raw `world/current.md` and `world/days`.
- `main.rs:744-749` migrates `human_context.md` to `memory/profile.md`.

**Implementation Shape**

Implement `memory_runtime::spine`:

```rust
pub struct SpineBuildInput {
    pub previous_spine: Option<String>,
    pub profile_evidence: Option<String>,
    pub context_spine_evidence: Option<String>,
    pub world_freshness: WorldFreshnessFacts,
    pub branch_index: BranchIndexSummary,
}

pub fn build_initial_spine(input: SpineBuildInput) -> String;
pub fn write_spine_atomic(data_dir: &Path, content: &str) -> Result<PathBuf, String>;
pub fn validate_spine(content: &str) -> Result<(), SpineValidationError>;
```

Validation:

- <= 12288 bytes.
- Contains source section with mechanical refs.
- Contains freshness facts.
- Does not contain `human_context.md`.
- Does not contain `memory_compaction`.
- Does not contain full raw world/day content.

Migration:

- Read `profile.md` and `context_spine.md` once as evidence.
- Extract durable path-independent facts only by deterministic filter in first implementation:
  - keep lines with explicit file/path runtime facts only in a migration note section.
  - do not infer user personality or preferences.
- Write `memory/spine.md`.
- Record migration in `memory/runtime_audit.json`.

Disable direct migration to profile:

- Replace `main.rs:744-749` migration call with memory_runtime bootstrap.
- Keep old function for tests or mark legacy, but do not call it at startup.

**Key Path Tracing**

```
app start
  -> memory_runtime::bootstrap(data_dir)
  -> ensure dirs
  -> read old profile/context_spine as evidence
  -> write memory/spine.md
  -> write runtime_audit.json
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Polluted profile copied into spine | spine validation rejects `docs/context`, `human_context`, Tencent one-off text unless source-only |
| Spine grows beyond local model budget | byte-size test and verifier reject > 12288 bytes |
| Startup still writes profile | code grep for `migrate_human_context_to_profile(` in `main.rs` returns no hit |

**Acceptance Evidence**

- [ ] `cargo test -p cozmio spine --lib` exits 0.
- [ ] `memory/spine.md` exists in runtime fixture.
- [ ] `Select-String -Path cozmio/src-tauri/src/main.rs -Pattern "migrate_human_context_to_profile"` returns no runtime call.
- [ ] `verify_memory_runtime_freshness.ps1` sees fresh `spine.md`.

## RP-4: Branch, Chunk, And Tree Index

**Current Truth**

- Empty directories under `memory/facts`, `lessons`, `procedures`, `preferences`, `decisions`, `open_questions`, `skills` create visual clutter but no durable memory.
- OpenHuman-style tree is not implemented.
- `memory_curator` writes ledger/digest but not a usable memory tree.

**Implementation Shape**

Implement:

```rust
pub struct MemoryChunk {
    pub id: String,
    pub created_at: String,
    pub source_refs: Vec<String>,
    pub body: String,
    pub token_estimate: u32,
}

pub struct MemoryBranch {
    pub path: PathBuf,
    pub updated_at: String,
    pub source_refs: Vec<String>,
    pub body: String,
}

pub struct TreeIndex {
    pub generated_at: String,
    pub spine_path: String,
    pub branches: Vec<BranchIndexEntry>,
    pub chunks: Vec<ChunkIndexEntry>,
}
```

Chunking:

- Input is a bounded delta packet from world/session/model traces.
- Each chunk is <= 3000 estimated tokens.
- Chunk content is free-form Markdown plus mechanical frontmatter.
- Scoring uses mechanical facts only: recency, access count, explicit user feedback, source count.

Branching:

- Stage 1 branch paths:
  - `memory/branches/projects/cozmio.md`
  - `memory/branches/people/user.md`
  - `memory/branches/open-threads/stage1-memory.md`
  - `memory/branches/procedures/local-development.md`
- Branch body is free-form Markdown.
- Frontmatter fields are mechanical: id, created_at, updated_at, source_refs, supersedes.

Tree index:

- `memory/tree_index.json` contains path, mtime, byte size, source refs, access count.
- No code-owned semantic intent field.

**Key Path Tracing**

```
world/session/model trace delta
  -> memory_runtime::chunk::build_chunks
  -> memory_runtime::branch::update_branch
  -> memory_runtime::tree_index::write_index
  -> memory_runtime::spine::refresh_branch_index_section
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Code introduces forbidden semantic labels | Gate-0 scan exits 1 |
| Branches become fixed schema cards | plan verifier scans for banned field protocols |
| Tree exists but Recall cannot use it | RP-6 context tests require branch index in Recall context |

**Acceptance Evidence**

- [ ] `cargo test -p cozmio memory_runtime::chunk memory_runtime::branch memory_runtime::tree_index --lib` exits 0.
- [ ] `memory/tree_index.json` exists with branch and chunk entries in fixture.
- [ ] Gate-0 scan exits 0.

## RP-5: Sleep Delta Loop

**Current Truth**

- `memory_curator/consumption.jsonl` shows triggers but no durable actions.
- Recent records have `consumed_traces: []`.
- `memory_curator/reactor.rs` is giant and prompt/gate heavy.

**Implementation Shape**

Implement `memory_runtime::sleep_loop` as a bounded delta consumer.

Inputs:

- `memory_runtime/sleep_cursor.json`
- new `world/sessions/*.jsonl` lines since cursor
- new `traces/model_runs/YYYY-MM-DD.jsonl` lines since cursor
- latest world freshness facts

Packet caps:

- max 4096 chars raw delta text
- max 25 source refs
- max 1 model call per run in Stage 1

Outputs:

- chunks
- branch update
- spine update
- `memory/sleep_runs/YYYY-MM-DD/<run_id>.json`
- `traces/model_runs/YYYY-MM-DD.jsonl` model_run entries with `function_area=memory_runtime.sleep_loop`

No-op rule:

- A no-write run still records consumed cursor range, source refs, input size, and no-write reason as mechanical facts.
- Cursor advances only after sleep run record is written.

**Key Path Tracing**

```
trigger tick / post-Recall hook
  -> load sleep_cursor
  -> collect bounded deltas
  -> model synthesizes memory update from packet
  -> write chunk/branch/spine
  -> write sleep run trace
  -> advance cursor
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Loop wakes but consumes nothing | sleep run report requires consumed source refs count |
| Cursor advances before durable record | test kills run before write and asserts cursor unchanged |
| Local model receives huge packet | packet cap test rejects > 4096 chars |

**Acceptance Evidence**

- [ ] `cargo test -p cozmio memory_runtime::sleep_loop --lib` exits 0.
- [ ] `verify_memory_tree_roundtrip.ps1` exits 0.
- [ ] Runtime `memory/sleep_runs/...json` exists and cursor advanced after record write.

## RP-6: Dream Loop And Skill Candidates

**Current Truth**

- `memory_compaction` tried to produce stable guide and failed.
- `memory_protocol` contains old compaction/synthesis checkpoints.
- No current path produces skill candidates from repeated successful procedures.

**Implementation Shape**

Implement `memory_runtime::dream_loop`.

Trigger:

- daily wall-clock run.
- manual command for verification.

Inputs:

- today's sleep run summaries
- branch mtimes and sizes
- access counts from tree index
- explicit user feedback facts
- model run failures and successful final answers from trace summaries

Outputs:

- rewritten bounded `memory/spine.md`
- compacted branch files over 12288 bytes
- `memory/dreams/YYYY-MM-DD.md`
- `memory/skill_candidates/YYYY-MM-DD-<slug>.md`

Skill candidate rule:

- candidate is plain Markdown.
- candidate source refs point to repeated successful procedure traces.
- candidate is not loaded by default.
- candidate does not become an installed skill in this RP.

**Key Path Tracing**

```
daily trigger / manual verifier
  -> read sleep summaries + tree index
  -> compact spine and branches
  -> write dream narrative audit
  -> write skill candidate md for repeated successful procedures
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Dream loop recreates old stable-guide protocol | grep rejects `run_guide` output as runtime memory target |
| Skill becomes field protocol | candidate scanner rejects `skill_draft` and fixed cards |
| Daily input too large | test enforces summary-only input cap |

**Acceptance Evidence**

- [ ] `cargo test -p cozmio memory_runtime::dream_loop --lib` exits 0.
- [ ] Manual dream command writes `memory/dreams/YYYY-MM-DD.md`.
- [ ] Skill candidate fixture is plain Markdown with source refs.

## RP-7: Recall Context Rewrite

**Current Truth**

- `context_bundle.rs` loads `context_spine.md` and `profile.md`.
- `context_bundle.rs` mentions `world/current.md` as a primary visible path.
- Stage 1 report still reports `context_spine.md`.

**Implementation Shape**

Modify context builder:

- Default load:
  - `memory/spine.md`
  - branch index summary from `memory/tree_index.json`
  - short current chat/session context
  - world freshness header
  - latest memory runtime audit summary
- Tool-visible examples:
  - `read_memory("memory/spine.md")`
  - `grep_memory("...")`
  - `read_memory("memory/branches/projects/cozmio.md")`
  - evidence read for `world/current.md`
- Remove default references:
  - `memory/profile.md`
  - `memory/context_spine.md`
  - `memory_compaction`
  - `docs/context/human_context.md`

Stage 1 report:

- Replace `context_spine_path` with `spine_path`.
- Add `tree_index_path`, `branch_count`, `chunk_count`, `sleep_last_run`, `dream_last_run`.

**Key Path Tracing**

```
chat input
  -> recall_send_message
  -> build_context_bundle_for_session
  -> memory_runtime::spine::read
  -> memory_runtime::tree_index::summary
  -> model sees spine + branch index + tools
  -> model chooses memory/evidence tool
  -> final assistant answer
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Old files remain in prompt | context bundle tests reject old path substrings |
| Raw world still default-loaded | bundle byte scan rejects `world/days` content |
| Model-visible path fails tool | literal replay test calls every visible path |

**Acceptance Evidence**

- [ ] `cargo test -p cozmio recall_agent::context_bundle --lib` exits 0.
- [ ] `cargo test -p cozmio model_visible_memory_literals_replay --lib` exits 0.
- [ ] `verify_inhabited_context.ps1` exits 0 after being updated to spine.

## RP-8: Memory Tools For Spine, Branches, Chunks

**Current Truth**

- Existing `read_memory` and `grep_memory` live in `memory_curator/tools.rs`.
- Agent query read/grep tools allow world and memory root access.
- Old memory directories are empty and do not map to the new tree.

**Implementation Shape**

Move model-facing memory tools to `memory_runtime::tools` or wrap current handlers:

- `read_memory(path)`
  - accepted: `memory/spine.md`, `memory/branches/...`, `memory/chunks/...`
  - rejected: `memory_compaction/...`, `memory_protocol/...`, `docs/context/...`
- `grep_memory(query, scope)`
  - scope values: `spine`, `branches`, `chunks`, `all_memory`
  - default scope: `spine_and_branches`
- `list_memory_branches()`
  - returns branch paths, byte size, updated_at, source ref count.
- `read_evidence(path)`
  - accepted evidence roots: `world`, selected trace paths by explicit path.

Tool errors return:

- requested_path
- resolved_path
- allowed_roots
- accepted_path_forms
- data_class

**Key Path Tracing**

```
model tool call
  -> tool schema
  -> path validation
  -> memory_runtime::tools
  -> read spine/branch/chunk
  -> tool result with mechanical source facts
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Tool exposes legacy artifact | tool tests reject legacy paths |
| Tool hides useful error facts | bad path test asserts requested/resolved/allowed/forms |
| Memory and evidence roots blur | read_memory rejects `world/current.md`; read_evidence accepts it |

**Acceptance Evidence**

- [ ] `cargo test -p cozmio memory_runtime::tools --lib` exits 0.
- [ ] Literal replay gate exits 0.
- [ ] Bad path fixture includes requested/resolved/allowed/forms.

## RP-9: Legacy Quarantine Command

**Current Truth**

- Legacy artifacts exist in runtime root.
- Some code and UI still mention `human_context.md`.
- Hard delete is not accepted before runtime proof.

**Implementation Shape**

Add command/script:

- `verification/stage1/verify_legacy_memory_quarantine.ps1`
- optional Tauri/internal command: `runtime_data_contract::quarantine_legacy(data_dir, dry_run)`

Dry-run output:

- legacy path
- classification
- code reference count from static scan
- runtime model-visible reference count from context bundle report
- action: keep, quarantine, blocked

Quarantine target:

`%LOCALAPPDATA%\cozmio\archive\legacy-YYYY-MM-DD\...`

Eligible first wave after checks:

- `docs/context`
- `memory_compaction`
- `memory_protocol`
- `content-store`
- `shadow-mode`

Blocked until later:

- `fact_stream`
- `screen_memory`
- `world`
- `memory/*.db`
- `cozmio.log`

**Key Path Tracing**

```
verify_legacy_memory_quarantine.ps1
  -> static code scan
  -> context bundle scan
  -> manifest class check
  -> dry-run report
  -> optional quarantine move only for unreferenced legacy
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Live runtime file moved | dry-run checks mtime and class before move |
| Code still reads legacy path | static scan blocks move |
| User data deleted | first implementation moves to archive only |

**Acceptance Evidence**

- [ ] Dry-run report exists.
- [ ] Legacy folders with code refs are marked blocked.
- [ ] Eligible legacy folders move only with `-Apply`.
- [ ] No hard delete command exists in first implementation.

## RP-10: Verification Suite And Stage Report

**Current Truth**

- `verification/last_result.json` says Plan 09 is `pass_static_runtime_pending`.
- Existing verification scripts cover world liveness, inhabited context, memory flywheel, model trace, and world freshness.
- Stage report still speaks in terms of `context_spine.md`.

**Implementation Shape**

Add scripts:

- `verification/stage1/verify_runtime_data_contract.ps1`
- `verification/stage1/verify_memory_runtime_freshness.ps1`
- `verification/stage1/verify_memory_tree_roundtrip.ps1`
- `verification/stage1/verify_legacy_memory_quarantine.ps1`
- update `verification/scan_stage1_no_field_protocols.ps1` to include new banned legacy entrances in model context.

Update report:

- `verification/stage1/report.json`
- `verification/last_result.json`
- `feature_list.json`
- `claude-progress.txt`

Report fields:

- runtime_contract_pass
- spine_path
- spine_mtime
- spine_size_bytes
- branch_count
- chunk_count
- tree_index_mtime
- sleep_last_run
- dream_last_run
- legacy_model_visible_refs_count
- raw_world_default_loaded
- roundtrip_pass

**Key Path Tracing**

```
implementation
  -> unit tests
  -> ps1 verification scripts
  -> verification/stage1/report.json
  -> verification/last_result.json
  -> feature_list.json
  -> claude-progress.txt
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Static pass without runtime proof | last_result stays runtime pending until M3 fresh files exist |
| Old report hides spine failure | new report fails missing spine/tree fields |
| Feature list claims complete too early | status must be `pass_static_runtime_pending` until M3 |

**Acceptance Evidence**

- [ ] All new verification scripts exit 0 in fixture mode.
- [ ] `verification/last_result.json` updated with Plan 10 result.
- [ ] `feature_list.json` has Plan 10 feature entry.
- [ ] `claude-progress.txt` contains next session handoff.

## RP-11: Architecture Guard

**Current Truth**

- Multiple core files exceed the repository 400-line guidance.
- New memory logic added to current giant files increases future failure risk.

**Implementation Shape**

Add file-size guard for touched files:

- script: `verification/stage1/verify_memory_architecture_guard.ps1`
- fail if new `memory_runtime` modules exceed 400 lines except tests.
- fail if Plan 10 adds more than 80 non-test lines to:
  - `memory_curator/reactor.rs`
  - `memory_curator/storage.rs`
  - `recall_agent/reactor.rs`
  - `recall_agent/provider.rs`
  - `recall_agent/context_bundle.rs`

Allowed modifications to giant files:

- narrow wiring calls
- imports
- removal of old path references
- delegating to `memory_runtime`

**Key Path Tracing**

```
git diff
  -> line delta by file
  -> guard report
  -> block plan completion when giant files absorb new module logic
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| New design becomes another giant file patch | architecture guard exits 1 |
| Tests bypass file-size rule | guard scans non-test modules separately |
| Delegation not wired | M2 and RP-10 report fail |

**Acceptance Evidence**

- [ ] `verify_memory_architecture_guard.ps1` exits 0.
- [ ] New `memory_runtime` source files stay near module boundaries.
- [ ] Giant-file diff report lists only wiring/removal/delegation.

## Required Execution Order

1. RP-1 Runtime Data Contract Manifest.
2. RP-2 Memory Runtime Module Skeleton.
3. RP-3 Spine Builder And First Migration.
4. RP-4 Branch, Chunk, And Tree Index.
5. RP-8 Memory Tools For Spine, Branches, Chunks.
6. RP-7 Recall Context Rewrite.
7. RP-5 Sleep Delta Loop.
8. RP-6 Dream Loop And Skill Candidates.
9. RP-9 Legacy Quarantine Command.
10. RP-10 Verification Suite And Stage Report.
11. RP-11 Architecture Guard.

Parallel work:

- RP-1 and RP-2 can run in parallel after this plan is approved.
- RP-4 and RP-8 can run in parallel after RP-2 path types land.
- RP-5 and RP-6 cannot start until RP-4 is merged.
- RP-7 cannot finish until RP-3 and RP-8 pass literal replay.
- RP-9 cannot move files until RP-7 and RP-10 prove no legacy model visibility.

## Forbidden Implementation Moves

- Do not make raw `world/days` a default model context.
- Do not load `human_context.md`, `profile.md`, `context_spine.md`, `memory_compaction`, or `memory_protocol` as default model memory.
- Do not introduce card protocols such as `recap_card`, `page_anchor`, `flow_candidate`, `skill_draft`.
- Do not add code-owned semantic labels listed in AGENTS.md forbidden fields.
- Do not hide old paths by deleting them before verifier proof.
- Do not put new memory runtime logic inside current giant reactor/provider files.
- Do not make fixed fields determine user-facing semantic output.

## Verification Commands

Run after implementation:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File verification/scan_stage1_no_field_protocols.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_runtime_data_contract.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_memory_runtime_freshness.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_memory_tree_roundtrip.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_legacy_memory_quarantine.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_memory_architecture_guard.ps1
```

Run Rust checks:

```powershell
cd cozmio
cargo test -p cozmio memory_runtime --lib
cargo test -p cozmio recall_agent::context_bundle --lib
cargo test -p cozmio model_visible_memory_literals_replay --lib
cargo check -p cozmio --lib
cargo check -p cozmio --bin cozmio
```

Runtime M3 check:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_memory_runtime_freshness.ps1
```

## Done Definition

Plan 10 is complete only when:

- `memory/spine.md` is fresh and <= 12288 bytes.
- `memory/tree_index.json` is fresh and references at least one branch or chunk in fixture/runtime verification.
- Recall context loads spine and branch index, not old profile/context spine.
- Literal replay gate proves every model-visible path works through tools.
- Memory round-trip report proves delta -> chunk/branch/spine -> Recall consumption -> final answer.
- Legacy quarantine verifier proves old paths are not model-visible.
- Runtime directory manifests exist for all top-level folders.
- Architecture guard exits 0.
- M1/M2/M3 evidence exists.
- `verification/last_result.json`, `feature_list.json`, and `claude-progress.txt` are updated.

## A-F Self Review

- A. Spec input complete: yes, two specs are listed at the top.
- B. Current Truth grounded: yes, runtime audit and code paths are recorded with files and lines.
- C. Data flow closed: yes, every RP traces input to output.
- D. Risk mapped: yes, every RP has Risk -> Detection.
- E. Open wording cleared: yes, no decision is left to implementation preference.
- F. Verification mechanical: yes, every success path has command, file, report, or mtime evidence.
