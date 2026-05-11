# Cozmio Daily Dream Memory Loop Design

**Date**: 2026-05-11  
**Status**: Design reset after semantic-boundary review  
**Core claim**: Daily Dream is an agent-written natural-language artifact from sourced daily facts. Code stores the text and provenance. Code must not summarize the day into semantic fields.

---

## 0. Why This Exists

Cozmio has logs, executor sessions, feedback memory, embeddings and run-guide compaction. What it lacks is an end-of-day carry-over:

> "What from today should tomorrow's Cozmio remember?"

This should work like a local "dream":

- raw events remain evidence,
- an agent reads sourced facts,
- the agent writes a natural-language daily artifact,
- user/reviewer accepts useful text into memory or run guide,
- accepted text is embedded and recalled later.

---

## 1. Dead Line

Daily Dream must not become a backend semantic form.

Forbidden:

- code writes "today's main intent",
- code writes "task stage",
- code parses dream output into required semantic fields,
- prompt asks the model to satisfy frontend/backend field names,
- frontend hides original model wording and shows only code categories.

Required:

- model/executor output is preserved as raw Markdown/text,
- source refs are attached,
- accepted memory keeps the original wording,
- user corrections are stored as text with refs.

---

## 2. Inputs

Code builds a factual packet only:

- date/time range,
- session ids,
- trace ids,
- feedback refs,
- recovery refs,
- decision refs,
- executor refs,
- compact run guide refs,
- deterministic counts/excerpts.

No code-owned meaning.

```rust
pub struct DailyDreamPacket {
    pub dream_id: String,
    pub date: String,
    pub created_at: i64,
    pub source_session_refs: Vec<String>,
    pub source_trace_refs: Vec<String>,
    pub source_feedback_refs: Vec<String>,
    pub source_recovery_refs: Vec<String>,
    pub source_decision_refs: Vec<String>,
    pub source_run_guide_ref: Option<String>,
    pub factual_digest: String,
}
```

`factual_digest` is deterministic evidence, not the dream.

---

## 3. Output Artifact

The dream output is raw agent text.

```rust
pub struct DailyDreamArtifact {
    pub dream_id: String,
    pub producer: String,
    pub raw_text: String,
    pub source_refs: Vec<String>,
    pub created_at: i64,
    pub lifecycle: String,
}
```

If the agent suggests a memory or run-guide update, Cozmio stores that suggestion as raw text:

```rust
pub struct DailyDreamTextProposal {
    pub proposal_id: String,
    pub dream_id: String,
    pub producer: String,
    pub raw_text: String,
    pub proposal_kind: String,
    pub source_refs: Vec<String>,
    pub lifecycle: String,
}
```

Allowed `proposal_kind` is mechanical routing only:

- `memory_candidate`
- `run_guide_candidate`
- `eval_candidate`

It is not semantic truth.

---

## 4. Prompt Contract

Bad prompt:

```text
Force the model to fill named daily-summary semantic slots for frontend/backend storage.
```

Correct prompt:

```text
你是 Cozmio 的每日记忆整理 agent。
你会收到一天内的事实包和来源引用。
请写一份自然语言的每日回顾。
你可以自由组织结构，但不要把没有证据的推断写成事实。
如果你建议写入记忆、run guide 或 eval，请直接写出建议原文和对应来源。
不要为了前端或后端字段改变表达。
```

Cozmio stores the response as `raw_text`.

---

## 5. Runtime Flow

```mermaid
flowchart LR
  A["Day facts"] --> B["DailyDreamPacket"]
  B --> C["Dream agent"]
  C --> D["DailyDreamArtifact raw_text"]
  D --> E["User / reviewer"]
  E --> F["Accepted text proposal"]
  F --> G["AgentMemory / run_guide / eval"]
  G --> H["Embedding backfill"]
  H --> I["Future resonance recall"]
```

---

## 6. UI Requirements

Daily Dream UI should show:

- the original dream text,
- source refs,
- proposal text exactly as written,
- accept/reject/correct actions,
- embedding status after acceptance.

UI may visually group paragraphs, but it must preserve and display the original wording.

---

## 7. Acceptance Criteria

### A1: Raw artifact exists

After dream generation:

- `daily_dream/YYYY-MM-DD/dream_packet.json` exists,
- `daily_dream/YYYY-MM-DD/dream.md` contains original agent wording,
- `daily_dream/YYYY-MM-DD/dream.meta.json` contains source refs.

### A2: Accepted text enters memory

1. User accepts a proposal.
2. AgentMemory row stores the original proposal text.
3. Source refs are preserved.
4. Embedding backfill runs.
5. Future resonance can recall it.

### A3: Corrections remain textual evidence

If user corrects the dream:

- original dream remains,
- correction text is stored,
- later dream prompts can include the correction source ref.

---

## 8. Implementation RPs

### RP-DD1: Packet builder

Collect day facts only.

### RP-DD2: Raw dream writer

Call model/executor and store raw Markdown with source refs.

### RP-DD3: Review UI

Display original text and text proposals.

### RP-DD4: Acceptance path

Accepted text writes memory/run-guide/eval through existing governed paths.

### RP-DD5: Future recall proof

Prove accepted daily text is recalled in a later similar scene.

---

## 9. Non-Goals

- Do not auto-parse daily dream into semantic fields.
- Do not hide original dream text.
- Do not auto-promote all dream text into stable memory.
- Do not delete raw evidence.
