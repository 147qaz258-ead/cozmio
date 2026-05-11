# Cozmio Product Gap Verification and Repair Design

**Date**: 2026-05-11  
**Status**: Verified design gap, not implementation-complete  
**Related master plan**: `docs/superpowers/plans/2026-05-11-closed-loop-repair-master-plan.md`

This document records the product gaps verified after the closed-loop infrastructure phases were marked complete. The goal is to prevent the next implementation pass from adding more isolated features while the live product still fails to produce a trustworthy flywheel.

---

## 1. Verified Gap: Memory Compaction Is Missing

### User claim

The project has memory, but it does not have a real memory-file compression or compaction loop. The memory files can grow, the model does not get a concise run guide, and vector/memory data is not clearly compressed into future context.

### Verification

This claim is correct.

Current code has a memory consolidation path, but it is not a Claude Code-like compaction lifecycle:

- `cozmio/src-tauri/src/memory_consolidation.rs:664` builds a consolidation packet from recent experience sources and related memories.
- `cozmio/src-tauri/src/memory_consolidation.rs:718` uses `recall_active_by_text()`, so related memory selection is still text-score based in this path.
- `cozmio/src-tauri/src/memory_consolidation.rs:775` stores the hot context as `%LOCALAPPDATA%/cozmio/human_context.md`.
- `cozmio/src-tauri/src/memory_consolidation.rs:809` builds a prompt that asks for memory operations such as `remember_episode`, `remember_reflection`, `remember_skill`, `update_hot_context`, `remove_or_supersede`, and `abstain`.

That is useful, but it is not the same as:

- versioned compaction summaries
- size/token-budget-triggered compaction
- source-to-summary provenance
- current run guide generation
- post-session summary reuse
- UI-visible restore/history

### Official practice reference

Claude Code exposes compaction as a first-class lifecycle:

- `/compact [instructions]` exists as a built-in command for compacting a conversation.
- Hooks include `PreCompact` and `PostCompact`.
- `PostCompact` receives `compact_summary`, the generated conversation summary.
- Claude Code memory docs also warn that concise memory matters: auto memory startup loading is capped at the first 200 lines or 25KB, and oversized instruction files reduce adherence.

Sources:

- https://code.claude.com/docs/en/slash-commands
- https://code.claude.com/docs/en/hooks
- https://code.claude.com/docs/en/memory

### Required design

Add a dedicated Memory Compaction Loop.

Data objects:

```text
MemoryCompactionRun
  run_id
  trigger_fact_refs
  input_memory_refs
  input_session_refs
  old_run_guide_ref
  output_compact_summary_ref
  output_run_guide_ref
  created_at
  status

MemoryCompactionArtifact
  artifact_id
  artifact_kind: compact_summary | run_guide | topic_note
  body
  source_refs
  supersedes_refs
  token_estimate
  created_at
```

Triggers:

- `human_context.md` or future run guide exceeds configured line/size budget.
- Memory store has enough new high-weight feedback or recovery records since last compaction.
- Executor session ends with file changes, failures, or user feedback.
- User manually requests "compress memory" or "整理记忆".

Output:

- A concise `run_guide.md` loaded into the model context.
- Versioned compact summaries stored with source refs.
- Raw memories remain append-only; compaction never destroys evidence.

Acceptance:

- Given a long memory file, Cozmio creates a compaction proposal with source refs.
- The compacted run guide is shorter than the source packet and contains only durable operational guidance.
- The next model context includes the compacted guide.
- The Memory page shows last compaction time, summary, source refs, and restore/history.

---

## 2. Verified Gap: Session UI Is a Log Viewer, Not a Workstation

### User claim

Sessions should feel like Claude Code/Codex: show what the executor thought, what it output, what tools it called, and what artifacts or verification happened. Current raw JSON/log output is painful.

### Verification

This claim is correct.

Current UI:

- `cozmio/src-tauri/src/components/Sessions.js:246` renders "会话详情".
- `cozmio/src-tauri/src/components/Sessions.js:271` renders "统一事件轨迹".
- `cozmio/src-tauri/src/components/Sessions.js:351` renders a generic timeline row list.
- `cozmio/src-tauri/src/components/Sessions.js:376` renders provider raw refs.
- `cozmio/src-tauri/src/components/Sessions.js:37` still exposes manual "创建自我迭代会话".

Current adapter mapping also collapses too much:

- `cozmio/src-tauri/src/executor_adapter.rs:316` maps relay progress to event kinds.
- `cozmio/src-tauri/src/executor_adapter.rs:322` maps running/progress events to `stdout`.
- `cozmio/src-tauri/src/executor_adapter.rs:347` maps trace events.
- `cozmio/src-tauri/src/executor_adapter.rs:542` maps `PreCompact` to `stdout`.
- `PostCompact` is not handled as a first-class compact summary event.

The result is a normalized event feed, but not a high-trust execution experience.

### Required design

Session Center must render three layers:

1. Universal execution narrative
   - objective
   - status
   - executor
   - duration
   - final outcome
   - user feedback controls

2. Structured episode lanes
   - Thinking: provider reasoning/thinking when available, otherwise "未提供思考流".
   - Assistant output: natural-language result.
   - Tool calls: tool name, arguments summary, status, duration.
   - Tool results: stdout/stderr/result summary, collapsed raw.
   - Files/artifacts: changed files, links, screenshots, eval results.
   - Permission and recovery: requests, denials, retry/recovery result.

3. Provider-native detail
   - Claude Code transcript JSONL.
   - Codex thread/session events.
   - Shell stdout/stderr.
   - Browser action/screenshot/DOM log.
   - Raw details are collapsed by default.

Event taxonomy must grow beyond `assistant_message`, `tool_call`, `tool_result`, and `stdout`:

```text
thinking_started
thinking_delta
thinking_completed
assistant_output
tool_call_started
tool_call_output
tool_call_completed
command_stdout
command_stderr
file_changed
artifact_created
verification_started
verification_result
compact_started
compact_completed
permission_requested
permission_denied
error
```

Acceptance:

- A Claude Code session with Bash output appears as "Tool call: Bash" plus readable command output, not a wall of stream JSON.
- If thinking data is unavailable, UI says that explicitly instead of showing nothing ambiguous.
- Raw JSON is always available but never the primary reading path.
- The same UI works for Claude Code, Codex, Shell, Browser Agent, and future adapters.

---

## 3. Verified Gap: Self-Iteration Is Manual and Project-Specific

### User claim

The current self-iteration logic is not really "Cozmio spontaneously proposes improvement"; it is a manual, project-specific tool. The claim that this is acceptable as a first step is not enough because the customized version itself has not produced product value.

### Verification

This claim is correct.

Current implementation:

- `cozmio/src-tauri/src/self_iteration.rs:23` exposes `create_self_iteration_session(user_goal: String)`.
- `cozmio/src-tauri/src/self_iteration.rs:26` reads `claude-progress.txt`.
- `cozmio/src-tauri/src/self_iteration.rs:27` reads `feature_list.json`.
- `cozmio/src-tauri/src/self_iteration.rs:28` reads `verification/last_result.json`.
- `cozmio/src-tauri/src/self_iteration.rs:29` reads `git status --short`.
- `cozmio/src-tauri/src/self_iteration.rs:30` reads recent git log.
- `cozmio/src-tauri/src/self_iteration.rs:41` produces a proposal around the provided `用户目标`.
- `cozmio/src-tauri/src/components/Sessions.js:37` exposes a manual create button.

This is a useful developer workflow, but it is not the product flywheel.

### Required design

Split self-iteration into two concepts:

1. Project Profile Adapter
   - Reads project facts from a configured profile, not hardcoded Rust paths.
   - Cozmio can ship with a Cozmio project profile as the first adapter.
   - Other repos can define `.cozmio/project.toml`.

2. Self-Iteration Proposal Engine
   - Runs when evidence crosses a threshold.
   - Inputs are facts: failed evals, repeated recovery records, user negative feedback, stale planned features, session outcomes, UI feedback.
   - Produces pending proposals, not automatic edits.

Proposal object:

```text
SelfIterationProposal
  proposal_id
  trigger_fact_refs
  project_profile_id
  observed_gap
  proposed_task
  expected_value
  risk
  acceptance_criteria
  suggested_executor
  status: pending | accepted | rejected | dispatched | completed
```

Important boundary:

- Code may count failures, stale records, user clicks, and missing verification.
- The model/agent writes `observed_gap` and `proposed_task`.
- Code must not hardcode semantic conclusions such as "this feature is valuable" or "user is stuck".

Acceptance:

- Without pressing a create button, Cozmio can generate a pending self-iteration proposal after repeated factual failure/feedback evidence.
- The proposal cites trace/eval/session/memory refs.
- The user can accept, reject, or correct it.
- Rejected/corrected proposals feed future recall.

---

## 4. Verified Gap: Vector Model Is Not in the Runtime Cognition Loop

### User claim

The vector model currently has almost no real role. It is not in the main loop, not in a standalone memory loop, not clearly compressing, embedding, recalling, or competing across intents.

### Verification

This claim is correct and is already captured in `docs/superpowers/specs/2026-05-11-vector-cognition-loop-design.md`.

Additional verified facts:

- `cozmio/cozmio_memory/src/search.rs:102` defines a hybrid search engine.
- `cozmio/cozmio_memory/src/search.rs:148` can perform vector semantic search only if an embedding provider is available.
- `cozmio/src-tauri/src/prompt_context.rs:267` still calls `recall_active_by_text()`.
- `cozmio/memory-cli/src/main.rs:310` states vector index rebuild requires sqlite-vec support.
- `cozmio/batch_embed_qwen3.py` is a manual embedding script with hardcoded paths.

### Required design

Vector is not "better search"; it is the cognition competition layer.

It must support:

- scene-to-memory recall
- feedback-to-next-decision recall
- executor-session-to-episode recall
- intent candidate competition
- external-agent context retrieval through CLI/API
- compaction candidate selection

Acceptance:

- A current scene produces multiple retrieval candidates with source refs and scores.
- The selected candidates enter prompt context.
- A user correction stored after one session changes recall ordering in a later similar scene.
- External agents can query the same memory service and receive the same provenance-rich context.

---

## 5. Verified Gap: Code Structure Is Too Coupled for Fast Iteration

### User claim

The project structure is messy, modules are large and coupled, and locating problems wastes too much context.

### Verification

This claim is materially correct.

Largest files measured on 2026-05-11:

```text
claude_code_observer.rs        2568 lines
memory_consolidation.rs        2413 lines
distill_commands.rs            2234 lines
commands.rs                    1990 lines
styles.css                     1782 lines
ledger.rs                      1505 lines
evaluation.rs                  1494 lines
main_loop.rs                    871 lines
executor_adapter.rs             848 lines
shadow_mode.rs                  847 lines
relay_bridge.rs                 833 lines
prompt_context.rs               820 lines
model_client.rs                 682 lines
```

Large files alone are not automatically bad, but in this repo the large files often mix:

- storage
- prompts
- parsing
- IPC
- UI state formatting
- model calls
- domain lifecycle
- test fixtures

This creates exactly the failure mode the user described: every change requires re-reading large unrelated regions.

### Required design

Do not start with a broad refactor. Start with boundary modules for the next product-critical loops:

```text
src-tauri/src/
  cognition/
    mod.rs
    candidate.rs
    memory_recall.rs
    compaction.rs
  executors/
    mod.rs
    event.rs
    claude_code.rs
    relay.rs
  self_iteration/
    mod.rs
    project_profile.rs
    proposal_engine.rs
  ui_contracts/
    workstation.rs
    session_episode.rs
```

Rules:

- New features land in boundary modules first.
- Existing large files become adapters/callers over time.
- No semantic labels are added to Rust facts.
- UI receives display contracts that are already grouped by purpose, not raw backend logs.

Acceptance:

- A developer can locate prompt contract, session episode contract, vector recall, compaction, and self-iteration proposal logic without scanning `commands.rs` or `memory_consolidation.rs`.
- Existing functionality still passes targeted checks.
- No large-file cleanup is marked complete until at least one product loop has moved to the new boundary.

---

## 6. Corrected Priority

The next implementation priority is not "more autonomous actions". It is:

1. RP-UI-SESSION: Session Experience Workbench.
2. RP-MEM-COMPACT: Memory Compaction Loop.
3. RP-SI-TRIGGER: Evidence-triggered Self-Iteration Proposal Engine.
4. RP-VEC: Runtime Vector Cognition Loop.
5. RP-ARCH: Boundary extraction only where needed by these loops.

The app should not claim "flywheel complete" until a feedback event changes later retrieval, later model context, and later visible behavior.

