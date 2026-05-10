# Cozmio Complete Execution Roadmap

Date: 2026-05-09
Status: canonical roadmap + progress index
Scope: convert product direction into executable RP sequence

## Purpose

This document turns the Cozmio self-iteration workstation direction into an execution roadmap that future agents can follow without re-deciding the product shape.

The plan is intentionally larger than the immediate MVP. Cozmio needs one clear map now because the current strategic clarity may not be available in later sessions.

## North Star

Cozmio should become the local workstation for real AI agent work.

It earns "cyber boss" behavior only after it can reliably:

1. observe local work facts;
2. create task sessions;
3. dispatch executors;
4. show real execution state;
5. record trace evidence;
6. verify outcomes;
7. write provenance-backed memory;
8. evaluate whether future behavior improved.

## Current Ground Truth

Existing project assets:

- Desktop runtime already observes active window facts.
- Runtime already has explicit `request_user_attention` tool-call routing.
- Relay bridge already dispatches confirmed tasks.
- Executor Adapter and normalized multi-executor event model exist; Session Center reads normalized executor events.
- Memory store already has natural-language `body` plus metadata/source refs.
- Verification flywheel exists through `verification/last_result.json`, `feature_list.json`, and `claude-progress.txt`.
- Desktop UI has been partially rebuilt into Chinese workstation navigation, SVG icons, readable system sans typography, category-based Settings, and cleaned visible Memory/History copy. Live screenshot verification is still pending.
- Trace Ledger persists factual JSONL events and is aligned with the Executor Adapter event contract at code level.
- Claude Code observability stack exists at code level: adapter mapping, hook persistence, hook receiver, local hook installer, transcript JSONL import, import-state persistence, and session linkage.
- Self-iteration proposal command exists and reads flywheel files/git facts. Dispatch confirmation from that proposal is not complete.
- Web UI exists, but it is not the local desktop execution workstation.

Strategic correction:

- Popup optimization is no longer the project center.
- Popup is a notification surface.
- The project center is the workstation/session/trace/memory/eval loop.
- Claude Code is not the product architecture. Claude Code must become the first Executor Adapter.

## Progress Snapshot

Current flywheel state on 2026-05-09:

| Item | Status | Evidence |
|------|--------|----------|
| Phase 0 direction freeze | Implemented | `feature_list.json` current task is `SELF-ITERATION-WORKSTATION`; `claude-progress.txt` names workstation as current main task. |
| Phase 1 desktop product shell | Implemented, visual verification pending | `App.js`, `Settings.js`, `MemoryInspector.js`, `HistoryList.js`, and `styles.css` updated; `node --check` and `cargo check` passed. |
| Phase 2 trace ledger minimum | Implemented at code level | `trace_ledger.rs` persists factual JSONL events and validates against semantic labels; live UI evidence remains. |
| Phase 3 Claude Code observer minimum | Implemented at code level | Hook facts, persistence, receiver, installer, transcript importer, session linkage, automatic cwd-based linking, bounded session-link persistence, hook `exe_path` validation, and adapter conversion exist. |
| Phase 4 Session Center minimum | Implemented at code level, visual verification pending | `Sessions.js` prefers normalized `executor_events`; live UI evidence and richer provider details remain. |
| Phase 5 Executor Adapter Contract | Implemented as minimum contract | `executor_adapter.rs`, `list_executor_adapters`, `list_executor_events`, detail `executor_events`, and Session Center normalized timeline exist. |
| Phase 6 Self-Iteration Session Creator | Partially implemented | `self_iteration.rs` creates pending proposal packet from facts; review-to-dispatch flow remains. |
| Phase 7+ memory/eval/shadow/autonomy/recovery/demo | Not implemented for new workstation line | Older memory foundations exist, but provenance workbench, eval harness, shadow mode, autonomy budget, recovery loop, and public demo are not complete. |

## Canonical Order After Executor Adapter Decision

The original roadmap listed Trace Ledger, Claude Code observability, and Session Center before Executor Adapter. That order is now corrected.

Canonical execution order from this point:

1. Finish Phase 1 / Session Center visual screenshot verification with real Claude Code hook/transcript data.
2. Add future executor adapter specs and provider details.
3. Complete self-iteration proposal review and dispatch.
4. Continue memory provenance, eval harness, shadow mode, autonomy budget, recovery, and demo work.

Reason:

- Relay is dispatch lifecycle.
- Trace Ledger is factual evidence.
- Executor Adapter is the missing translation layer.
- Session Center must read Cozmio sessions/events, not Claude Code-specific data.

## Master Execution Order

### Phase 0: Freeze Direction And Protect The Flywheel

Goal:

- Make it impossible for future sessions to drift back into popup-first work without noticing.

Deliverables:

- `feature_list.json` current task becomes `SELF-ITERATION-WORKSTATION`.
- `claude-progress.txt` starts with the workstation roadmap and next RP.
- `verification/last_result.json` records plan-only verification once docs are updated.
- Existing popup feature is labelled "enabling infrastructure".

Acceptance:

- Reading only `claude-progress.txt` must tell a future agent the next correct task is not popup polish.
- Reading only `feature_list.json` must show `SELF-ITERATION-WORKSTATION` as current.

### Phase 1: Desktop Product Shell Rebuild

Goal:

- Make the desktop app visually trustworthy before adding complex session features.

Deliverables:

- Simplified Chinese default UI.
- Stable icon system.
- Settings/use separation.
- Codex-like settings page.
- Readable typography and contrast.

Acceptance:

- Screenshot at 1125x852: labels readable without zoom.
- No default visible `CONFIG`, `MODEL`, `Refresh`, `SAVE`, `STATUS`, `HISTORY`, `MEMORY` labels.
- Left nav uses actual icons or inline SVG, not emoji/decorative unicode.
- Workstation and Settings are separate information architectures.

### Phase 2: Trace Ledger Foundation

Goal:

- Every observation, judgment, dispatch, executor event, verification, memory write, and user decision can be connected.

Deliverables:

- Trace id model.
- Trace event table/store.
- Tauri commands for trace/session reads.
- First trace UI section in session detail.

Acceptance:

- A confirmed dispatch creates trace events for proposal, confirmation, dispatch, relay status, and result/error.
- Trace events use factual event kinds and source refs, not semantic conclusions.
- Trace events can reference normalized `ExecutorEvent` source refs after Phase 5.

### Phase 3: Claude Code Observability Integration

Goal:

- Use Claude Code official hooks/session inputs and transcript paths through `ClaudeCodeAdapter` instead of scraping unknown UI state.

Deliverables:

- Project-local hook installer or instructions.
- Cozmio hook receiver CLI/command.
- Hook event ingestion.
- Transcript path registry.
- Safe transcript import adapter.

Acceptance:

- When Claude Code fires a hook, Cozmio records `session_id`, `transcript_path`, `cwd`, `hook_event_name`, and sanitized event payload.
- Cozmio can link a Claude Code session to a Cozmio execution session.
- If hooks are not installed, UI shows "未连接", not fake running state.
- Common Session Center timeline reads normalized executor events, not Claude Code private fields.

### Phase 4: Desktop Session Center

Goal:

- The user sees local task sessions as the main product object.

Deliverables:

- `Sessions.js` or equivalent desktop page.
- Empty/pending/running/completed/failed/unknown states.
- Session cards.
- Session detail timeline.

Acceptance:

- No sessions: empty state appears.
- Pending confirmation: pending session appears with source facts.
- Relay dispatch: running session appears with real relay/session id.
- Completed/failed: result/error appears from actual execution source.
- Provider-specific raw output appears only in provider detail panels.

### Phase 5: Executor Adapter Contract

Goal:

- Future executors can plug into the same workstation without one-off UI/data models.
- This phase is now the immediate next architecture phase before expanding Trace/Claude Code/Session Center.

Deliverables:

- `ExecutorAdapter` trait/interface.
- Claude Code/Codex local executor adapter spec.
- Adapter capability description.
- Standard event model.

Acceptance:

- Session Center does not care whether events came from Relay, Claude Code hook, Codex, or future executor.
- Missing adapter capability shows unavailable/unknown, not fabricated state.

### Phase 6: Self-Iteration Session Creator

Goal:

- Cozmio can create a "help build Cozmio" session from local flywheel facts.

Deliverables:

- `create_self_iteration_session(goal)` command.
- Reads `claude-progress.txt`, `feature_list.json`, `verification/last_result.json`, git status, recent commits.
- Builds factual packet.
- Model writes proposal/rationale.
- User confirms dispatch.

Acceptance:

- Packet includes facts and source refs.
- Rust code does not generate semantic labels like "wrong direction" or "stuck".
- User can inspect the packet before dispatch.

### Phase 7: Memory Provenance Workbench

Goal:

- Long-term memory becomes a trustworthy context source for Cozmio and other agents.

Deliverables:

- Memory note UI.
- Source refs displayed.
- Used-by-session tracking.
- Reject/supersede controls.
- CLI recall markdown output.

Acceptance:

- Memory primary content is natural-language body.
- Metadata is shown as provenance/indexing, not meaning.
- User can see why a memory exists and where it was reused.

### Phase 8: Agent Eval Harness

Goal:

- Cozmio can prove behavior improved after prompt/context/policy/tool changes.

Deliverables:

- Eval case schema.
- Eval runner.
- Golden scenes from real sessions.
- Regression cases for overreach and weak evidence.
- Eval result written to verification.
- Runtime behavior eval from actual ShadowProposal lifecycle records.

Acceptance:

- At least 5 eval cases exist:
  - product-direction discussion;
  - relay failure;
  - screenshot-only weak evidence;
  - user correction;
  - completed executor session.
- Running evals produces pass/fail output and a JSON result file.
- Behavior eval cases can use actual proposal/accept/reject/convert records, not only static source scans.

### Phase 9: Shadow Mode And Human Decision Queue

Goal:

- Cozmio safely learns when it would act before it is trusted to act.

Deliverables:

- Shadow proposal store.
- Decision queue UI.
- Approve/reject/convert-to-session actions.
- Feedback creates eval cases and memory candidates.

Acceptance:

- Cozmio can say "我本来会创建会话" without actually dispatching.
- User can accept/reject shadow decisions.
- Rejected shadow decisions become eval cases.

### Phase 10: Autonomy Budget And Recovery Loop

Goal:

- Cozmio can execute low-risk work with bounded autonomy and recover from failures.

Deliverables:

- Autonomy modes:
  - `observe_only`
  - `confirm_dispatch`
  - `auto_dispatch_low_risk`
- Per-session budgets:
  - time
  - tool count
  - file scope
  - retry limit
  - executor count
  - mutation level
- Failure taxonomy:
  - context insufficient
  - permission blocked
  - executor unavailable
  - tests failed
  - verification missing
  - memory conflict
  - model overreach

Acceptance:

- Low-risk auto dispatch cannot edit code or run destructive commands.
- Failures route to specific recovery actions.
- Budget exhaustion stops execution and creates a user decision.

### Phase 11: Public Demo And Payment Wedge

Goal:

- The outside story matches the real product.

Deliverables:

- Web copy updated from popup/hardware to local agent workstation.
- Demo script:
  - Cozmio observes product discussion;
  - creates self-iteration session;
  - dispatches executor;
  - shows trace/timeline;
  - verifies;
  - writes memory/eval.
- Teacher/investor talk track.

Acceptance:

- Demo uses real session state.
- Public page does not claim cyber boss autonomy before it exists.
- Story explains why this can become paid infrastructure.

## Immediate RP Pack

Initial RP pack status:

1. Phase 0 direction freeze: implemented.
2. Phase 1 desktop shell rebuild: implemented, screenshot verification pending.
3. Phase 2 trace ledger minimum: implemented at code level.
4. Phase 3 Claude Code hook ingestion/observability stack: implemented at code level.
5. Phase 4 session center minimum: implemented at code level, screenshot verification pending.
6. Phase 5 Executor Adapter Contract: implemented as minimum contract.

The next pack proves and hardens the first executor-agnostic workstation:

1. Capture desktop screenshots for adapter cards and normalized timeline with real Claude Code hook/transcript data.
2. Keep Claude Code transcript/log details in provider-specific detail.
3. Add future adapter specs for Codex, OpenHands, Shell, and Browser Agent.

## Verification Standard For Every Phase

Each phase must update:

- `verification/last_result.json`
- `feature_list.json`
- `claude-progress.txt`

Each phase must include:

- commands run;
- manual UI evidence if UI changed;
- remaining risks;
- next-session handoff.

## Forbidden Shortcuts

- Do not make a fake session UI using demo data inside desktop runtime.
- Do not infer semantic states in Rust.
- Do not make prompt changes the only implementation.
- Do not scrape Claude Code private files before using official hooks/transcript paths.
- Do not claim execution visibility without real `session_id`, `transcript_path`, relay id, process state, or result source.
- Do not make JSON the memory meaning layer.
- Do not mix Chinese and English user-facing UI without an i18n system.

## Done Means

The roadmap is considered executed when:

- Cozmio desktop opens to a readable Chinese workstation.
- It can show local sessions.
- It can ingest Claude Code hook events or explicitly show not connected.
- It can create a self-iteration session from project facts.
- It can dispatch or stage execution through a real executor.
- It can show trace, result, verification, and memory provenance.
- It can run evals against at least 5 real scenarios.

## Remaining Plan Inventory

Completed or mostly completed:

- Direction freeze.
- Desktop shell rebuild code pass.
- Trace Ledger JSONL persistence and adapter-aligned factual event validation.
- Claude Code hook observer / adapter / receiver / installer / transcript importer / session linkage stack.
- Session Center normalized event code path.
- Self-iteration proposal skeleton and dispatch path.
- Executor Adapter minimum contract.
- Memory provenance workbench code path.
- Eval case schema, fixtures, fixture import, and deterministic runner.
- Shadow Mode code path and thin decision queue projection.
- Runtime behavior eval over ShadowProposal lifecycle records.
- Phase 9.5 minimum code path: `cozmio-hook` receiver, Claude Code hook sessions in Session Center, transcript JSONL lines mapped into normalized executor events.

Still incomplete:

- Live desktop screenshot verification for Phase 1.
- Live desktop screenshot verification for Phase 1 and normalized Session Center.
- Live Shadow Mode proof in Tauri UI.
- Real Claude Code hook/transcript evidence shown in Session Center from an actual installed hook invocation.
- Other-agent markdown recall polishing.
- Live model/Agent-output eval cases backed by real Shadow Mode and Claude Code transcript evidence.
- Full human decision queue beyond shadow proposal projection.
- Autonomy budget and recovery loop.
- Public demo/payment narrative backed by real session evidence.
