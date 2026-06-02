# Cozmio Long-Term Memory Redesign

Date: 2026-06-01

This document replaces the current scattered long-term memory direction for Stage 1. It is a design anchor, not a schema mandate. Implementation must keep Cozmio's semantic boundary: code stores facts, provenance, time, paths, sizes, cursors, and tool results; the model synthesizes meaning from the world it is given.

## Why This Redesign Exists

The current memory system is not merely incomplete. It has multiple competing entrances and no reliable living loop.

Observed runtime state:

- `%LOCALAPPDATA%\cozmio\docs\context\human_context.md` still exists, last modified on 2026-05-06, and its content was copied into `%LOCALAPPDATA%\cozmio\memory\profile.md`.
- `%LOCALAPPDATA%\cozmio\memory\profile.md` is not a clean user profile. It contains a stale note about an old path migration and a one-off Tencent Cloud browsing observation.
- `%LOCALAPPDATA%\cozmio\memory\context_spine.md` says there are no compressed summaries and still directs the model toward raw `world/current.md` and `world/days`.
- `%LOCALAPPDATA%\cozmio\memory\facts`, `lessons`, `procedures`, `preferences`, `decisions`, `open_questions`, and `skills` are present as directories but contain no real memory files.
- `%LOCALAPPDATA%\cozmio\memory_curator\consumption.jsonl` shows the curator fires, but recent runs have `actions: []`, `consumed_traces: []`, and `abstain.reason: no_op_gate`.
- `%LOCALAPPDATA%\cozmio\memory_compaction\latest_execution.json` says `status: failed`, `failure_reason: execution_in_progress`, with no compact summary output.
- `world/days/YYYY-MM-DD.md` can grow into hundreds of KB or MB. These are Bronze/Silver world material, not a default long-term memory prompt.

The design problem is: Cozmio has files that look like memory, but the agent does not have one stable living entrance that is continuously updated, bounded, and useful.

## Reference Patterns

Hermes keeps built-in persistent memory deliberately small: two files, `MEMORY.md` and `USER.md`, both injected at session start with strict character limits. Larger procedural knowledge is not injected by default; skills are discovered as a compact list and loaded only when needed.

Hermes also separates always-on memory from on-demand skills: memory is factual and compact; skills are procedural and may be larger because they cost zero tokens until loaded.

Hermes context files are loaded progressively: startup context is bounded, and subdirectory hints are injected when tool usage makes them relevant.

OpenHuman's public README describes a different but compatible direction: data is canonicalized into small Markdown chunks, scored, folded into hierarchical summary trees, mirrored into a local wiki, and compressed before reaching the LLM. The important lesson is not its exact implementation. The lesson is that raw connected data is not the model entrance; compressed chunks and tree summaries are.

## Runtime Inventory On 2026-06-01

`%LOCALAPPDATA%\cozmio` currently contains many files, but most are not usable long-term memory.

Top-level runtime directories:

- `fact_stream`: 4582 files, about 2.9 GB. Raw/high-frequency facts. Program input, not model memory.
- `screen_memory`: 350 files, about 1.4 GB. Raw/near-raw screen evidence. Program input, not model memory.
- `world`: 10 files, about 6.8 MB. Projected world Markdown/JSONL. Evidence layer, not default long-term memory.
- `memory`: 651 files, about 122 MB. Looks like memory, but mostly `.git`, old traces, databases, and empty directories.
- `memory_curator`: 2 files, about 121 KB. Ledger exists, but recent runs have no memory actions.
- `memory_compaction`: 4 files, about 162 KB. Legacy failed compaction output.
- `memory_protocol`: 44 files, about 28 KB. Old protocol/checkpoint artifacts.
- `docs/context`: 1 Markdown file, last modified on 2026-05-06. Deprecated.

Actual Markdown files outside `.git`:

- `docs/context/human_context.md`: stale legacy file.
- `memory/profile.md`: stale copied profile, not a clean living profile.
- `memory/context_spine.md`: small but command-like and points to raw world files.
- `memory_compaction/latest_run_guide_prompt.md`: legacy prompt artifact, not memory.
- `world/current.md`: current world projection evidence.
- `world/days/*.md`: large raw-ish day projections.
- `world/sessions/*.md`: session projections.

Therefore the practical answer is:

- Cozmio does not currently have a healthy long-term memory corpus.
- It has raw evidence stores, stale migration files, old compaction artifacts, and two small memory-like files.
- The new system must not treat "many files under cozmio" as "many memories".

## Structure Tree

"Structure tree" means a hierarchical memory index built from many small chunks.

It is not a UI tree and not a fixed schema. It is a low-cost recall structure.

The shape is:

```text
Raw events / screen / traces
  -> small chunks with source refs
    -> local summaries for nearby chunks
      -> branch summaries
        -> root living spine
```

Why this works:

- The model does not scan everything.
- The root gives orientation.
- Branch summaries tell the model where to look.
- Leaves keep source refs so the system can verify.
- Local models only process small packets.

Human memory analogy:

- You do not hold every visual frame in working memory.
- You hold cues, associations, and compressed narratives.
- A cue activates a region, then details are retrieved only if needed.

Cozmio equivalent:

- `spine.md` is working continuity.
- `branches/*.md` are associative memory regions.
- chunk/evidence refs are the traceable details.
- grep/search is cue activation.

This is close to the "gene chain" intuition: not one huge summary, but linked compressed units where each unit can point to prior units and evidence. The chain is not a hard workflow. It is a provenance graph of how memory was formed.

## Program Digest Boundaries

The model should not read raw evidence by default. The program should continuously digest raw evidence into memory candidates.

### Program Should Digest

- `fact_stream`: window titles, process names, timestamps, focus changes.
- `screen_memory`: OCR segments, frame refs, segment refs.
- `world/days`: large daily projections.
- `world/sessions`: session-local timelines.
- `traces/model_runs`: tool calls, failures, final answers, token sizes.
- `memory_curator/consumption.jsonl`: whether memory loop is alive.

### Model Should Usually See

- `memory/spine.md`
- branch index
- selected branch files
- selected evidence snippets with source refs
- current short chat context
- world freshness header

### Model Should Not Usually See

- full `world/days/*.md`
- full raw OCR logs
- full screen/video stores
- old `human_context.md`
- `memory_compaction/latest_run_guide_prompt.md`
- database internals
- old trace files unless debugging

The raw world is allowed to exist. It is not allowed to be the main model entrance.

## Cleanup Policy

Do not delete data just because it is old. Delete or quarantine only after the code no longer reads it and the new verifier proves it is not a runtime entrance.

### Safe To Quarantine After Verification

- `%LOCALAPPDATA%\cozmio\docs\context\human_context.md`
- `%LOCALAPPDATA%\cozmio\memory_compaction\*`
- `%LOCALAPPDATA%\cozmio\memory_protocol\*`
- `%LOCALAPPDATA%\cozmio\memory\latest_runtime_recall_admission.json`
- `%LOCALAPPDATA%\cozmio\memory\recall_traces\*` after model run traces are the canonical trace path

Quarantine means move to:

`%LOCALAPPDATA%\cozmio\archive\legacy-YYYY-MM-DD\...`

Only hard-delete after one full verification cycle.

### Do Not Delete

- `fact_stream`
- `screen_memory`
- `world`
- `traces`
- `memory/*.db` until ownership is audited
- `cozmio.log`

These are evidence or runtime state. They may be compacted, expired, or archived, but not casually removed.

## New Shape

Cozmio should have exactly three memory entrances visible to the active Recall agent.

### 1. Living Spine

Path:

`%LOCALAPPDATA%\cozmio\memory\spine.md`

Purpose:

The one always-loaded long-term memory entrance. This is Cozmio's equivalent of "what I know as myself in this world." It must be short enough for local models.

Target size:

4-8 KB at Stage 1. Hard cap 12 KB.

Contains:

- user-facing preferences and stable collaboration facts
- persistent environment facts
- current active projects and their durable constraints
- recent continuity distilled from world/session traces
- pointers to deeper memory branches, with provenance and last-updated timestamps
- freshness status of the world projection

Does not contain:

- raw OCR
- raw day logs
- long chat transcripts
- one-off browsing observations unless they became stable
- stale path migration notes unless still operationally relevant

Update model:

Small, frequent, bounded rewrites. A local model must be able to update it from a small delta packet, not from the whole world.

### 2. Memory Branches

Path:

`%LOCALAPPDATA%\cozmio\memory\branches\*.md`

Purpose:

On-demand deeper memory. Branches are not loaded by default. Recall sees only a compact branch index in the spine and can call tools to inspect branches when a question requires it.

Branch examples:

- `projects/cozmio.md`
- `people/user.md`
- `tools/windows-local.md`
- `procedures/deployment.md`
- `open-threads/stage1-memory.md`

Branch design:

Branches are free-form Markdown. They may have simple frontmatter for mechanical metadata only:

- id
- created_at
- updated_at
- source_refs
- supersedes

No code-owned semantic categories such as "stuck", "task stage", "urgency", or "intent".

Target size:

Each branch should stay below 12 KB. If it grows, the sleep loop rewrites it into a tighter branch plus optional archived evidence links.

### 3. Evidence Vault

Path:

`%LOCALAPPDATA%\cozmio\evidence\...`

Purpose:

Everything raw or near-raw lives here or in existing Bronze stores. It is searchable and citeable, but not a memory entrance.

Includes:

- `world/current.md`
- `world/days/YYYY-MM-DD.md`
- `world/sessions/*.md`
- `fact_stream`
- `screen_memory`
- model run traces
- memory curator traces

Rule:

Recall may search or read evidence only after the Living Spine does not answer the question. Evidence is where the model verifies, not where it lives by default.

## What Happens To Existing Files

### `docs/context/human_context.md`

Deprecated. Do not load. Do not migrate automatically again. Keep a migration tombstone that says this path is ignored.

### `memory/profile.md`

Superseded by `memory/spine.md`. The current content must not be blindly carried forward because it is stale and polluted by old path-debug context.

Migration rule:

Read it once as evidence, ask the curator to extract only durable facts, then write `memory/spine.md`. After that, `profile.md` is no longer a runtime entrance.

### `memory/context_spine.md`

Superseded by `memory/spine.md`. The old file is too command-like and points the model toward raw files first.

### Six empty memory directories

Do not expose these as first-class entrances. Keep only if storage code still needs compatibility, but the model-facing API should show `spine` and `branches`, not six empty shelves.

### `memory_compaction`

Legacy artifact. Do not route Recall through it. If useful code exists, harvest only the mechanical packet-building pieces into the new sleep loop.

## Runtime Consumption Contract

At the start of a Recall turn:

1. Load `memory/spine.md`.
2. Load current short chat session context.
3. Load world freshness header: latest fact stream time, latest screen memory time, latest world projection time.
4. Give the model tools:
   - `read_memory(path)`
   - `grep_memory(query)`
   - `read_world(path)`
   - `grep_world(query)`
5. Do not preload raw day/session/world files unless the user's question explicitly needs recent evidence or the spine points there.

The model should experience this as:

"You are inside Cozmio's local world. This spine is your current continuity. Branches and evidence are rooms you can enter when needed."

It should not experience this as:

"Here is a list of files. Follow these commands."

## Sleep / Dream Loop

The memory loop must be incremental because Cozmio will run local models with small context windows.

### Wake Delta

Runs every 5-20 minutes or after a Recall turn.

Input:

- last cursor
- new world/session trace slice
- new user feedback
- new model run trace summary

Max input:

2-4 KB.

Output:

- optional small patch to `memory/spine.md`
- optional append/update to one branch
- cursor update
- run trace, even if no write happened

### Night Dream

Runs once per day.

Input:

- today's branch changes
- today's world projection summary
- today's failed Recall questions
- today's repeated procedures

Max input:

8-12 KB, built from summaries, not raw world files.

Output:

- rewrite `memory/spine.md` to stay bounded
- compact branches that exceeded size
- propose skill candidates from repeated successful procedures
- archive evidence refs, not evidence text

### Branch Compaction

Triggered when a branch exceeds size cap or has many superseded notes.

Input:

- one branch
- its own source refs
- recent evidence snippets fetched by tool only if needed

Output:

- one rewritten branch
- provenance preserved
- no generated schema cards

## Skill Formation

Skills are not memory facts. Skills are repeatable procedures.

A procedure may become a skill only when all are true:

- the same workflow was performed successfully at least twice
- the steps are reusable beyond one session
- the workflow is about "how to do something", not "what happened"
- failures and verification are known enough to help next time

The sleep loop does not create a structured "skill_draft" card. It writes a plain Markdown proposal under:

`%LOCALAPPDATA%\cozmio\memory\skill_candidates\YYYY-MM-DD-<name>.md`

The user or a later explicit skill-authoring agent can turn it into an actual skill.

At Recall time, skills use progressive disclosure:

- model sees a compact skill index
- model loads one skill only when relevant
- skill reference files load only after the skill is chosen

## Low-Cost Local Model Strategy

Never ask the local memory model to summarize the entire world.

Use cursor-based digestion:

- process new facts since cursor
- cap each packet
- preserve source refs
- let many small updates slowly reshape the spine

Use two model sizes if available:

- small/fast local model for wake delta and branch cleanup
- stronger model only for nightly rewrite or conflict resolution

If only one local model exists, keep all packets small and accept slower memory growth.

## Required Implementation Plan

### RP-1 Runtime Audit Gate

Add a verifier that reports:

- whether `memory/spine.md` exists
- mtime and size of spine
- branch count and largest branch size
- last world projection time
- last fact stream time
- last sleep run time
- last curator write time
- whether deprecated entrances were loaded

Fail Stage 1 if Recall loads `docs/context/human_context.md` or `memory_compaction`.

Also report file topology:

- top-level directory file counts and sizes
- Markdown files outside `.git`
- stale files older than 7 days that are still model-visible
- raw evidence size vs model-visible memory size

### RP-2 Spine Builder

Create `memory/spine.md` from:

- current `profile.md` as evidence only
- current `context_spine.md` as evidence only
- latest world freshness facts
- latest user-approved preferences if any

The first build may be conservative. It should prefer a small living spine over a fake complete profile.

### RP-3 Recall Context Rewrite

Recall startup context must load:

- spine
- current chat context
- world freshness
- compact skill index if any

It must not load raw world/day/session files by default.

### RP-4 Memory Tools

Expose memory tools around the new shape:

- `grep_memory` searches spine and branches
- `read_memory` reads spine or one branch
- evidence tools read world/session/day by explicit path

Tool descriptions must make path forms clear and must not imply deprecated files exist.

### RP-5 Wake Delta Loop

Replace no-op curator behavior with an incremental sleep loop:

- consume new world/session/model trace deltas since cursor
- write a run trace every time
- when no memory write happens, still record which delta was consumed and why it was not durable
- never advance cursor before the consumed packet is recorded

### RP-6 Night Dream Loop

Once daily:

- rewrite spine under cap
- compact overgrown branches
- detect repeated successful procedures and write skill candidate Markdown
- produce a `memory/dreams/YYYY-MM-DD.md` narrative audit for humans

### RP-7 Legacy Entrances Shutdown

Remove or quarantine runtime references to:

- `human_context.md`
- `docs/context`
- `memory_compaction`
- old `profile.md` as direct prompt input
- old `context_spine.md` as direct prompt input

UI labels must stop calling `human_context.md` the stable guide.

### RP-8 Round-Trip Evaluation

A memory feature is complete only when this chain is proven:

1. user/session/world event occurs
2. wake delta consumes it
3. spine or branch changes
4. Recall later loads or searches that memory
5. final answer changes because of it
6. trace shows the path and source refs

### RP-9 Memory Tree Builder

Build a local memory tree from bounded chunks.

Inputs:

- world/session deltas since cursor
- model run summaries
- user feedback

Process:

- split into <= 3k-token chunks
- attach source refs
- score mechanically by recency, access count, and explicit user feedback only
- fold nearby chunks into branch summaries
- update branch index
- update root spine only from branch summaries and durable facts

The scoring layer must not invent semantic intent. If semantic meaning is needed, it is written by the model with source refs.

Outputs:

- `memory/chunks/*.md` or SQLite rows mirrored to Markdown
- `memory/branches/*.md`
- `memory/spine.md`
- `memory/tree_index.json`

### RP-10 Architecture Refactor Gate

The memory redesign must not be implemented by adding more logic into existing giant files.

Current examples that must be split before or during memory rewrite:

- `memory_curator/reactor.rs` is over 1800 lines.
- `memory_curator/storage.rs` is over 1800 lines.
- `recall_agent/reactor.rs` is over 1700 lines.
- `recall_agent/provider.rs` is over 1900 lines.

Target module shape:

- `memory_runtime/spine.rs`
- `memory_runtime/tree.rs`
- `memory_runtime/chunks.rs`
- `memory_runtime/branches.rs`
- `memory_runtime/sleep_loop.rs`
- `memory_runtime/dream_loop.rs`
- `memory_runtime/audit.rs`
- `memory_runtime/tools.rs`

Each module owns one responsibility and stays near the repository file-size standard.

## Success Criteria

- Recall has one stable memory entrance.
- Raw world files are evidence, not default prompt material.
- Memory updates continuously with fresh timestamps.
- Local model packets stay bounded.
- The system can answer "what do you remember about me / this project?" without scanning raw logs first.
- Skill creation emerges from repeated procedures, not from a forced output field.
- Deprecated memory paths are not runtime entrances.

## Sources

- Hermes persistent memory: https://hermes-agent.nousresearch.com/docs/user-guide/features/memory/
- Hermes context files and progressive discovery: https://hermes-agent.nousresearch.com/docs/user-guide/features/context-files
- Hermes context compression engine: https://hermes-agent.nousresearch.com/docs/developer-guide/context-compression-and-caching/
- Hermes skills progressive disclosure: https://hermes-agent.nousresearch.com/docs/guides/work-with-skills/
- OpenHuman README memory tree and token compression description: https://github.com/tinyhumansai/openhuman
