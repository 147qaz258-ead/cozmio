# Cozmio Live Product Proof Plan

**Date**: 2026-05-11  
**Status**: Ready for execution  
**Purpose**: Prove Cozmio's landing point through a visible rescue and learning loop, not just code-complete infrastructure.

---

## 0. Product Hypothesis

Cozmio becomes valuable when it can do this:

> In a real coding work scene, Cozmio notices that the current session resembles a previous problem, creates a readable episode/rescue proposal, captures user feedback, and changes future context from that feedback.

The current product must be judged by this proof, not by module count.

---

## 1. Proof Scenario

Use a real or controlled coding session:

```text
Claude Code / Codex session produces raw log, failure, repeated output, or unclear progress.
Cozmio ingests it.
Cozmio creates Episode Summary.
User clicks feedback.
Feedback writes memory.
Embedding backfill runs.
A similar scene recalls feedback.
Model output changes or resonance candidate reflects the feedback.
```

---

## 2. Required Setup

- Desktop app can run.
- Ollama local model available for vision/text if needed.
- FastEmbed runtime available or already initialized.
- At least one executor session exists or can be simulated with real stored events.
- Sessions page can open detail view.
- Memory DB path known.

---

## 3. Acceptance Chain

### Step 1: Session episode visible

Open Sessions detail.

Must show:

- Episode Summary,
- evidence summary,
- actions summary,
- result/failure summary when applicable,
- source refs folded or visible in details,
- raw JSON collapsed by default.

Fail if:

- primary view is still raw `stdout: {"type":"stream_event"...}`.

### Step 2: Feedback writes memory

Click `没用` or `修正`.

Must verify:

- an experience source is written,
- an active `agent_memories` row is written or a memory candidate is created,
- source refs include session/episode/trace/event refs.

Fail if:

- feedback only changes UI state,
- memory body lacks source refs,
- memory is written without explicit user action.

### Step 3: Embedding backfill runs

Verify:

- `embedding` non-null,
- `embedding_model` set,
- `embedding_dimension` set,
- `embedding_generated_at` non-null.

Fail if:

- vector recall silently falls back with no reason,
- dimension/model mismatch is ignored.

### Step 4: Similar scene recalls feedback

Create a similar scene or run a controlled prompt context query.

Must verify:

- `memory_recall_facts.vector_available=true`, or if false, a mechanical fallback reason is shown,
- selected/admitted memory source refs point to the feedback/session.

Fail if:

- recall is only substring matching and no vector path is available,
- recalled memory cannot be traced to feedback.

### Step 5: Output changes

Given the feedback memory:

- model output acknowledges the prior correction,
- or Intent Resonance candidate includes the feedback and uncertainty,
- or workbench says why it will not repeat the previous bad suggestion.

Fail if:

- memory is recalled but not admitted to model context,
- output ignores feedback.

---

## 4. Evidence to Record

Write results to:

- `verification/last_result.json`,
- `claude-progress.txt`,
- optional screenshots in temp verification folder.

Evidence fields:

```json
{
  "session_id": "...",
  "episode_visible": true,
  "feedback_memory_id": 123,
  "embedding_model": "...",
  "embedding_dimension": 384,
  "vector_available": true,
  "recalled_source_refs": ["..."],
  "output_changed": true,
  "remaining_failures": []
}
```

---

## 5. What Counts as Product Verified

`CLOSED-LOOP-REPAIR` can move from `in_progress` to `product_verified` only if:

1. episode visible,
2. feedback writes sourced memory,
3. embedding exists,
4. similar context recalls it,
5. output or proposal changes.

Any missing step means code may be complete, but the product loop is not.

---

## 6. Next Proofs After This

### Proof B: Memory compaction

1. Force or observe compaction.
2. Confirm `run_guide.md` exists.
3. Confirm next prompt includes `compact_run_guide`.
4. Confirm behavior references compacted guide.

### Proof C: Daily Dream

1. Generate day packet.
2. Produce daily dream artifact.
3. Accept memory proposal.
4. Confirm next-day recall.

### Proof D: Executor memory proposal

1. Executor emits memory proposal.
2. User accepts/rejects.
3. Accepted proposal embeds and recalls.

---

## 7. Non-Goals

- Do not run huge test suites as a substitute for behavior proof.
- Do not mark product verified based on compile success.
- Do not require full multi-agent platform before proving one coding rescue loop.

