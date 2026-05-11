# Cozmio Executor Memory Suggestion Channel

**Date**: 2026-05-11  
**Status**: Design reset to lightweight channel  
**Core claim**: This is not a heavy protocol. It is one extra channel in the Executor Adapter middle layer where executors can leave natural-language memory suggestions.

---

## 0. What This Is

When an executor finishes work, it may know something useful:

- what mistake happened,
- what fix worked,
- what command verified the result,
- what should be remembered next time,
- what should not be repeated.

Cozmio should give the executor a place to say that.

Minimal shape:

```text
Executor final output
...

Cozmio 记忆建议：
- 下次遇到 Sessions 页面 raw JSON 太多，先检查 executor event normalization，再改 UI。
```

The adapter captures this original text, attaches source refs, and stores it as a memory suggestion.

No heavy protocol. No semantic field filling. No code-owned meaning.

---

## 1. Why In The Executor Adapter

All execution endpoints differ:

- Claude Code transcript,
- Codex session,
- shell stdout,
- browser agent actions,
- OpenHands event stream.

The page should not know those details.

The right place is the middle layer:

```text
Executor Adapter
  -> normalize session/events
  -> capture raw output
  -> optionally capture memory suggestion text
  -> attach source refs
```

Every executor can expose this channel differently, but Cozmio receives the same minimal object:

```rust
pub struct ExecutorMemorySuggestion {
    pub suggestion_id: String,
    pub executor_id: String,
    pub provider_session_id: Option<String>,
    pub cozmio_session_id: Option<String>,
    pub trace_id: Option<String>,
    pub raw_text: String,
    pub source_refs: Vec<String>,
    pub created_at: i64,
    pub lifecycle: String,
}
```

`raw_text` is the important part.

---

## 2. Semantic Boundary

Code does not decide what the suggestion means.

Code only:

- detects the optional suggestion marker,
- stores exact text,
- records source refs,
- exposes review actions,
- writes accepted text to memory,
- triggers embedding backfill.

Code does not:

- classify the suggestion as intent,
- decide it is true,
- force it into semantic fields,
- directly overwrite stable memory,
- rewrite executor wording.

---

## 3. Prompt Addition

Add a short optional instruction to executor prompts:

```text
如果这次任务产生了下次值得复用的经验，请在最终回复末尾追加：

Cozmio 记忆建议：
- ...

只写你能从本次会话证据支持的内容。
如果没有值得记住的内容，可以不写这一段。
```

That is it.

The executor is free to write natural language.

---

## 4. Adapter Capture

Adapter capture should be conservative:

1. Look for the line `Cozmio 记忆建议：` or `Cozmio Memory Suggestion:`.
2. Capture following bullet/text block until final output ends or another known footer begins.
3. Store exact text.
4. Attach source refs:
   - executor session,
   - trace id,
   - final answer raw ref,
   - tool/result refs if available,
   - changed file refs if available.

If no suggestion marker exists, do nothing.

This avoids making every executor integration complicated.

---

## 5. Review And Write Path

```mermaid
flowchart LR
  A["Executor final output"] --> B["Adapter captures suggestion text"]
  B --> C["Suggestion queue"]
  C --> D["User / daily dream / reviewer accepts"]
  D --> E["AgentMemory raw text"]
  E --> F["Embedding backfill"]
  F --> G["Future recall"]
```

Accepted suggestion writes:

- body = original suggestion text or user-corrected text,
- source refs = suggestion + session + trace + executor refs,
- lifecycle = active or pending depending on user setting,
- producer = executor memory suggestion channel.

---

## 6. UI

Session detail can show:

```text
记忆建议
原文：
...

来源：
- session:...
- executor_event:...

[接受] [修改后接受] [忽略]
```

No hidden semantic categories are required.

---

## 7. Acceptance Criteria

### A1: Suggestion capture

Given an executor final answer with `Cozmio 记忆建议：`:

- suggestion object is created,
- original text is preserved,
- source refs are attached.

### A2: No suggestion means no noise

Given an executor final answer without the marker:

- no memory suggestion is created.

### A3: Accepted suggestion enters memory

After accept:

- AgentMemory body equals original or corrected text,
- source refs include suggestion/session/trace refs,
- embedding backfill runs.

### A4: Future recall

Similar future scene retrieves the accepted suggestion through existing hybrid/vector recall.

---

## 8. Implementation RPs

### RP-EMS1: Adapter text capture

Add a helper that extracts optional suggestion text from executor final output.

### RP-EMS2: Suggestion store

Store `ExecutorMemorySuggestion` with raw text and refs.

### RP-EMS3: Session UI review

Show suggestions in Sessions detail.

### RP-EMS4: Accept path

Accepted suggestion writes AgentMemory and triggers embedding backfill.

### RP-EMS5: Executor prompt addition

Add the optional memory suggestion paragraph to executor launch/final prompts where possible.

---

## 9. Non-Goals

- Do not build a heavy protocol.
- Do not require JSON.
- Do not force the executor into semantic fields.
- Do not direct-write stable memory.
- Do not make this block the executor's normal final answer.

