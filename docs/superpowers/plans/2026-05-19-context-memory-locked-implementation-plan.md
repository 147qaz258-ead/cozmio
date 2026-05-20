# Context Memory Locked Implementation Plan

Date: 2026-05-19
Status: Locked draft for implementation sequencing
Design anchor: `docs/superpowers/specs/2026-05-19-cozmio-context-memory-operating-design.md`
Previous plan superseded by this lock: `docs/superpowers/plans/2026-05-19-context-memory-operating-plan.md`

## 0. Locked Direction

Cozmio's core product is:

> A local Task Context layer that records factual work traces, compiles them into provenance-rich context, and lets an agent propose the next step for user confirmation.

Cozmio should not compete by rebuilding every advanced primitive:

- Do not rebuild a production vector database if Qdrant/LanceDB already solves the storage/index problem.
- Do not rebuild full desktop capture/search if screenpipe can serve as a local source adapter.
- Do not rebuild a container desktop executor if Bytebot can be used as an external executor.
- Do not rebuild temporal graph memory from scratch if Graphiti is good enough as an optional sidecar.
- Do not copy a memory API blindly if Mem0's model-side extraction would violate Cozmio's semantic boundary.

Cozmio owns the layer they do not own:

> current task brief, latest amendment priority, evidence provenance, proposal-before-action, and user-confirmed memory promotion.

2026-05-20 direction update:

> Open-source reuse does not mean adding every dependency. The default is to
> borrow the mechanism and implement it locally with Cozmio's existing
> lightweight stack. Add a heavy dependency only after RP-8 real runtime eval
> proves the current local path is the bottleneck.

Decision record:
`docs/superpowers/plans/2026-05-20-lightweight-open-source-idea-adoption.md`

## 1. Current Truth

### 1.1 Already done

- Observer prompt context has source labels and better semantic boundary.
- Raw foreground/popup/action observations are no longer directly admitted as memory prompt material.
- Memory retrieval health is visible in StatusPanel.
- FTS query escaping was fixed for window-title/process strings.
- Runtime recall trace exists and can be audited.
- Test trace pollution into runtime recall traces was fixed.
- Recall 98% is not proven and must not be claimed.
- Design anchor exists for Task Context and multi-source factual memory.

### 1.2 Still not done

- No unified factual EvidenceEnvelope across sources.
- No Task Context file protocol.
- No context compiler that prioritizes current brief/amendments over old memory.
- No task proposal queue with accept/edit/reject/defer.
- No completed memory lifecycle: Draft/Active/Superseded/Rejected/Expired/Archived.
- No robust multi-source source registry for links, files, logs, transcripts, command outputs.
- Vector provider health is visible, but vector usefulness is not proven.
- Runtime route health has not been re-audited on fresh post-fix desktop traces.
- 98% target has no 50-case labeled dataset.
- Consolidation/model-call contention is still a runtime stability risk.

### 1.3 User constraints

- Code cannot decide semantics.
- Code cannot use fields like user intent, task stage, stuck, important, relevant as truth.
- Vector model cannot be the final judge of what is useful.
- More information sources are required, but source expansion must not create prompt flooding.
- Current user amendments must override old stable memory.
- The system should ask/offer proposals before adding work to task state.

## 2. Open-Source Reuse Matrix

| Area | Candidate | Source | Adopt decision | Why |
|---|---|---|---|---|
| Desktop capture and searchable raw activity | screenpipe | https://github.com/screenpipe/screenpipe | Use as optional source adapter first, not core rewrite | Mature local screen/audio/accessibility/OCR capture, REST/MCP API, permissions. Can instantly broaden information sources. Cozmio should ingest its records as factual evidence instead of rebuilding all capture features now. |
| Temporal graph memory | Graphiti / Zep | https://github.com/getzep/graphiti | Optional sidecar after Task Context exists | Strong for time-valid facts, provenance, supersession, hybrid semantic+keyword+graph retrieval. Heavy Python/graph dependency and structured-output model requirements mean it should not be first slice. |
| Memory API / memory operation layer | Mem0 | https://github.com/mem0ai/mem0 | Borrow API concepts; do not blindly drop in as primary memory yet | Mature memory layer with multi-level memory, entity linking, BM25+semantic+entity retrieval and eval framework. Automatic extraction/update can conflict with Cozmio's user-confirmed promotion rule unless constrained. |
| Vector DB / hybrid retrieval | Qdrant | https://qdrant.tech/documentation/search/hybrid-queries/ | Candidate for medium-term vector backend | Hybrid dense+sparse search is mature. Better than building a serious vector DB. Use when local SQLite/FTS/fastembed hits scale or quality limits. |
| Embedded vector DB | LanceDB | https://github.com/lancedb/lancedb | Candidate for local embedded backend study | Good fit if Cozmio needs embedded vector storage without a separate service. Evaluate after source registry/context compiler, not before. |
| Full desktop executor | Bytebot | https://github.com/bytebot-ai/bytebot | Use as external executor adapter only | It solves containerized computer-use execution and task watching. Cozmio should not become Bytebot; Cozmio can dispatch accepted proposals to it later. |
| Multimodal memory architecture | MIRIX | https://github.com/Mirix-AI/MIRIX | Copy architecture ideas, not immediate code dependency | Typed memory roles and screen-monitoring direction match Cozmio. But Cozmio's Windows/Tauri/Rust stack means direct integration needs a bridge. |
| Agent handoff framework | Swarm / AutoGen | https://github.com/openai/swarm / https://github.com/microsoft/autogen | Borrow handoff style; do not migrate runtime | Natural-language handoff is useful. Cozmio already has Rust/Tauri runtime and should not rewrite core orchestration around Python/.NET just for framework fashion. |

### 2.1 Implementation Status Snapshot

As of 2026-05-20:

- `screenpipe`: integrated as optional factual source adapter. It has config fields, health/search IPC, mechanical filters (`query`, `content_type`, `app_name`, `window_name`, `start_time`, `end_time`, `limit`, `base_url`), UI import controls, and duplicate import skipping. Status remains `pass_with_caveat` because local live `/health` is currently unavailable on `127.0.0.1:3030`.
- `MIRIX`: architecture reference only; not directly integrated.
- `Mem0`: concepts only; no dependency, because automatic memory extraction must not bypass user confirmation.
- `Graphiti/Zep`: deferred RP-10 sidecar decision.
- `Qdrant/LanceDB`: deferred RP-9 backend decision after labeled eval.
- `Bytebot`: deferred RP-11 executor adapter, only after accepted proposals.
- `Swarm/AutoGen`: handoff style reference only.
- `iFlow MemFly`: unverified reference only until first-party source is supplied.

## 3. Architecture Boundary

### 3.1 What Cozmio builds itself

Cozmio builds:

- EvidenceEnvelope schema
- source registry
- Task Context file protocol
- context compiler
- task proposal queue
- memory lifecycle gate
- semantic-boundary tests
- recall trace/eval harness
- UI surfaces for current task, proposal, recall diagnostics

### 3.2 What Cozmio can reuse

Cozmio may reuse:

- screenpipe as factual activity source
- Qdrant/LanceDB as vector storage/search backend
- Graphiti as optional temporal graph sidecar
- Mem0 as API/eval inspiration or constrained memory subservice
- Bytebot as external executor
- Swarm/AutoGen concepts for handoff design

### 3.3 What Cozmio must not outsource

Cozmio must not outsource:

- latest amendment priority
- proposal-before-action rule
- user confirmation for task-state mutation
- provenance and audit trail
- semantic-boundary enforcement
- product positioning

## 4. Locked Execution Order

The order is deliberate. Do not start with vector DB or graph memory. More powerful retrieval before Task Context will only make wrong context arrive faster.

1. RP-1: EvidenceEnvelope and Source Registry
2. RP-2: Task Context File Protocol
3. RP-3: Context Compiler V1
4. RP-4: Source Adapter Slice: app logs + command outputs + files/links
5. RP-5: Optional screenpipe Adapter Spike
6. RP-6: Task Proposal Queue
7. RP-7: Memory Lifecycle Gate
8. RP-8: Recall Eval Dataset and 98% Gate
9. RP-9: Vector Backend Decision: stay SQLite/FTS/fastembed vs Qdrant/LanceDB
10. RP-10: Temporal Graph Sidecar Decision: Graphiti only after RP-1 through RP-8
11. RP-11: Executor Adapter Decision: Bytebot only for accepted proposals

## 5. RP-1: EvidenceEnvelope And Source Registry

### Goal

Unify all factual inputs without semantic labels.

### Deliverable

Add an internal source registry that can represent:

- screen/window
- app log
- command output
- file
- link
- agent transcript
- user chat
- feedback
- execution result

### Data Contract

Required fields:

- `id`
- `captured_at`
- `source_type`
- `source_ref`
- `raw_excerpt`
- `storage_path`
- `content_hash`
- `provenance`

Allowed mechanical metadata:

- `window_title`
- `process_name`
- `file_path`
- `url`
- `command`
- `exit_code`
- `trace_id`
- `provider`
- `route`

Forbidden fields:

- `intent`
- `task_stage`
- `stuck`
- `important`
- `relevant`
- `should_notify`

### Files To Inspect

- `cozmio/cozmio_memory/src/memory_events.rs`
- `cozmio/src-tauri/src/prompt_context.rs`
- `cozmio/src-tauri/src/memory_commands.rs`
- `cozmio/src-tauri/src/ui_state.rs`

### Verification

- serialization unit tests
- forbidden-field grep
- `cargo test -p cozmio_memory memory_events`
- `cargo check -p cozmio`

## 6. RP-2: Task Context File Protocol

### Goal

Create the anchor that prevents "东一打西一打": every recall and proposal serves a current task context.

### Deliverable

File protocol under app data:

```text
memory/tasks/current/<task_id>/
  brief.md
  amendments.md
  materials.md
  decisions.md
  open_questions.md
  proposals/pending/
  proposals/accepted/
  proposals/rejected/
  proposals/deferred/
```

### Rules

- `amendments.md` outranks all stable memory.
- `decisions.md` changes only after user confirmation.
- `materials.md` contains source refs and raw titles/excerpts.
- proposals do not mutate task state until accepted or edited-then-accepted.

### Verification

- unit test: new task creates all files
- unit test: amendment appears before stable memory in compiler input
- unit test: proposal creation does not edit `brief.md`

## 7. RP-3: Context Compiler V1

### Goal

Make one model-facing packet from task + evidence + memory, with provenance and ordering.

### Output Format

```text
Current task brief
Latest amendments
Explicit decisions
Source materials
Candidate evidence
Skipped/rejected evidence
Retrieval diagnostics
```

### Admission Rules

- Current task and latest amendments are always first.
- Candidate evidence can come from any source.
- Mechanical scores are allowed.
- Semantic usefulness is not asserted by code.
- Skipped evidence must be visible in trace.

### Verification

- golden prompt packet tests
- "new amendment overrides old preference" eval case
- "old rejected memory not admitted" eval case

## 8. RP-4: Built-In Source Adapter Slice

### Goal

Broaden information sources without adopting heavy dependencies first.

### Sources In This Slice

- app logs
- command outputs
- selected files
- user-provided links
- agent transcript files if already stored locally

### Deliverable

Each adapter writes EvidenceEnvelope records. No adapter creates semantic task labels.

### Verification

- fixture records for each source type
- trace shows source route attempted
- StatusPanel can show source counts

## 9. RP-5: screenpipe Adapter Spike

### Goal

Test whether screenpipe can instantly fill Cozmio's missing raw source layer.

### Non-Goal

Do not rewrite Cozmio around screenpipe. Do not pipe raw 24/7 history directly into prompts.

### Integration Shape

Option A: REST source adapter

```text
screenpipe local API -> Cozmio source adapter -> EvidenceEnvelope -> context compiler
```

Option B: MCP bridge later

```text
agent asks screenpipe MCP -> Cozmio stores selected returned refs
```

### Acceptance Criteria

- can import recent screen/accessibility/OCR/audio transcript records as factual source refs
- import is bounded by time/window/app filters
- imported records appear as source materials, not stable memory
- user can disable adapter

### Reject Criteria

- high CPU/RAM for target hardware
- permission model unclear
- import floods prompt or DB
- license/dependency conflicts

## 10. RP-6: Task Proposal Queue

### Goal

Make proactivity safe and useful.

### Proposal Lifecycle

```text
pending -> accepted
pending -> edited_accepted
pending -> rejected
pending -> deferred
```

### Proposal Fields

- source refs
- proposed title
- proposed next step
- missing questions
- risk notes
- agent rationale text
- status
- user decision

### Verification

- accept writes decision/task update
- edit-accept writes edited text, not original text
- reject creates feedback example only
- no executor dispatch before user confirmation

## 11. RP-7: Memory Lifecycle Gate

### Goal

Stop unbounded memory growth and bad recall.

### States

```text
Draft
Active
Superseded
Rejected
Expired
Archived
```

### Rules

- only Active enters normal prompt evidence
- Draft appears only in review/proposal surfaces
- Rejected/Superseded/Expired can appear in debugger and eval traces
- every transition records actor/source/time/reason text
- reason text can be user/agent natural language, but code cannot invent semantic truth

### Verification

- transition tests
- recall excludes Rejected
- trace explains lifecycle skip

## 12. RP-8: Recall Eval Dataset And 98 Percent Gate

### Goal

Make the 98% question measurable.

### Minimum Dataset

50 labeled runtime cases:

- 20 normal useful-recall cases
- 10 amendment-overrides-history cases
- 10 should-abstain/no-recall cases
- 5 rejected/superseded memory cases
- 5 multi-source material cases

### Metrics

- admission precision >= 0.98
- required-ref recall >= 0.90
- forbidden admission count = 0 or justified
- abstention correctness >= 0.90
- route health: no active DB/provider errors

### Verification

- eval runner blocks any `98%` status when case_count < 50
- last_result records metric values and caveats

## 13. RP-9: Vector Backend Decision

### Goal

Decide whether current SQLite/FTS/fastembed path is enough or whether to adopt Qdrant/LanceDB.

### Decision Inputs

- local install complexity
- Windows/Tauri compatibility
- offline support
- hybrid dense/sparse support
- metadata filtering
- traceability
- performance on 50+ eval cases
- ability to preserve Cozmio's semantic boundary

### Default Position

Stay with current SQLite/FTS/fastembed until RP-8 proves retrieval quality or scale is blocked by the backend.

### Switch Criteria

Adopt Qdrant or LanceDB only if:

- current backend fails route health or latency targets
- hybrid search quality improves eval metrics
- ops complexity is acceptable
- source/lifecycle metadata can be enforced

## 14. RP-10: Graphiti Sidecar Decision

### Goal

Decide if temporal graph memory is worth adding.

### Only After

- Task Context exists
- lifecycle gate exists
- recall eval exists

### Use Cases

- current vs past truth
- user/project/entity relationships
- supersession and temporal validity
- "what changed since last time" queries

### Reject Criteria

- structured output failures with local model
- too much Python/DB operational weight
- graph claims cannot improve eval cases

## 15. RP-11: Bytebot Executor Adapter Decision

### Goal

Use an existing computer-use executor instead of building one, but only after proposal acceptance.

### Rule

Cozmio can dispatch to Bytebot only from accepted proposals.

### Use Cases

- browser/document workflows
- vendor portal extraction
- sandboxed desktop execution
- tasks where Claude Code/Codex is not the right executor

### Reject Criteria

- unsafe credentials path
- no clean trace/result return
- too much user trust required before proposal loop is stable

## 16. Verification Before Completion

Every implementation slice must update:

- `verification/last_result.json`
- `feature_list.json`
- `claude-progress.txt`

Required commands depend on slice, but at minimum:

- JSON validation for state files
- relevant Rust tests
- `cargo check -p cozmio`
- frontend `node --check` if UI touched
- recall eval runner if prompt/context/retrieval touched

## 17. Risk Map

| Risk | Detection | Response |
|---|---|---|
| Reusing screenpipe turns into prompt flooding | source count and packet size tests | keep screenpipe as source adapter only |
| Mem0 auto-extraction violates user confirmation | lifecycle/proposal tests | use only after constrained adapter design |
| Graphiti is too heavy for local desktop | spike install/runtime cost | defer until RP-8 |
| Vector DB adoption becomes architecture churn | backend decision gate | no switch before eval evidence |
| Code sneaks in semantic labels | forbidden grep + review | block completion |
| Latest amendment lost | golden eval | fix compiler priority |
| 98% claimed too early | eval gate | fail verification |

## 18. Locked Next Step

The next coding work is **not** "replace vector DB" and **not** "add Graphiti".

The next coding work is:

> RP-1 EvidenceEnvelope + RP-2 Task Context File Protocol.

Reason:

> Without a current task anchor, every stronger retrieval/indexing tool will only make Cozmio retrieve more things with no product direction.
