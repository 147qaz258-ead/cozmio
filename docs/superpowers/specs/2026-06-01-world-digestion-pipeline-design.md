# Cozmio World Digestion Pipeline Design

Date: 2026-06-01

This document defines how Cozmio should process the raw world into living memory.
It is not a Recall-only design. The chat page is only one verification surface.
The real target is the whole Agent OS: raw world streams must be continuously
digested into a bounded, traceable, model-consumable inner world.

The core rule remains:

> Code builds physical structure. Models synthesize meaning.

Code may split, index, hash, deduplicate, schedule, trace, and enforce size
budgets. Code must not decide what an event "means" for the user. If a durable
meaning is stored, it is written by a model from evidence and carries source
references.

## Problem

Cozmio currently has the start of a runtime memory contract:

- `%LOCALAPPDATA%\cozmio\memory\spine.md` exists and is fresh.
- `%LOCALAPPDATA%\cozmio\memory\runtime_audit.json` exists and is fresh.
- runtime manifests exist.
- `memory/tree_index.json` is absent because there are no real branches or chunks.

This means the entrance exists, but the digestion loop is not yet alive.

The current failure mode is not "the chat page cannot recall enough." The deeper
failure mode is:

- raw world files are large and noisy;
- old memory files and new memory files coexist;
- compression scaffolding exists, but raw world has not been transformed into
small memory units;
- the model still has to reason from paths such as `world/current.md` and
`world/days/*.md` instead of living inside a prepared memory world;
- current compaction mostly bootstraps or truncates; it does not yet digest
evidence into a tree.

## External Methodology

This design borrows methodology, not implementation, from several public systems.

### Claude Code

Claude Code treats context as a managed resource. Conversation history, tool
results, memories, and project instructions are not one flat file. When context
pressure grows, older material is compacted while recent exchange and useful
state remain available. Project memory is provided through small instruction
files and scoped context rather than by making every raw artifact permanently
visible.

Lesson for Cozmio:

- always-loaded context must be small;
- tool output and raw artifacts must be summarized or dropped from active
  context when they exceed budget;
- a model-visible memory entrance is different from a raw evidence store.

References:

- <https://docs.anthropic.com/en/docs/claude-code/memory>
- <https://docs.anthropic.com/en/docs/claude-code/common-workflows#manage-context>

### Hermes

Hermes keeps persistent memory deliberately small. Its always-on memory is a
compact user/system memory surface, while procedural knowledge is loaded
progressively as skills. Larger history is searched or opened on demand.

Lesson for Cozmio:

- hot memory should be tiny and always readable;
- larger knowledge should live behind indexes and tools;
- skills are not memory blobs; they are procedural files loaded only when useful.

References:

- <https://hermes-agent.nousresearch.com/docs/user-guide/features/memory>
- <https://hermes-agent.nousresearch.com/docs/user-guide/features/skills>

### OpenHuman

OpenHuman's Memory Tree direction is closest to Cozmio's need. It normalizes
connected data into bounded Markdown chunks, stores them locally, scores and
indexes them, and folds them into hierarchical summaries. The important idea is
not "use vectors." The important idea is that raw connected data is transformed
into a local, browsable, bounded memory tree before it becomes useful context.

Lesson for Cozmio:

- raw sources need canonicalization before memory;
- chunks should be bounded, traceable Markdown units;
- a tree can have source-level, topic-level, and global summaries;
- local storage and human-readable Markdown are compatible with model use.

References:

- <https://github.com/tinyhumansai/openhuman>
- <https://raw.githubusercontent.com/tinyhumansai/openhuman/main/gitbooks/features/obsidian-wiki/memory-tree.md>

### RAPTOR

RAPTOR uses embeddings to cluster text chunks, then recursively asks a model to
summarize clusters, producing a tree of higher-level summaries. Embeddings are
not only for search. They can help form the structure that later gets summarized.

Lesson for Cozmio:

- embeddings can help build tree shape;
- model-written summaries should sit above clustered evidence;
- recursive summaries are useful when raw history is too large for a local model.

Reference:

- <https://arxiv.org/abs/2401.18059>

### GraphRAG

GraphRAG extracts entities and relations, builds communities, and summarizes
communities. This is useful when relationships among people, projects, files,
tools, and events matter more than isolated chunks.

Lesson for Cozmio:

- a memory tree can later become a memory graph;
- entity and relation extraction should be model-produced from evidence;
- graph/community summaries are a later stage, not the first working baseline.

Reference:

- <https://microsoft.github.io/graphrag/>

## Design Position

Cozmio should build a World Digestion Pipeline, not a Recall-only memory module.

The pipeline has three layers:

```text
Bronze: raw world evidence
  screen, OCR, windows, sessions, traces, tool output, day projections

Silver: mechanical structure
  canonical packets, source refs, cursors, hashes, token budgets,
  near-duplicate groups, optional embeddings, clusters, tree edges

Gold: model-written memory
  chunks, source summaries, topic summaries, daily/global summaries, spine
```

Only Gold is model-visible by default. Bronze remains available as evidence, but
it is not the normal living context.

## What Vector Search Is For

Vectors are optional in the first runnable version, but they are valid in the
World Digestion Pipeline if they stay in Silver.

Allowed vector uses:

- semantic boundary detection: find where a continuous stream changes topic;
- near-duplicate grouping: collapse repeated OCR frames, repeated logs, and
  repeated tool outputs before model compression;
- cluster formation: group related packets before asking the model to summarize;
- novelty estimation: detect whether a packet is close to existing memory or
  likely belongs in a new branch candidate;
- tree maintenance: decide which branch candidates are close enough to merge;
- compression routing: choose whether a packet goes to a source tree, topic tree,
  or daily digest candidate.

Disallowed vector uses:

- deciding the user's intent;
- deciding that a situation is good, bad, blocked, or important;
- writing durable memory text;
- silently discarding raw evidence;
- replacing provenance.

Vectors answer "what is close to what?" They do not answer "what does this mean?"

## What The Model Is For

Models are required for Gold memory. Code cannot create durable meaning by
filling fields.

Model responsibilities:

- write chunk summaries from bounded evidence packets;
- name natural branches from evidence;
- merge nearby chunk summaries into branch summaries;
- refresh the living spine from branch summaries;
- explain uncertainty in natural language when evidence is thin;
- preserve source references for later verification;
- decide what is worth saying in the memory text.

Code responsibilities:

- collect evidence;
- normalize evidence into bounded packets;
- estimate token size;
- preserve source references;
- hash and deduplicate mechanically;
- optionally compute embeddings;
- schedule small model jobs;
- reject oversized outputs;
- write audit records and traces;
- keep Bronze append-only.

## Target Runtime Shape

The target memory runtime should have these canonical paths:

```text
%LOCALAPPDATA%\cozmio\memory\
  spine.md
  tree_index.json
  branches\
    source\
    topic\
    daily\
  chunks\
    YYYY-MM-DD\
  packets\
    YYYY-MM-DD\
  runs\
    sleep\
    dream\
  vector\
    index.sqlite
    embeddings.sqlite
```

`vector\*` is optional. It must not exist in the first version unless there is a
clear implementation reason and verification can explain its effect.

### Bronze Inputs

The pipeline consumes:

- `world/current.md`
- `world/days/*.md`
- `world/sessions/*.md`
- `traces/model_runs/*.jsonl`
- `fact_stream`
- `screen_memory`
- tool execution traces
- user feedback events

These are not memory files. They are evidence.

### Silver Packets

A packet is a bounded, canonical evidence bundle. It is not a semantic summary.

It may contain:

- packet id;
- time range;
- source paths;
- source refs;
- raw excerpts;
- token estimate;
- content hash;
- parent cursor;
- optional embedding id;
- optional cluster id.

It must not contain model-free semantic labels about the user's state or intent.

Recommended size:

- target: 800-1500 estimated tokens;
- hard cap: 2000 estimated tokens;
- max source refs: 25;
- max wall-clock span: 10 minutes for screen/world streams, unless source is a
  single coherent document or trace.

### Gold Chunks

A chunk is the first model-written memory unit.

Path:

```text
memory/chunks/YYYY-MM-DD/<chunk-id>.md
```

Recommended size:

- target: 300-800 tokens;
- hard cap: 1500 tokens.

Content style:

- natural Markdown;
- no required frontmatter for model expression;
- a small provenance footer is allowed because it is mechanical;
- source refs must be present.

The model should write what happened, what seems durable, and what remains
uncertain. The exact phrasing belongs to the model, not to code.

### Source Branches

Source branches summarize memory by input source.

Examples:

```text
memory/branches/source/screen.md
memory/branches/source/chat.md
memory/branches/source/model-runs.md
memory/branches/source/tools.md
```

Purpose:

- make each raw source digestible;
- keep noisy sources from leaking directly into the living context;
- help debug whether a source is producing useful memory.

Hard cap:

- 2500 estimated tokens per source branch.

### Topic Branches

Topic branches summarize naturally emerging topics.

Examples are model-named, not code-enumerated:

```text
memory/branches/topic/cozmio-stage-1.md
memory/branches/topic/local-model-memory.md
memory/branches/topic/world-digestion-pipeline.md
```

How topics form:

1. packets are grouped by mechanical similarity signals;
2. the model sees bounded evidence and proposes a natural branch name;
3. code stores the branch under a slug derived from that model-written title;
4. branch updates preserve source refs.

Hard cap:

- 2500 estimated tokens per topic branch.

### Daily Branches

Daily branches are day-level digest files.

Path:

```text
memory/branches/daily/YYYY-MM-DD.md
```

Purpose:

- answer "what changed today?";
- give the system a stable day summary without reading `world/days/YYYY-MM-DD.md`;
- feed future dream/global compaction.

Hard cap:

- 2500 estimated tokens per day.

### Living Spine

Path:

```text
memory/spine.md
```

Purpose:

- the only always-loaded long-term memory entrance;
- orient the model to the current living world;
- list the active branches worth opening;
- stay small enough for local models.

Recommended size:

- target: 800-1200 tokens;
- hard cap: 1500 tokens.

The spine should not contain raw world excerpts. It should contain durable,
model-written orientation and branch pointers.

### Tree Index

Path:

```text
memory/tree_index.json
```

Purpose:

- mechanical navigation;
- path, size, updated time, source refs count, recentness, and links;
- no durable semantic prose.

The tree index can include model-written branch titles because titles come from
Gold files. It must not invent meanings on its own.

## Automatic Operation

The pipeline should run automatically. It should not depend on the user opening
the chat page.

### Triggers

The runtime should schedule a small digestion job when any of these happen:

- app startup finds missing `spine.md` or missing runtime audit;
- new Bronze evidence exceeds the packet threshold;
- a session ends;
- the app is idle for a short interval;
- a source branch approaches its cap;
- a topic branch approaches its cap;
- the user explicitly gives feedback that should become future context.

### Execution Budget

The loop must be small-batch by design.

Recommended first budget:

- one active digestion job at a time;
- max 3 packets per cycle;
- max 1 model call for packet-to-chunk per packet;
- max 1 branch update per cycle;
- max 1 spine refresh per cycle;
- stop if model coordinator is busy with user-visible work.

This makes the system compatible with local models and avoids "one giant
nightly compression" as the only path.

## Compression Flow

```text
1. Scan Bronze cursors
2. Build canonical packets
3. Mechanically deduplicate packets
4. Optionally embed packets
5. Group packets into source/topic/daily candidates
6. Ask model to write Gold chunks
7. Ask model to update affected branches
8. Ask model to refresh spine when branch summaries change
9. Write tree_index.json
10. Write run trace and audit
```

Steps 1-5 are Silver. They do not create durable meaning.

Steps 6-8 are Gold. They require a model.

## Model Prompt Contract

The prompt for Gold memory writing should be natural language, not a schema that
forces the model to fill semantic fields.

It should say:

- you are updating Cozmio's memory from evidence;
- use only the provided evidence and previous memory;
- write concise Markdown for future use;
- preserve source references;
- say when evidence is uncertain;
- do not include raw logs unless they are directly useful;
- prefer durable facts, decisions, corrections, and repeated patterns that the
  evidence supports.

It should not say:

- output JSON with semantic fields;
- classify the user's state into fixed categories;
- emit UI cards;
- choose a workflow stage;
- write a fixed recap template.

## File Size Policy

All model-visible Markdown files must be small enough to read.

Recommended limits:

| File kind | Target | Hard cap |
|---|---:|---:|
| `spine.md` | 800-1200 tokens | 1500 tokens |
| Gold chunk | 300-800 tokens | 1500 tokens |
| source branch | 1200-2000 tokens | 2500 tokens |
| topic branch | 1200-2000 tokens | 2500 tokens |
| daily branch | 1200-2000 tokens | 2500 tokens |
| packet prompt input | 800-1500 tokens | 2000 tokens |

No model-visible Markdown file should reach 3000 tokens in Stage 1. The 3000
token number is an emergency upper bound for isolated deep files, not a target.

Token estimation can begin with a conservative character heuristic, but the
verifier must report both character count and estimated token count.

## Handling Existing Raw World

Existing raw files should not be dumped into the model in one job.

Backfill strategy:

1. Start with the most recent day.
2. Process only the newest unconsumed packet window.
3. Write chunks and source/daily branches.
4. Stop after the cycle budget.
5. Resume on the next idle cycle.

This gives the user a living system quickly while older history is digested
gradually.

## What To Do With Current Memory Files

Current memory runtime files should be classified as follows:

- `memory/spine.md`: keep as the living entrance, but shrink target to 1500
  tokens.
- `memory/runtime_audit.json`: keep as audit.
- `memory/tree_index.json`: generate after first branch/chunk exists.
- old `profile.md` and `context_spine.md`: use as evidence only, then quarantine
  after verifier proves the new spine is the only default entrance.
- `memory_compaction/*`: legacy compaction artifacts; quarantine after the new
  pipeline has a successful run trace.
- raw `world/*`: keep as Bronze evidence.

## Verification

The pipeline is not complete because files exist. It is complete when runtime
evidence proves digestion.

Required verification:

1. Create or locate fresh Bronze evidence.
2. Run one automatic digestion cycle without opening the chat page.
3. Confirm at least one packet was consumed.
4. Confirm at least one Gold chunk was written.
5. Confirm one branch was written or updated.
6. Confirm `tree_index.json` lists the chunk and branch.
7. Confirm `spine.md` mentions the branch, not raw world paths as the primary
   instruction.
8. Confirm all model-visible Markdown files are under hard caps.
9. Confirm each Gold memory has source refs back to Bronze.
10. Confirm raw evidence remains available and unchanged.
11. Confirm run trace records model input size, output size, finish reason, tool
    use, output path, and errors if any.

Negative verification:

- The model must not need to read `world/days/*.md` by default to answer what the
  recent world has been about.
- The pipeline must not create fixed UI cards or schema-shaped semantic records.
- The pipeline must not delete Bronze evidence.
- The pipeline must not silently accept oversized model outputs.

## Stage Recommendation

Stage 1 should implement the pipeline without vectors first, unless the current
raw world volume makes duplicate collapse impossible with hashes and source
windows.

Reason:

- the immediate missing piece is automatic digestion, not semantic search;
- non-vector grouping is easier to verify;
- vectors add a second model/runtime dependency;
- a local-model future needs the smallest working baseline first.

Stage 1.5 may add vectors for:

- duplicate collapse across OCR frames;
- topic boundary detection;
- cluster-based topic branch proposal.

When vectors are added, they must remain Silver signals. Gold text remains
model-written.

## Open Design Decisions

These must be locked in the implementation plan:

1. Which Bronze sources are consumed in the first cycle.
2. Where packet cursors are stored.
3. Whether packets are persisted as Markdown, JSONL, or both.
4. Which local or cloud model writes Gold chunks during development.
5. Whether vector storage is deferred or included behind a feature flag.
6. Exact verifier commands for file size, source refs, and branch consumption.

## Final Design Anchor

Cozmio should not have a pile of memory files. It should have a digestion system.

Raw world is the body of evidence.
Silver structure is the nervous wiring.
Gold memory is the model-written inner world.
The living spine is the small part always in awareness.

The system becomes useful when this loop runs automatically and repeatedly:

```text
world happens
  -> evidence is recorded
  -> evidence becomes bounded packets
  -> packets become model-written memory
  -> memory updates the tree
  -> the spine reflects the current living world
```

That is the boundary: continuous world digestion, not code-authored meaning.
