# Executor Adapter Middle Layer Architecture

Date: 2026-05-09
Status: architecture decision
Scope: clarify Cozmio's middle layers before adding more executors

## Why This Exists

Cozmio is moving from a popup-oriented desktop assistant into a local agent workstation.

The next risk is architectural: if Claude Code becomes the product center, every future executor will force special UI, trace, memory, and permission logic. This document freezes the corrected direction:

> Claude Code is one executor provider. Cozmio Session, Executor Adapter, Trace Ledger, and Session Center are the product-level abstractions.

## Current Middle Layers

The project currently has three relevant layers.

### 1. Relay / relay-engine / relay_bridge

Role:

- Dispatch confirmed tasks to an execution backend.
- Receive `session_id`, progress, result, and errors.

Boundary:

- Relay is the execution dispatch middle layer.
- Relay is useful, but it is not a complete multi-executor abstraction.
- Relay should not leak a provider-specific UI model into the desktop app.

### 2. trace_ledger

Role:

- Record factual events.
- Connect observation, confirmation, dispatch, execution, result, verification, and memory over time.

Boundary:

- Trace Ledger is the evidence and timeline middle layer.
- It records facts, not semantic conclusions.
- It should not contain fields like `stuck`, `wrong_direction`, `task_stage`, or `user_intent`.

### 3. claude_code_observer

Role:

- Ingest Claude Code hook events.
- Capture hook facts such as `session_id`, `transcript_path`, `cwd`, `hook_event_name`, `permission_mode`, and `last_assistant_message`.

Boundary:

- This is currently a Claude Code temporary integration.
- It is not the general executor middle layer.
- It must be converted into the first provider adapter, not expanded as a special product path.

## Missing Layer

The missing layer is:

> Executor Adapter

Relay has value, but Relay does not answer how Cozmio should represent Claude Code, Codex, OpenHands, Shell, Browser Agent, or future execution providers through one product model.

Without Executor Adapter, the UI will drift into this wrong shape:

```text
Page -> Claude Code
Page -> Claude Code output
Page -> Claude Code transcript
```

The correct shape is:

```text
Page -> Cozmio Session
     -> Executor Adapter
        -> Claude Code
        -> Codex
        -> OpenHands
        -> Shell
        -> Browser Agent
```

## Integration Goals

The first integration goal is not complex autonomy.

It has two separate goals.

### Goal 1: Connect

Cozmio must know:

- whether an executor exists;
- whether it is usable;
- whether it has an active session;
- the native provider session id;
- the working directory;
- the permission mode;
- the last heartbeat or event time.

This is connection state.

### Goal 2: Observe Work

The user must see:

- what the executor is doing;
- which tools it used;
- what it output;
- whether it failed;
- what the final result was;
- what artifacts or verification evidence were produced.

This is event normalization and output display.

These two goals must not be mixed. Connection state is not the same thing as execution timeline.

## Display Model For Different Executors

Every executor emits different native data. Cozmio must not force every executor to look like a Claude Code terminal.

The Session Center should show three layers.

### 1. Common Layer

Every executor must provide this layer:

- status:
  - not connected;
  - idle;
  - running;
  - waiting for permission;
  - failed;
  - completed.
- session:
  - provider session id;
  - task summary;
  - started at;
  - updated at.
- timeline:
  - started;
  - tool call;
  - output;
  - file change;
  - result;
  - error.
- artifacts:
  - files;
  - links;
  - screenshots;
  - verification results.

### 2. Raw Layer

Each executor preserves its native source:

- Claude Code transcript;
- Codex log;
- OpenHands event stream;
- shell stdout/stderr;
- browser screenshot, DOM, and action log.

### 3. Provider Detail Layer

Each executor may add a provider-specific view:

- Claude Code:
  - messages;
  - tool calls;
  - Bash output;
  - file changes.
- Browser Agent:
  - screenshots;
  - click actions;
  - DOM changes.
- Shell:
  - stdout;
  - stderr;
  - exit code.

The product UI must not only show `Claude Code`.

The Session Center should look like:

```text
Session Center
  - Current executor: Claude Code
  - Status: running
  - Native session: claude session id
  - Timeline
  - Output
  - Tool calls
  - Artifacts
  - Raw log
```

If the executor is Codex later:

```text
Session Center
  - Current executor: Codex
  - Status: running
  - Native session: codex thread/session id
  - Same timeline
  - Same output model
```

## Claude Code Data Source

Cozmio must not rely on screenshot OCR or terminal window scraping to understand Claude Code output.

Screenshots can be visual evidence, but they are not reliable data sources.

Claude Code should be integrated through:

```text
Claude Code hooks
  -> session_id
  -> transcript_path
  -> cwd
  -> hook_event_name
  -> permission_mode
  -> last_assistant_message

transcript importer
  -> assistant message
  -> tool call
  -> tool result
  -> bash output
  -> file edit
  -> final answer
```

Allowed data sources:

- hook event;
- transcript JSONL;
- relay progress;
- process stdout/stderr;
- file changed event;
- verification result.

Forbidden primary data source:

- screen OCR of terminal text;
- brittle UI scraping of Claude Code windows;
- guessed private log paths when hook-provided `transcript_path` exists.

The desktop view may visually resemble Claude Code's terminal output, but the data must come from structured sources.

## Minimum Executor Adapter Contract

The minimum contract is:

```ts
ExecutorAdapter {
  id
  displayName
  kind
  capabilities
  connectionStatus
  startSession(input)
  ingestEvent(rawEvent)
  listSessions()
  getSessionDetail(sessionId)
  interrupt(sessionId)
}
```

Rules:

- `id` is stable and provider-specific, for example `claude-code`, `codex`, `openhands`, `shell`, `browser-agent`.
- `displayName` is UI text.
- `kind` is mechanical, not semantic.
- `capabilities` describes what the provider can do, not what it should do.
- `connectionStatus` is provider health, not task progress.
- `ingestEvent(rawEvent)` translates provider-native events into `ExecutorEvent`.
- `getSessionDetail(sessionId)` returns normalized session detail plus raw refs.

## Unified Executor Event

The unified event shape is:

```ts
ExecutorEvent {
  eventId
  cozmioSessionId
  executorId
  providerSessionId
  traceId
  timestamp
  kind
  title
  body
  severity
  rawRef
}
```

Allowed event kinds:

```text
session_started
session_ended
assistant_message
tool_call
tool_result
stdout
stderr
file_changed
permission_requested
permission_denied
artifact_created
verification_started
verification_result
error
```

Rules:

- UI reads `ExecutorEvent`, not Claude Code-specific fields.
- Claude Code-specific fields live in `rawRef` or provider detail.
- `title` and `body` are factual summaries of observed data.
- `severity` is mechanical display severity:
  - info;
  - warning;
  - error.
- Do not encode business or intent semantics in `kind`.

## Layer Boundaries

The layers are:

```text
Relay
  -> dispatch and execution lifecycle

Trace Ledger
  -> factual event evidence

Executor Adapter
  -> translate different execution providers into unified sessions/events

Session Center
  -> display unified sessions/events

Provider Detail
  -> display provider-native raw output
```

## Roadmap Change

The next implementation sequence should be adjusted.

Previous direction risk:

```text
Phase 2 Trace Ledger
Phase 3 Claude Code
Phase 4 Session Center
```

Corrected direction:

```text
Phase 5 Executor Adapter Contract
Phase 2 Trace Ledger using ExecutorEvent
Phase 3 Claude Code as ClaudeCodeAdapter
Phase 4 Session Center reading normalized session/event data
```

Reason:

- If Phase 2/3/4 continue before Executor Adapter, they will keep growing Claude Code special cases.
- Claude Code should become the first adapter, not the architecture.
- Session Center must be executor-agnostic from the beginning.

## Acceptance Criteria

This architecture decision is implemented when:

- There is an `ExecutorAdapter` trait/interface or equivalent module.
- Claude Code integration is represented as `ClaudeCodeAdapter`.
- Session Center reads normalized `ExecutorEvent` objects.
- Provider-specific raw output is behind a provider detail panel.
- No desktop page directly depends on Claude Code transcript fields for its common timeline.
- Relay remains useful as a dispatch layer but no longer defines the UI/session model.

## Final Decision

The current middle layers are useful but incomplete.

Relay has value. Trace Ledger has value. Claude Code observer has value as a temporary provider integration.

The missing product layer is Executor Adapter.

Next development should not continue making a Claude Code page prettier. It should convert Claude Code into the first executor adapter so future executors can be connected and observed through the same Cozmio session model.
