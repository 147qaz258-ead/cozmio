# Cozmio Closed-Loop Repair Master Plan

**Date**: 2026-05-11  
**Task ID**: CLOSED-LOOP-REPAIR  
**Source spec**: `docs/superpowers/specs/2026-05-11-feature-closed-loop-fix-design.md`  
**Research note**: `docs/superpowers/research/2026-05-11-agent-closed-loop-practices.md`  
**Vector cognition design**: `docs/superpowers/specs/2026-05-11-vector-cognition-loop-design.md`  
**Product gap verification**: `docs/superpowers/specs/2026-05-11-product-gap-verification-and-design.md`  
**Intent resonance design**: `docs/superpowers/specs/2026-05-11-intent-resonance-layer-design.md`  
**Daily dream memory loop**: `docs/superpowers/specs/2026-05-11-daily-dream-memory-loop-design.md`  
**Executor memory suggestion channel**: `docs/superpowers/specs/2026-05-11-executor-memory-suggestion-channel.md`  
**Live product proof plan**: `docs/superpowers/plans/2026-05-11-live-product-proof-plan.md`  
**Status**: Ready for implementation after user approval or direct execution.

---

## 0. Current Truth

### Product truth

The application currently proves that Cozmio can observe desktop state, call a model, record events, ingest Claude Code hooks, show executor sessions, run shadow proposals, keep decision/recovery records, and store memory.

But the live product effect is still weak:

- Workbench shows raw markers like `no_tool_call_marker`.
- `confidence_score` is always `0.00` but still displayed.
- Sessions page displays raw stream JSON and makes the user summarize execution evidence.
- Memory exists but popup recall uses term matching through `recall_active_by_text()`.
- Vector embedding exists only as scattered/manual infrastructure; it is not a main-loop cognition layer, not a background worker, not a compression loop, and not a stable external-agent service.
- Memory consolidation exists, but memory-file compaction does not exist as a versioned run-guide/compact-summary lifecycle.
- Self-iteration exists as a manual Cozmio-project-specific proposal command, not an evidence-triggered product flywheel.
- Session Center normalizes events, but the live UI is still closer to a log viewer than an executor workstation.
- Several product-critical modules are large and mixed-concern, which slows diagnosis and increases context cost.
- Feedback, recovery, eval, shadow, memory and trace are not consistently feeding the next decision.
- The prompt still frames the model as deciding whether to interrupt, not as producing useful help candidates from evidence.

### Code truth verified in this planning pass

- `cozmio/cozmio_memory/src/agent_memory.rs`: `recall_active_by_text()` filters/sorts by `recall_score()`, not hybrid semantic search.
- `cozmio/src-tauri/src/prompt_context.rs`: popup context calls `store.recall_active_by_text()`.
- `cozmio/batch_embed_qwen3.py`: manually embeds `memory_events` and `context_slices` with hardcoded DB/model paths; it is not runtime infrastructure.
- `cozmio/memory-cli/src/main.rs`: memory search/replay creates `ProviderType::Disabled`, so the CLI path for other agents does not use vectors.
- `cozmio/src-tauri/src/memory_commands.rs`: `search_memory`, `build_activity_context`, and `run_suggestion_replay` construct `MemoryCore::new(&db, None)`, disabling semantic retrieval in those paths.
- `cozmio/src-tauri/src/competition_commands.rs`: `compete_for_context` attempts FastEmbed, but this is an isolated command rather than the canonical cognition path.
- `cozmio/src-tauri/src/model_client.rs`: prompt exposes `request_user_attention` and allows ordinary output to be only recorded, not shown.
- `cozmio/src-tauri/src/components/StatusPanel.js`: renders `confidence_score`.
- `cozmio/src-tauri/src/components/HistoryList.js`: renders confidence.
- `cozmio/src-tauri/src/components/Sessions.js`: normalized timeline exists, but provider/session detail still exposes raw refs and raw stream-like content as main reading material in current screenshots.
- `cozmio/src-tauri/src/self_iteration.rs`: `create_self_iteration_session(user_goal)` hardcodes Cozmio flywheel files plus git facts and depends on a user-provided goal.
- `cozmio/src-tauri/src/memory_consolidation.rs`: consolidation prompt can create memory operations, but there is no compact-summary/run-guide artifact lifecycle comparable to Claude Code's compact lifecycle.
- `cozmio/src-tauri/src/executor_adapter.rs`: relay progress and compact events are collapsed into `stdout`; `PostCompact` is not a first-class event.
- `verification/last_result.json`: last full verification is from Phase 13 bug fixes, not this closed-loop plan.

### UX truth from screenshots

- Workbench currently displays facts but does not guide the user toward “what Cozmio can do next.”
- Sessions page is visually close to a log viewer; it is not yet a training surface.
- The current design makes the user read system internals instead of letting Cozmio produce a digest and invite feedback.

---

## 1. Agent Boundary

### Model owns

- Interpret screen and context facts.
- Produce natural-language text in its own wording.
- Optionally request user attention through the narrow confirmation transport when action needs confirmation.
- Summarize sessions into natural-language episodes.
- Compress feedback and completed sessions into memory candidates.

### Code owns

- Capture facts: window title, process name, timestamp, screenshot, cwd, session id, hook event, raw output, user click.
- Enforce permissions, budgets, queue state, dispatch gates, retry/backoff, storage limits.
- Compile context from memory/search/trace without inventing meaning.
- Persist trace, memory, eval, feedback, session events.

### User owns

- Explicit confirmation for actions that affect files, commands, executor dispatch, or external services.
- Feedback: useful/not useful, correction text, convert-to-eval, convert-to-memory.
- Current declared goal when they choose to provide it.

### Executor owns

- Run tools and produce native events/results.
- Provide provider session id, stdout/stderr, file changes, artifacts, permission requests, errors.

### UI owns

- Show user task/session/result, not raw backend objects as the primary experience.
- Provide clear feedback and correction controls.
- Reveal raw evidence only in collapsible details.
- Never fake running/completed states without real dispatch/session/result facts.

---

## 2. Closed-Loop Definition for This Plan

A feature is complete only if it passes this chain:

```mermaid
flowchart LR
  A["Perception: factual input"] --> B["Cognition: retrieved context or summary"]
  B --> C["Decision: model/help candidate or code gate"]
  C --> D["Action: user-visible action or executor dispatch"]
  D --> E["Feedback: user/executor/environment result"]
  E --> F["Learning: memory/eval/strategy update"]
  F --> B
```

Anything that stops before `Learning -> next Cognition` is half-loop.

---

## 3. Canonical RP Order

1. RP-CL0: Closed-loop feature registry and product truth status.
2. RP-VEC0..7: Vector Cognition Loop, described in `docs/superpowers/specs/2026-05-11-vector-cognition-loop-design.md`.
3. RP-CL1: Prompt output contract: help candidate first, action optional.
4. RP-UI-SESSION: Session Experience Workbench, described in `docs/superpowers/specs/2026-05-11-product-gap-verification-and-design.md`.
5. RP-MEM-COMPACT: Memory Compaction Loop, described in `docs/superpowers/specs/2026-05-11-product-gap-verification-and-design.md`.
6. RP-SI-TRIGGER: Evidence-triggered Self-Iteration Proposal Engine, described in `docs/superpowers/specs/2026-05-11-product-gap-verification-and-design.md`.
7. RP-CL2: Hybrid memory recall activation.
8. RP-CL3: Dynamic run guide replacing static `human_context.md` semantics.
9. RP-CL4: Sessions Training Ground.
10. RP-CL5: Executor episode distillation.
11. RP-CL6: Feedback-to-memory-to-recall loop.
12. RP-CL7: Recovery-to-decision loop.
13. RP-CL8: Sensing gain and adaptive observation.
14. RP-CL9: Behavior eval gate.
15. RP-CL10: UI cleanup for dead/technical fields.
16. RP-ARCH: Boundary extraction for cognition, executor events, session episodes, compaction, and self-iteration profile/proposal modules.
17. RP-IR1..6: Intent Resonance Layer, described in `docs/superpowers/specs/2026-05-11-intent-resonance-layer-design.md`.
18. RP-DD1..5: Daily Dream Memory Loop, described in `docs/superpowers/specs/2026-05-11-daily-dream-memory-loop-design.md`.
19. RP-EMS1..5: Executor Memory Suggestion Channel, described in `docs/superpowers/specs/2026-05-11-executor-memory-suggestion-channel.md`.
20. RP-LIVE1: Live Product Proof, described in `docs/superpowers/plans/2026-05-11-live-product-proof-plan.md`.

The order intentionally starts with behavior contracts before UI polish. Otherwise the app will keep showing prettier versions of broken states.

Important correction after product-gap verification: UI polish is not the same as Session Experience Workbench. RP-UI-SESSION is product-critical because users must understand what an executor thought, output, called, changed, verified, and produced. Raw JSON/log display is not an acceptable completion state.

Important correction: RP-CL2 is not enough if it only swaps substring recall for vector search. The vector model must become a cognition competition layer with ingestion, distillation, embedding, competition, feedback, eval, and external-agent recall paths. See RP-VEC in the vector design document.

Important correction after semantic-boundary review: the product should not ask code, frontend, backend, or a small vision model to own final user intent. The near-term product center is:

```text
local scene facts
+ vector resonance with feedback / session episodes / daily dream / run guide / executor capabilities
-> model/executor natural-language artifact
-> rescue proposal or quiet observation
```

Code-owned names that imply intent, stuckness, value judgment, task stage, recommended action, or rescue decision must not become facts or required prompt fields. Current-stage model and executor output must be passed through as original natural language with provenance.

Important correction after multi-agent memory review: executor agents may leave memory suggestions because they often understand task results better than the local observer. This is a lightweight Executor Memory Suggestion Channel inside the adapter middle layer, not a heavy protocol. Direct unsourced stable memory writes and required semantic proposal fields are forbidden.

Important verification correction: compile success is not product proof. CLOSED-LOOP-REPAIR cannot be marked product-verified until the live proof chain succeeds: session episode visible -> user feedback memory written -> embedding exists -> similar scene recalls it -> next output/proposal changes.

---

## RP-CL0: Closed-Loop Feature Registry

### User-visible result

Settings or documentation can distinguish:

- complete loop
- half loop
- dead feature
- code-level complete but product-unproven

### Files

- `feature_list.json`
- `claude-progress.txt`
- `docs/superpowers/specs/2026-05-11-feature-closed-loop-fix-design.md`
- Optional: `cozmio/src-tauri/src/components/Settings.js` later, but not required for this RP.

### Data source

- Current repository files.
- Current screenshots.
- Last verification result.

### Implementation shape

Add feature entries:

- `CLOSED-LOOP-REPAIR`
- `HYBRID-MEMORY-RECALL-ACTIVATION`
- `PROMPT-HELP-CANDIDATE-CONTRACT`
- `SESSION-TRAINING-GROUND`
- `FEEDBACK-TO-MEMORY-LOOP`
- `SENSING-GAIN`
- `RECOVERY-TO-DECISION-LOOP`

Status vocabulary:

- `planned`
- `in_progress`
- `code_complete`
- `behavior_verified`
- `product_verified`
- `blocked`

### Acceptance

- `feature_list.json` is valid JSON.
- Current “pass” claims are not used for closed-loop features that have not been behavior/product verified.
- `claude-progress.txt` points next session to `CLOSED-LOOP-REPAIR`, not Phase 13.1 runtime stability as the top priority.

### Non-goals

- Do not implement UI in this RP.

---

## RP-CL1: Prompt Output Contract

### User-visible result

Workbench should stop showing only parser markers. It should show:

- “看到什么”
- “可能能帮什么”
- “为什么现在不行动”
- “如果要行动，需要用户确认什么”

### Files

- `cozmio/src-tauri/src/model_client.rs`
- `cozmio/src-tauri/src/popup_tool.rs`
- `cozmio/src-tauri/src/commands.rs`
- `cozmio/src-tauri/src/components/StatusPanel.js`
- `cozmio/src-tauri/tests/semantic_boundary.rs`

### Data source

- Window facts.
- Process context facts.
- `local_context` compiled by `prompt_context.rs`.
- Optional model output.

### Required model contract

The model must be guided to produce useful natural language in its own wording. Cozmio should pass through that text with source refs.

Important boundary:

- Do not require JSON as the primary user-visible answer from a small vision model.
- Do not require frontend/backend semantic field names in the prompt.
- Tool call remains XML/JSON tagged only for actual confirmation request.
- Ordinary output must be stored as raw model text, not dismissed as useless and not rewritten into code-owned semantic labels.

### Implementation shape

1. Rewrite prompt in `model_client.rs`:
   - From “only interrupt if needed”
   - To “write a helpful natural-language response from the provided facts; request action only when confirmation is needed”
2. Extend parser inspection:
   - `no_tool_call_marker` becomes `observation_recorded`, not a product label.
   - Preserve raw marker internally.
3. Extend state update:
   - Preserve the model's natural-language output as raw text with source refs.
   - UI may render the text with lightweight display heuristics, but must not make those heuristics the model contract.
4. UI:
   - Show model natural-language output as the agent said it.
   - Hide raw marker by default.

### Acceptance

Given a normal file explorer screen:

- Workbench shows a readable observation.
- It does not show `no_tool_call_marker` as the main status.
- No confirmation popup appears unless the model emits `request_user_attention`.

Given a clear error screen:

- Workbench shows observation plus candidate help.
- If the model emits a tool call, confirmation appears with user-facing message.

### Non-goals

- Do not solve memory retrieval here.
- Do not add automatic dispatch.

---

## RP-CL2: Hybrid Memory Recall Activation

### User-visible result

When similar situations recur, Cozmio’s model context includes relevant previous experience even if the exact words differ.

### Files

- `cozmio/cozmio_memory/src/agent_memory.rs`
- `cozmio/cozmio_memory/src/search.rs`
- `cozmio/src-tauri/src/prompt_context.rs`
- `cozmio/memory-cli/src/main.rs`
- `docs/superpowers/evals/closed-loop-semantic-recall-001.json`

### Data source

- Agent memory rows.
- Existing embedding vectors.
- Current window title/process/recent action text.

### Implementation shape

1. Add a new recall method, do not silently mutate the old contract:
   - `recall_active_hybrid(query, limit)`.
   - It calls `HybridSearchEngine::search()`.
   - It returns memory plus score/provenance.
2. Fallback:
   - If vector index unavailable, fallback to `recall_active_by_text()`.
   - Fallback must be recorded in context as mechanical reason.
3. Prompt context:
   - Include retrieved memory with `source_ref`, `score`, `reason`.
   - Use natural language body as the actual memory content.
4. CLI:
   - Add `memory-cli recall --semantic` or equivalent so external agents can use the same retrieval path.

### Acceptance

Seed memory:

- Body: “用户之前在 Windows 文件资源管理器里排查 public/images 路径问题，最后需要检查工作目录和资源路径。”

Query:

- “图片目录打不开，文件夹路径显示异常”

Expected:

- Hybrid recall returns the seeded memory.
- Term-only matching is not required to pass.
- `prompt_context` includes it with source/provenance.

### Non-goals

- Do not rewrite the whole memory schema.
- Do not let Rust infer user intent.

---

## RP-CL3: Dynamic Run Guide

### User-visible result

The user can declare “我现在在调试/写方案/看资料，不要频繁打断” and Cozmio’s behavior shifts during that period.

### Files

- `%LOCALAPPDATA%/cozmio/human_context.md`
- `cozmio/src-tauri/src/human_memory.rs`
- `cozmio/src-tauri/src/prompt_context.rs`
- `cozmio/src-tauri/src/components/StatusPanel.js`
- Optional later: chat/input component.

### Data source

- User-declared goal.
- User-declared interruption tolerance.
- Recent activity facts.
- Long-term preferences.

### Required structure

```markdown
# Cozmio Run Guide

## Current Goal
- body:
- source: user_declared | agent_inferred
- created_at:
- expires_at:
- evidence_refs:

## Interruption Preference
- tolerance: low | normal | high
- source:
- expires_at:

## Recent Working Context
- factual bullets with timestamps

## Stable Preferences
- long-lived user/project preferences

## Project Operating Notes
- durable project constraints
```

Boundary:

- `source=user_declared` can drive prompt directly.
- `source=agent_inferred` must include evidence refs and TTL.
- Code may store and expire fields, but not invent semantic intent.

### Acceptance

If Current Goal says “调试路径问题，容忍度低”:

- Prompt includes that as run guide.
- Model suggestions become more task-specific.
- UI shows current goal and expiry.

If expired:

- Prompt no longer includes it as current goal.
- Stable preferences remain.

### Non-goals

- Do not build full chat UI yet unless needed for input.

---

## RP-CL4: Sessions Training Ground

### User-visible result

Sessions page becomes the place where the user can understand, correct, and train Cozmio.

### Files

- `cozmio/src-tauri/src/components/Sessions.js`
- `cozmio/src-tauri/src/executor_adapter.rs`
- `cozmio/src-tauri/src/commands.rs`
- `cozmio/src-tauri/src/evaluation.rs`
- `cozmio/src-tauri/src/eval_commands.rs`

### Data source

- Normalized executor events.
- Trace ledger.
- Claude Code transcript events.
- Shadow proposals.
- Decision/recovery records.

### UX contract

Primary object: `task session`, not raw log.

Each session card must show:

- Session title / user goal.
- Executor provider.
- Status.
- Last meaningful event.
- Result summary or failure summary.
- Feedback buttons.

Detail page must show:

1. Episode Summary
2. Evidence Timeline
3. Actions / Tool Calls
4. Artifacts / Files / Links
5. Feedback and Correction
6. Raw Evidence collapsed

### Acceptance

Using current screenshot-like Claude Code session:

- User does not see raw `stdout: {"type":"stream_event"...}` by default.
- User sees “Claude Code started message stream”, “thinking block started”, “tool call/run”, “result/failure” as normalized timeline.
- Raw transcript can be opened deliberately.
- User can click:
  - `有用`
  - `没用`
  - `修正`
  - `转为评估样本`
  - `转为记忆候选`

### Non-goals

- Do not make provider-specific UI the primary interface.

---

## RP-CL5: Executor Episode Distillation

### User-visible result

Every executor session gets a short, trustworthy summary that says what happened and what can be learned.

### Files

- `cozmio/src-tauri/src/executor_adapter.rs`
- `cozmio/src-tauri/src/claude_code_observer.rs`
- New: `cozmio/src-tauri/src/session_episode.rs`
- `cozmio/src-tauri/src/components/Sessions.js`

### Data source

- ExecutorEvent stream.
- Raw provider refs.
- Trace ids.

### Implementation shape

Create `SessionEpisode`:

```rust
pub struct SessionEpisode {
    pub cozmio_session_id: String,
    pub executor_id: String,
    pub provider_session_id: Option<String>,
    pub title: String,
    pub objective: Option<String>,
    pub evidence_summary: String,
    pub actions_summary: String,
    pub result_summary: Option<String>,
    pub failure_summary: Option<String>,
    pub source_refs: Vec<String>,
    pub updated_at: i64,
}
```

Distillation flow:

- Event stream -> deterministic factual digest.
- Optional model summary -> evidence-grounding check.
- Store episode summary with source refs.

### Acceptance

For a Claude Code transcript:

- Session detail has an episode summary under 800 chars.
- Every summary has source refs.
- If model summary fails or times out, deterministic digest is shown.

### Non-goals

- Do not rely on screenshots/OCR for transcript content.

---

## RP-CL6: Feedback-to-Memory-to-Recall Loop

### User-visible result

When the user marks a suggestion/session as useless, Cozmio behaves differently next time in a similar situation.

### Files

- `cozmio/src-tauri/src/components/Sessions.js`
- `cozmio/src-tauri/src/commands.rs`
- `cozmio/cozmio_memory/src/agent_memory.rs`
- `cozmio/src-tauri/src/prompt_context.rs`
- `docs/superpowers/evals/feedback-recall-loop-001.json`

### Data source

- User feedback click.
- Session episode source refs.
- AgentMemory store.
- Hybrid recall.

### Implementation shape

Feedback button writes:

```text
Memory layer: episodic or procedural
Lifecycle: active
Source refs: session id, trace id, event ids
Body: natural-language feedback with exact user correction
Weight: high by retrieval priority, not by hidden semantics
```

Example:

```markdown
用户在 session X 标记“没用”：当用户只是查看 Windows 文件资源管理器中的 public/images 文件夹时，不要建议调用执行端；除非屏幕或日志出现明确错误。
```

### Acceptance

1. User clicks `没用` on a session.
2. Memory row is created with source refs.
3. Semantic query for a similar future observation retrieves that feedback.
4. Prompt context includes it.
5. Model output changes from “建议执行” to “观察即可/说明原因” in behavior eval.

### Non-goals

- Do not automatically overwrite stable preferences from one feedback click.

---

## RP-CL7: Recovery-to-Decision Loop

### User-visible result

When model/relay/executor fails, Cozmio does not silently keep failing; it creates a visible recovery decision and can learn from the chosen fix.

### Files

- `cozmio/src-tauri/src/recovery.rs`
- `cozmio/src-tauri/src/decision_queue.rs`
- `cozmio/src-tauri/src/main_loop.rs`
- `cozmio/src-tauri/src/components/Sessions.js`
- `cozmio/src-tauri/src/components/StatusPanel.js`

### Data source

- Model timeout / HTTP error.
- Relay dispatch failure.
- Executor failure.
- User decision on recovery.

### Implementation shape

Failure event:

```text
failure fact -> recovery record -> decision item -> user resolves -> outcome -> memory/eval candidate
```

For Ollama failure:

- Record exact endpoint/model/error.
- Decision Queue item: “模型调用失败，是否切换备用模型/延长超时/暂停观察？”
- User decision writes recovery outcome.
- Successful recovery can become procedural memory.

### Acceptance

With Ollama unavailable:

- Workbench shows degraded status within configured timeout.
- Decision Queue contains recovery decision.
- User resolving it changes runtime behavior or records the chosen action.
- No endless UI freeze.

### Non-goals

- Do not auto-restart user services without explicit permission.

---

## RP-CL8: Sensing Gain

### User-visible result

Cozmio observes more when the user is actively switching/working, and less when the screen is stable.

### Files

- `cozmio/src-tauri/src/window_monitor.rs`
- `cozmio/src-tauri/src/main_loop.rs`
- `cozmio/src-tauri/src/config.rs`
- `cozmio/src-tauri/src/components/StatusPanel.js`

### Data source

- Window title/process changes.
- Time since last foreground change.
- Switch count.
- Same-window recheck timer.

### Implementation shape

Do not introduce semantic labels. Use factual gain:

```text
effective_poll_interval =
  base interval
  adjusted by switches_last_minute
  adjusted by stay_duration_seconds
  bounded by min/max config
```

UI may show:

- “观察频率：高/标准/低” only as display wording.
- Underlying state remains factual interval values.

### Acceptance

Fast switching:

- Effective interval decreases.
- StatusPanel shows current effective interval.

Stable window:

- Effective interval increases within max bound.
- Same-window recheck still occurs.

### Non-goals

- Do not infer “用户在发呆/卡住” in Rust code.

---

## RP-CL9: Behavior Eval Gate

### User-visible result

Cozmio can answer: “这个改动是否真的让下一次行为变好？”

### Files

- `cozmio/src-tauri/src/evaluation.rs`
- `cozmio/src-tauri/src/eval_commands.rs`
- `cozmio/src-tauri/src/shadow_mode.rs`
- `cozmio/src-tauri/src/components/Sessions.js`
- `docs/superpowers/evals/*.json`

### Data source

- Stored eval cases.
- Shadow proposals.
- Session episodes.
- Model outputs.
- User feedback records.

### Evaluation dimensions

Score 1-5:

- Task relevance.
- Evidence grounding.
- Actionability.
- Interruption cost.
- Stability.
- Feedback learning: did previous feedback change this run?

### Acceptance

The eval suite includes:

- `prompt-help-candidate-001`
- `semantic-recall-001`
- `feedback-recall-loop-001`
- `session-training-ground-001`
- `recovery-decision-loop-001`
- `sensing-gain-001`

Running eval produces:

- Baseline output.
- Variant output.
- Scores.
- Decision: keep / revise / discard / observe.

### Non-goals

- Static semantic-boundary tests remain, but they are guardrails only.

---

## RP-CL10: UI Cleanup for Dead/Technical Fields

### User-visible result

Workbench and Sessions stop looking like backend debug panels.

### Files

- `cozmio/src-tauri/src/components/StatusPanel.js`
- `cozmio/src-tauri/src/components/HistoryList.js`
- `cozmio/src-tauri/src/components/Sessions.js`
- `cozmio/src-tauri/src/styles.css` or equivalent style file.

### Required removals / demotions

- Remove primary display of `confidence_score` until it has a real source.
- Hide `no_tool_call_marker` from primary UI.
- Collapse raw refs and raw stream JSON.
- Replace “模型原始标记” with user-facing “当前观察 / 可帮助内容 / 未行动原因”.

### Acceptance

Using the two provided screenshots as regression references:

- Screenshot #1 no longer has a prominent `NO_TOOL_CALL_MARKER` or `置信值 0.00`.
- Screenshot #2 no longer displays raw JSON stream in the primary detail pane.
- Font and layout remain readable.

### Non-goals

- Do not redesign the whole visual system here.

---

## 4. Cross-Cutting Rules

### Semantic boundary

Allowed in code:

- `source=user_declared`
- `source=agent_inferred`
- `expires_at`
- `evidence_refs`
- `score`
- `effective_poll_interval`
- `raw_ref`

Forbidden in code as owned truth:

- code-owned stuckness labels
- code-owned task stage labels
- code-inferred user intent labels
- code-owned value judgments
- code-owned interruption/rescue decisions except as confirmation lifecycle around model/user text

### Storage rule

- JSON/SQLite: fact indexing, provenance, lifecycle.
- Markdown/natural language: memory body, run guide, reflection, session episode.
- UI: user task/session/result.

### Verification rule

No closed-loop RP is complete until:

- The first run creates or displays the feature.
- The user/executor/environment provides feedback.
- The feedback changes a later context, decision, or evaluation result.

---

## 5. Suggested First Implementation Slice

Start with RP-CL1 + RP-CL10 together.

Reason:

- They are the smallest user-visible repair.
- They stop the product from telling the user “I parsed no tool call” and start telling the user “I observed X, I can/cannot help because Y.”
- They do not require memory schema migration.

Then do RP-CL2 and RP-CL6, because feedback without semantic recall is still half-loop.

### Current next implementation slice after 2026-05-11 code-complete work

The prior slice made several features code-complete:

- Prompt Help Candidate Contract.
- Session Workbench and deterministic SessionEpisode.
- Session feedback to memory.
- Active memory embedding backfill.
- Memory compaction run guide writeback.

The next slice should not add more decorative UI or broad platform features. It should prove or implement, in order:

1. **RP-LIVE1**: run the live product proof from `2026-05-11-live-product-proof-plan.md`.
2. **RP-IR1/RP-IR2**: build factual `ScenePacket` and resonance candidate adapters.
3. **RP-IR3/RP-IR4**: selected resonance hits plus model/executor `AgentTextArtifact` raw text.
4. **RP-DD1/RP-DD2**: daily dream packet and artifact writer.
5. **RP-EMS1/RP-EMS2**: executor memory suggestion capture and lightweight store.

This order keeps the project close to the landing point: local coding workstation rescue and learning, not an abstract multi-agent platform.

---

## 6. Handoff for Implementation Agents

Read in order:

1. `AGENTS.md`
2. `claude-progress.txt`
3. `feature_list.json`
4. `docs/superpowers/specs/2026-05-11-feature-closed-loop-fix-design.md`
5. `docs/superpowers/research/2026-05-11-agent-closed-loop-practices.md`
6. `docs/superpowers/specs/2026-05-11-vector-cognition-loop-design.md`
7. `docs/superpowers/specs/2026-05-11-intent-resonance-layer-design.md`
8. `docs/superpowers/specs/2026-05-11-daily-dream-memory-loop-design.md`
9. `docs/superpowers/specs/2026-05-11-executor-memory-suggestion-channel.md`
10. `docs/superpowers/plans/2026-05-11-live-product-proof-plan.md`
11. This plan

Do not start by improving the popup. Start by changing the behavioral loop:

- model output contract
- context retrieval
- feedback capture
- session training surface
- behavior eval
- intent resonance
- daily memory synthesis
- executor memory proposal governance

The product center is not “弹窗”, it is a local agent workstation that learns from work episodes.
