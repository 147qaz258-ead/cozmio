# Context Memory Operating Plan

Date: 2026-05-19
Status: Draft execution plan
Design anchor: `docs/superpowers/specs/2026-05-19-cozmio-context-memory-operating-design.md`

Note: this operating plan is superseded for implementation sequencing by
`docs/superpowers/plans/2026-05-19-context-memory-locked-implementation-plan.md`.
Use the locked plan's RP numbering when reporting implementation status.

2026-05-20 update: open-source reuse is now explicitly "borrow useful
mechanisms first, avoid heavy dependencies by default." See
`docs/superpowers/plans/2026-05-20-lightweight-open-source-idea-adoption.md`.

## Current Truth

### Product truth

- Cozmio's useful direction is not "long-term memory" as a feature label.
- The product object should be `Task Context`: a working package for the user's current goal.
- Memory must serve Task Context by gathering factual materials, compiling evidence, and enabling an agent to propose a next step.
- The user explicitly rejects code-side semantic decisions. Code must not label intent, task stage, stuckness, or importance.

### Repository truth

- `cozmio/src-tauri/src/prompt_context.rs` is the current observer context assembly point.
- `cozmio/cozmio_memory/src/search.rs` currently contains hybrid search plumbing.
- `cozmio/src-tauri/src/ui_state.rs` and `cozmio/src-tauri/src/components/StatusPanel.js` expose memory retrieval health to the desktop UI.
- `verification/recall_admission_eval/` already exists as the start of recall admission evaluation.
- Current recall quality is not proven. Latest known fixture set has only 3 labeled trace-shaped cases.
- Previous runtime trace audit found route health problems and test trace pollution. Test trace pollution has been fixed by preventing `cfg(test)` runtime trace writes.
- `feature_list.json` records `MEMORY-RECALL-OBSERVABILITY-MULTISOURCE` as `pass_with_caveat`.

### External reference truth

- MIRIX validates a typed multimodal memory direction: core, episodic, semantic, procedural, resource, and knowledge-vault-like memory.
- Graphiti/Zep validates temporal/provenance-aware memory where current truth and past truth are separate.
- Mem0 validates memory as an operation/API layer with hybrid retrieval and evaluation.
- Swarm/AutoGen validate natural-language handoff/conversation flow rather than heavy code-side semantic graphs.
- The user-provided iFlow MemFly description does not yet have a verified first-party source in this pass; treat it as unconfirmed until a repo/paper/docs page is provided.

### Open-source reuse implementation status

As of 2026-05-20:

| Project | Implementation status | Product boundary |
|---|---|---|
| Screenpipe | `integrated_as_optional_source_adapter`, `status=pass_with_caveat`, `live_import_verified=false` | Used as a local factual source adapter only. Cozmio reads health/search, imports bounded factual rows with provenance, supports mechanical filters, and skips duplicate imports. It is not a semantic judge and does not promote stable memory. |
| MIRIX | `architecture_reference_only`, `integrated=false` | Copy typed multimodal memory roles; do not migrate runtime or add a direct dependency yet. |
| Graphiti / Zep | `deferred_sidecar_decision`, `integrated=false` | Candidate for temporal graph memory only after Task Context, lifecycle, and recall eval gates exist. |
| Mem0 | `borrowed_concepts_only`, `integrated=false` | Borrow operation/eval ideas. Do not let external auto-extraction bypass user-confirmed memory promotion. |
| Qdrant | `deferred_backend_candidate`, `integrated=false` | Consider only after labeled recall eval proves current SQLite/FTS/vector path is insufficient. |
| LanceDB | `deferred_backend_candidate`, `integrated=false` | Same as Qdrant, with an embedded-local storage bias. |
| Bytebot | `deferred_executor_adapter`, `integrated=false` | May execute only accepted proposals later; never before user confirmation. |
| Swarm / AutoGen | `handoff_reference_only`, `integrated=false` | Borrow natural-language handoff style; do not rewrite Rust/Tauri orchestration. |
| iFlow MemFly | `unverified_reference_only`, `integrated=false` | Not used as an implementation anchor without a first-party source. |

## Key Path Tracing

### Existing hot path

```text
window_monitor/main_loop
  -> prompt_context::build_popup_context / context builders
  -> memory DB + embedding provider + search routes
  -> recall admission text
  -> model_client observer prompt
  -> main_loop action/log/UI
```

### Target hot path

```text
raw factual sources
  -> evidence store
  -> episode builder / source index
  -> context compiler
  -> readable evidence packet with provenance
  -> agent interpretation
  -> task proposal artifact
  -> user accept/edit/reject/defer
  -> task brief / feedback / evaluation case
```

## RP-1: Source Registry And Evidence Envelope

### Goal

Create one factual envelope for all future information sources so Cozmio can ingest more than agent memories without code deciding semantics.

### Implementation Shape

Add or extend a source registry module with:

```text
EvidenceEnvelope
  id
  captured_at
  source_type
  source_ref
  raw_excerpt
  storage_path
  content_hash
  provenance
  mechanical_metadata
```

Allowed `source_type` values:

- `screen_window`
- `screenshot_ref`
- `app_log`
- `agent_transcript`
- `user_chat`
- `link`
- `file`
- `command_output`
- `feedback`
- `execution_result`

Do not add fields named:

- `intent`
- `task_stage`
- `stuck`
- `important`
- `relevant`
- `should_notify`

### Files To Inspect First

- `cozmio/src-tauri/src/prompt_context.rs`
- `cozmio/cozmio_memory/src/memory_events.rs`
- `cozmio/cozmio_memory/src/agent_memory.rs`
- `cozmio/src-tauri/src/memory_commands.rs`

### Verification

- Rust compile for affected crates.
- Unit test that each source type can serialize/deserialize.
- Static grep for forbidden semantic field names in new code.

## RP-2: Task Context File Protocol V0

### Goal

Introduce a concrete user-correctable current task surface so latest user amendments outrank old memory.

### Implementation Shape

Create a file-backed protocol under app data:

```text
memory/tasks/current/<task_id>/
  brief.md
  amendments.md
  materials.md
  decisions.md
  open_questions.md
  proposals/
    pending/
    accepted/
    rejected/
    deferred/
```

Rules:

- `brief.md` is current task truth, user-editable.
- `amendments.md` is highest priority and append-only until consolidated.
- `materials.md` lists links/files/log refs, not semantic summaries unless user or agent explicitly created them as prose.
- `decisions.md` only changes after user confirmation.
- proposal files do not mutate task state until accepted or edited-then-accepted.

### Files To Inspect First

- `cozmio/src-tauri/src/memory_protocol.rs`
- `cozmio/src-tauri/src/memory_consolidation.rs`
- `cozmio/src-tauri/src/components/MemoryInspector.js`
- `cozmio/src-tauri/src/components/StatusPanel.js`

### Verification

- Unit tests for path creation and sidecar provenance.
- UI smoke check if visible surface is added.
- Manual fixture: latest amendment contradicts stable memory and context packet shows amendment first.

## RP-3: Context Compiler V1

### Goal

Replace "whatever matched recall enters prompt" with a readable, bounded, provenance-rich context packet.

### Implementation Shape

The compiler accepts:

- current task brief
- latest amendments
- explicit user decisions
- selected evidence candidates
- stable/project memory
- recent episode summaries
- procedures
- route diagnostics

The compiler outputs:

```text
Current task brief
Latest amendments
Explicit decisions
Candidate evidence
Skipped/rejected evidence
Retrieval diagnostics
```

The compiler may rank candidates mechanically but must not say a candidate is semantically true or important.

### Admission Signals

- recency
- source match
- lexical match
- vector match
- entity/file/url match
- feedback weight
- lifecycle state
- task priority

### Files To Inspect First

- `cozmio/src-tauri/src/prompt_context.rs`
- `cozmio/cozmio_memory/src/search.rs`
- `cozmio/src-tauri/src/ui_state.rs`

### Verification

- Golden output tests for packet ordering.
- Regression case: current amendment overrides old stable memory.
- Regression case: rejected/superseded memory appears only in skipped diagnostics, not prompt evidence.

## RP-4: Multi-Source Recall Routes

### Goal

Let recall candidates come from more factual sources without code-side semantic restriction.

### Candidate Sources

- agent memory
- memory events
- raw app logs
- command outputs
- file/link/resource records
- agent transcripts
- feedback records
- task brief/amendments
- procedures

### Implementation Shape

Each route returns:

```text
route_name
source_type
candidate_ref
mechanical_score
score_breakdown
excerpt
captured_at
provider_status
fallback_or_error
```

The merger returns candidates plus skipped routes.

### Verification

- Trace must show every route attempted.
- Provider unavailable must be visible, not silent.
- If vector provider is unavailable, keyword/source/time routes still run.

## RP-5: Task Proposal Queue

### Goal

Turn proactive behavior into reviewable task proposals.

### Proposal Fields

```text
proposal_id
created_at
source_refs
proposed_title
proposed_next_step
missing_questions
risk_notes
agent_rationale_text
status
user_edit
decision_at
```

`agent_rationale_text` is natural language and must be clearly marked as agent interpretation, not fact.

### UI States

- pending
- accepted
- edited and accepted
- rejected
- deferred

### Verification

- Accept updates task brief/decisions.
- Reject writes feedback but does not update stable memory.
- Proposal creation alone does not trigger executor dispatch.

## RP-6: Memory Lifecycle Completion

### Goal

Prevent memory from only growing and prevent bad memories from staying active forever.

### Lifecycle

```text
Draft -> Active -> Superseded
Draft -> Rejected
Active -> Expired
Expired -> Archived
Rejected -> Archived
```

Rules:

- Only `Active` normally enters prompt evidence.
- `Superseded`, `Rejected`, and `Expired` may appear in debugger/eval.
- `Draft` enters proposal/review surfaces only.
- Any promotion to `Active` must carry provenance.

### Verification

- Unit tests for legal transitions.
- Recall test proving rejected memory is not admitted.
- Recall trace shows lifecycle filter reason.

## RP-7: Recall Evaluation Toward 98 Percent

### Goal

Make the 98% question answerable without lying.

### Dataset Contract

Each eval case:

```json
{
  "case_id": "...",
  "query_or_task": "...",
  "source_trace": "...",
  "expected_useful_refs": [],
  "forbidden_refs": [],
  "expected_abstain": false,
  "notes": "human label"
}
```

### Metrics

- admission precision
- required-ref recall
- forbidden admission count
- abstention correctness
- route health
- trace completeness

### Gate

No 98% claim unless:

- at least 50 labeled runtime cases
- active routes have no DB/provider errors
- admission precision >= 0.98
- required-ref recall >= 0.90
- forbidden admission count = 0 or explicitly justified

### Verification

- Existing eval runner extended to read runtime trace cases.
- `verification/last_result.json` records metric values and caveats.

## Risk To Detection Map

| Risk | Detection |
|---|---|
| Code starts deciding semantics again | grep for forbidden fields; prompt packet review |
| Too many sources flood prompt | packet size budget test |
| Vector provider silently off | StatusPanel provider compiled/available/error row |
| Latest user amendment lost | golden eval case |
| Old memory overrides current task | golden eval case |
| Rejected proposal becomes stable memory | proposal lifecycle test |
| 98% claim based on tiny dataset | eval gate checks labeled count |
| Source route broken | runtime trace route health |

## Mouth Words Scan

Do not ship docs or UI copy that claims:

- "understands your intent"
- "knows what you want"
- "automatically decides"
- "98% useful" before eval gate
- "human brain" as literal implementation

Allowed wording:

- "records factual work traces"
- "prepares context"
- "proposes a next step"
- "user confirms or edits"
- "shows why this evidence was included"

## Self Review A-F

### A. Current truth checked

Yes. This plan is based on current progress, feature list, recall caveats, and design gaps.

### B. Data flow traced

Yes. Existing hot path and target hot path are listed.

### C. Semantic boundary locked

Yes. Forbidden code-side semantic fields are explicit.

### D. Implementation entropy reduced

Mostly. Each RP names files to inspect and output contracts. Actual code-level function names should be finalized when each RP starts.

### E. Verification defined

Yes. Each RP has verification, and RP-7 defines the 98% gate.

### F. Scope controlled

Yes. No autonomous execution, cloud sync, enterprise policy, or hardware redesign in this plan.

## Recommended Execution Order

1. RP-1 Source Registry And Evidence Envelope
2. RP-2 Task Context File Protocol V0
3. RP-3 Context Compiler V1
4. RP-4 Multi-Source Recall Routes
5. RP-5 Task Proposal Queue
6. RP-6 Memory Lifecycle Completion
7. RP-7 Recall Evaluation Toward 98 Percent

The next concrete engineering slice should be RP-1 + RP-2 together, because more information sources without a current task brief will recreate the same "东一打西一打" problem.
