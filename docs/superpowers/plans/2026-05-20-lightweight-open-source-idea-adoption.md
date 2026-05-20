# Lightweight Open-Source Idea Adoption

Date: 2026-05-20
Status: Locked direction update

## Decision

Cozmio should not add heavy open-source runtime dependencies just because a
project looks relevant.

The default rule is:

> Borrow the mechanism first. Add the dependency only after eval proves the
> current local implementation is the bottleneck.

This supersedes any reading of the earlier plan that interprets "open-source
reuse" as "install every candidate project".

## Current Boundary

Already integrated:

- Screenpipe, as an optional factual source adapter only.

Borrow ideas without dependency:

- Qdrant/LanceDB: hybrid sparse+dense retrieval, payload filtering, traceable
  route metadata.
- Graphiti/Zep: temporal validity, supersession, provenance-first memory.
- MIRIX: typed memory roles and multimodal source thinking.
- Mem0: memory-operation API shape and eval discipline.
- Bytebot/OpenClaw: normalized executor sessions/events/artifacts.
- Swarm/AutoGen: natural-language handoff style.

Do not integrate now:

- Qdrant service/client
- LanceDB dependency
- Graphiti/Zep sidecar
- MIRIX runtime
- Mem0 auto-extraction as primary memory
- Bytebot/OpenClaw runtime, Docker services, browser daemon, or extra ports

## Borrowed Mechanisms To Implement Locally

### 1. Hybrid Retrieval Without New Vector DB

Use existing SQLite/FTS5/fastembed.

Borrowed from Qdrant/LanceDB:

- Dense route and sparse route remain separate.
- Route facts must include provider, dimension, route name, fallback reason,
  candidate count, and score fields.
- Metadata filters may use only mechanical fields:
  `source_table`, `source_type`, `evidence_source`, `lifecycle`,
  `captured_at`, `thread_id`, `provider`, `dimension`.

Forbidden:

- Do not name a score `usefulness`.
- Do not let vector score become semantic truth.
- Do not add `intent`, `task_stage`, `stuck`, `important`, `relevant`, or
  `should_notify`.

### 2. Temporal Memory Without Graph DB

Use existing Task Context, lifecycle state, and provenance fields.

Borrowed from Graphiti/Zep:

- Current facts and past facts are different.
- New task amendments outrank stable memory.
- Memories can be superseded, expired, rejected, or archived.
- Every promoted memory should carry source refs and transition reason text.

Forbidden:

- Do not run graph extraction automatically into stable memory.
- Do not let a sidecar rewrite task state without user confirmation.

### 3. Typed Memory Without MIRIX Runtime

Use Cozmio-owned layers:

- raw factual sources
- normalized evidence
- task materials
- candidate memories/proposals
- active stable memory
- procedures
- execution results

MIRIX is a vocabulary reference, not a runtime dependency.

### 4. Executor Events Without Bytebot/OpenClaw Runtime

Use existing proposal queue, Relay, and `ExecutorEvent`.

Borrowed from Bytebot/OpenClaw:

- Normalize execution into session and event records:
  `session_started`, `tool_call`, `tool_result`, `stdout`, `stderr`,
  `artifact_created`, `verification_result`, `error`, `session_ended`.
- Keep raw refs: session id, trace id, transcript path, artifact path,
  timestamp.

Forbidden:

- No executor dispatch before accepted or edited-accepted proposal.
- No observer or recall route may dispatch an executor directly.
- No browser automation daemon or Docker dependency before proposal loop is
  proven useful.

## Verification Gates

The project may only add a heavy dependency if all conditions are met:

1. RP-8 has at least 50 `runtime_human_labeled` cases.
2. The local implementation fails a measurable gate.
3. The candidate dependency improves the failed metric in a reproducible A/B
   run.
4. The dependency does not violate semantic-boundary rules.
5. The runtime cost and installation path are acceptable for the target user.

Until then, implementation should stay local and lightweight.

## Next Engineering Slice

Do not integrate a new open-source runtime next.

The next useful slices are:

1. Add RP-8 real-runtime case collection and labeling workflow.
2. Improve route trace visibility for local hybrid retrieval.
3. Add static tests proving only accepted proposals can dispatch executors.
4. Keep Screenpipe optional and bounded.

