# Cozmio Intent Resonance Layer Design

**Date**: 2026-05-11  
**Status**: Design reset after semantic-boundary review  
**Core claim**: Cozmio needs local intent resonance, but the model's semantic output must be passed through as natural language. Frontend and backend serve the agent body; the model must not be forced to serve frontend/backend fields.

---

## 0. Dead Line

This is not a preference. It is a product boundary:

> Do not let code carry intent. Let the Agent synthesize from facts.

Code must provide factual body parts:

- time,
- source,
- window,
- process,
- cwd,
- raw model output,
- user feedback text,
- executor output,
- execution result,
- source refs.

Code must not transform model output into semantic product fields. In particular, avoid code-owned names that imply intent, stuckness, task stage, value judgment, rescue decision, recommended action, or no-action reason.

The current stage requires **model output pass-through**:

```text
model/executor says natural language
-> Cozmio stores the exact original text
-> Cozmio attaches factual provenance
-> UI displays the original text as the agent said it
```

No frontend/backend schema may require the model to fill semantic slots.

---

## 1. Why Intent Resonance Still Matters

The user wants local and vector models to do more because they are:

- low cost,
- always available,
- privacy-friendly,
- good at repeated local context work.

That is right. But their role must be designed as a **body for the agent**, not as a code-owned semantic classifier.

Intent resonance should mean:

> Current screen and work facts are compared against remembered work scenes, feedback, daily summaries, run guides and executor capabilities. The result is a factual bundle sent to a model/executor, whose natural-language response is preserved.

It must not mean:

> Rust assigns an intent label and routes the user through code-owned semantic states.

---

## 2. Correct Architecture

```mermaid
flowchart LR
  A["Factual scene packet"] --> B["Vector resonance recall"]
  B --> C["Context bundle for model"]
  C --> D["Model / executor natural-language output"]
  D --> E["Pass-through artifact with source refs"]
  E --> F["UI display / optional user confirmation"]
  F --> G["Feedback / memory / future recall"]
```

The only structured layer is the mechanical envelope around the text.

---

## 3. Objects

### 3.1 ScenePacket

Factual input packet. It is code-owned.

```rust
pub struct ScenePacket {
    pub scene_id: String,
    pub created_at: i64,
    pub window_title: Option<String>,
    pub process_name: Option<String>,
    pub cwd: Option<String>,
    pub screenshot_ref: Option<String>,
    pub visible_text_refs: Vec<String>,
    pub recent_window_facts: Vec<WindowFact>,
    pub executor_refs: Vec<String>,
    pub trace_refs: Vec<String>,
}
```

Forbidden here:

- intent fields,
- stuck fields,
- stage fields,
- next-step fields.

### 3.2 ResonanceHit

Vector recall result. It is code-owned only as retrieval metadata.

```rust
pub struct ResonanceHit {
    pub hit_id: String,
    pub source_type: String,
    pub source_ref: String,
    pub original_text_ref: String,
    pub score: f32,
    pub score_kind: String,
    pub embedding_model: Option<String>,
    pub source_refs: Vec<String>,
}
```

`original_text_ref` points to the natural-language memory, episode, dream, run guide, feedback or executor note. Code may not rewrite it into semantic fields.

### 3.3 AgentTextArtifact

This is the only acceptable way to store model/executor semantic output.

```rust
pub struct AgentTextArtifact {
    pub artifact_id: String,
    pub producer: String,
    pub produced_at: i64,
    pub raw_text: String,
    pub input_scene_ref: Option<String>,
    pub input_hit_refs: Vec<String>,
    pub source_refs: Vec<String>,
    pub lifecycle: String,
}
```

`raw_text` is pass-through. UI may render it, fold it, quote it, or ask the user to approve it. UI must not require it to match semantic field names.

### 3.4 ResonanceTrace

Mechanical trace.

```rust
pub struct ResonanceTrace {
    pub trace_id: String,
    pub scene_id: String,
    pub created_at: i64,
    pub vector_available: bool,
    pub provider: Option<String>,
    pub selected_hit_refs: Vec<String>,
    pub skipped_hit_refs: Vec<String>,
    pub model_artifact_ref: Option<String>,
    pub mechanical_notes: Vec<String>,
}
```

This records that resonance happened. It does not record what the user "really meant".

---

## 4. Prompt Design Rule

Prompts should provide a body, not a form.

Bad prompt shape:

```text
Force the model to fill named frontend/backend semantic slots.
```

Better prompt shape:

```text
You are Cozmio's local work-scene agent.
You will receive factual scene evidence and recalled historical text.
Write a concise natural-language response to the user.
If the evidence is weak, say what is uncertain.
If action seems useful, explain what evidence supports it and what confirmation would be needed.
Do not pretend certainty beyond the provided sources.
```

The output is natural language. Cozmio stores it as raw text.

---

## 5. UI Rule

Frontend must serve the model output.

Allowed:

- show model raw text,
- show source refs,
- show retrieved memory snippets,
- collapse raw logs,
- provide user feedback buttons,
- provide confirmation actions.

Forbidden:

- parse the model into semantic labels for primary product state,
- force the model into frontend field names,
- show code labels as if they were agent meaning,
- hide the original model wording and show only code-interpreted categories.

If UI wants sections, it can use display-only rendering heuristics. The source of truth remains `raw_text`.

---

## 6. Vector Role

Vector search should do resonance, not intent ownership.

It can select:

- similar feedback,
- similar session episodes,
- daily dream summaries,
- run guide paragraphs,
- executor capability notes,
- recovery lessons,
- project notes.

It returns `ResonanceHit` metadata plus original text refs.

Then the model receives:

```text
Current facts:
...

Recalled texts:
1. [source refs] original text...
2. [source refs] original text...

Write your response in natural language.
```

---

## 7. Multi-Agent Role

Cozmio should be a multi-agent system, but the protocol should be text-first:

- observer produces factual scene packets,
- vector layer retrieves original texts,
- local model writes pass-through response,
- strong executor writes pass-through proposal,
- reviewer/user feedback becomes text with refs,
- memory stores text with refs and embeddings.

Agents may help update memory, but they do it by producing text artifacts and proposal text. Cozmio stores and governs those artifacts.

---

## 8. Acceptance Criteria

### A1: No semantic schema pressure

New prompts must not instruct models to fill frontend/backend semantic fields.

### A2: Raw model output preserved

For every resonance model call:

- original raw text is stored,
- source refs are stored,
- UI can display original wording.

### A3: Code does not invent intent

Search new code for:

- code-owned names that imply intent,
- code-owned names that imply stuckness,
- code-owned names that imply task stage,
- code-owned names that imply value judgment,
- code-owned names that imply rescue decision,
- code-owned names that imply recommended action.

These must not appear as code-owned state.

### A4: Feedback changes future context

1. User gives feedback in natural language.
2. It is stored as original text with refs.
3. Embedding backfill runs.
4. Similar scene retrieves the feedback.
5. Model sees the feedback text and changes its natural-language output.

---

## 9. Implementation RPs

### RP-IR1: ScenePacket builder

Build factual scene packets only.

### RP-IR2: ResonanceHit retrieval

Retrieve original texts and scores from memory, episodes, dreams, run guide and executor notes.

### RP-IR3: AgentTextArtifact storage

Store model/executor natural-language output with mechanical provenance.

### RP-IR4: Prompt context assembler

Assemble facts + recalled original texts. Do not require field-form output.

### RP-IR5: UI pass-through surface

Display raw model text, source refs and feedback actions.

### RP-IR6: Confirmation handoff

If model text requests action, Cozmio can ask the user to confirm using a transport/tool call. The semantic reason remains model text, not code inference.

---

## 10. Non-Goals

- Do not implement a semantic classifier.
- Do not make vector similarity a user-intent label.
- Do not make frontend/backend field schemas the model contract.
- Do not hide the original model output behind code labels.
