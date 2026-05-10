# Claude Code Observability Integration Plan

Date: 2026-05-09
Status: decision-complete integration plan + partial implementation tracker
Scope: capture Claude Code session signals for Cozmio workstation

## Purpose

Cozmio must use Claude Code execution information as a real signal source. The current project now has code-level support for Claude Code hook events, transcript paths, lifecycle facts, adapter mapping, session linkage, a `cozmio-hook` stdin receiver path, Claude Code hook sessions in Session Center, and transcript JSONL lines mapped into normalized executor events; live desktop proof with real Claude Code traffic remains pending.

This plan defines how Cozmio should ingest Claude Code activity without relying on brittle UI scraping.

## Current Implementation State

Implemented:

- `cozmio/src-tauri/src/claude_code_observer.rs` exists.
- Tauri command `ingest_claude_code_hook_event(payload)` exists.
- Tauri command `get_claude_code_observer_status()` exists.
- The observer accepts required hook facts:
  - `session_id`
  - `hook_event_name`
  - `cwd`
  - `transcript_path`
  - `permission_mode`
  - `last_assistant_message`
- Hook events are recorded into the current factual trace ledger.
- `Sessions.js` can show observer connection status.
- `ClaudeCodeAdapter` maps Claude Code facts into normalized `ExecutorEvent`.
- Hook events are persisted.
- Hook receiver command/helper exists.
- Desktop binary supports `cozmio-hook` argument and reads Claude Code hook JSON from stdin before starting the Tauri UI.
- Local hook installer/preview/remove exists and preserves/merges settings.
- Transcript JSONL import exists, persists import state, resumes by line offset, skips invalid JSON lines, redacts sensitive content, and caps per-import lines.
- Transcript JSONL lines can be read as factual `TranscriptLine` records and rendered as normalized `ExecutorEvent` rows with raw refs.
- Claude Code hook-only sessions are projected into the common Session Center list.
- Session linkage exists.

Remaining non-blockers:

- Live desktop verification with real hook/transcript data remains pending.

Closed code-level non-blockers:

- `auto_link_by_cwd` is wired into hook ingestion and records only cwd/session id/trace id facts.
- `session-links.jsonl` keeps the latest bounded entries after load/append.
- Local hook installer preview/install validates `exe_path` before writing settings.

Current architecture decision:

- This module is a provider integration, not the product abstraction.
- `ClaudeCodeAdapter` is now the provider adapter under the generic Executor Adapter layer.
- Session Center common UI must consume normalized `ExecutorEvent`; Claude Code fields belong in provider detail/raw layer.

## Official Practice Basis

From official Claude Code documentation:

- Hooks are configured through `settings.json` files under user, project, local, or managed scopes.
- Claude Code hook input includes common fields such as `session_id`, `transcript_path`, `cwd`, `permission_mode`, and `hook_event_name`.
- `Stop` hook input includes `last_assistant_message`, allowing final response capture without parsing the transcript.
- `SessionStart` stdout can be added as context visible to Claude Code.
- `UserPromptSubmit`, `PreToolUse`, `PostToolUse`, `Stop`, `SubagentStop`, `SessionEnd`, `PreCompact`, and `TaskCompleted` are lifecycle events relevant to observability/control.
- Hook exit code `2` can block certain actions and feed stderr back to Claude Code.
- Claude Code settings support scopes: user, project, local, and managed. Local project settings are not committed.

Implication:

- Cozmio should integrate through hooks first.
- Transcript parsing is second-order and should use hook-provided `transcript_path`.
- Cozmio should not guess private Claude Code log locations as the primary path.

Sources:

- https://code.claude.com/docs/en/hooks
- https://code.claude.com/docs/en/settings
- https://platform.claude.com/docs/en/agent-sdk/overview

## Product Requirement

When the user works in Claude Code, Cozmio should know:

- which Claude Code session is active;
- where its transcript is;
- what project directory it runs in;
- what prompt or task was submitted;
- what tools were called;
- whether tools succeeded or failed;
- when Claude stopped;
- what final assistant message said;
- whether a task tried to complete without verification;
- whether the session is waiting for permission/user input, if available through hook/event signals.

This information must appear in the Workstation as evidence-backed session state.

The Workstation must not directly become a "Claude Code page". The product-level path is:

```text
Claude Code hook/transcript
  -> ClaudeCodeAdapter
  -> ExecutorEvent
  -> Cozmio Session
  -> Session Center common timeline
  -> Claude Code provider detail panel
```

## Data Model

### ClaudeCodeSession

Fields:

- `cozmio_trace_id: String`
- `claude_session_id: String`
- `cwd: String`
- `transcript_path: String`
- `permission_mode: String`
- `started_at: i64`
- `last_event_at: i64`
- `status: connected | active | stopped | ended | unknown | error`
- `source: claude_code_hook`
- `settings_scope: user | project | local | managed | unknown`

Status:

- Implemented at provider-observability level through hook facts, persistent hook events, transcript import state, and session linkage.
- Live desktop verification remains pending.

### ClaudeCodeHookEvent

Fields:

- `id: String`
- `cozmio_trace_id: Option<String>`
- `claude_session_id: String`
- `hook_event_name: String`
- `cwd: String`
- `transcript_path: Option<String>`
- `permission_mode: Option<String>`
- `timestamp: i64`
- `tool_name: Option<String>`
- `tool_input_summary: Option<String>`
- `tool_result_summary: Option<String>`
- `last_assistant_message: Option<String>`
- `task_subject: Option<String>`
- `raw_json_path: Option<String>`
- `redaction_status: clean | redacted | rejected`

Status:

- Hook facts and event persistence are implemented in `claude_code_observer.rs`.
- Redaction exists for imported transcript content; a richer redaction status field can still be added later.

### ClaudeCodeTranscriptRef

Fields:

- `claude_session_id: String`
- `transcript_path: String`
- `last_imported_offset: u64`
- `last_imported_at: Option<i64>`
- `import_status: not_started | imported | partial | failed`
- `error_text: Option<String>`

Status:

- Implemented as `TranscriptImportState` and transcript JSONL import in `claude_code_observer.rs`.
- Tests verify reads, resume offset, max import lines, missing file, invalid JSON lines, path traversal rejection, and isolated import-state storage.

## Storage Shape

Minimum first implementation:

- Store hook events in SQLite or existing ledger/experience store.
- If no durable table exists yet, add a narrow table rather than overloading `ActionRecord`.
- Do not store secrets from tool input.
- Store a redacted raw payload file only when needed for debugging and only under Cozmio app data, not repo.

Recommended table names:

- `claude_code_sessions`
- `claude_code_hook_events`
- `claude_code_transcript_refs`

## Hook Installation Strategy

### Stage 1: Manual Local Project Hook

Use local project scope:

- `.claude/settings.local.json`

Reason:

- It is not committed.
- It affects only this repository.
- It is safe for experimentation.

Cozmio should provide:

- an install button or command;
- a preview of the settings changes;
- a backup of any existing local settings;
- a rollback command.

Status:

- Implemented for local project scope through preview/install/remove.
- Preview/install validate `exe_path` before writing settings, preserve existing hook settings, and create backup on install.
- User-wide hook installation remains future work and must require explicit approval.

### Stage 2: User-Wide Hook Option

Later, Cozmio can offer user scope:

- `~/.claude/settings.json`

Reason:

- This supports multiple workspaces.

Constraint:

- Must require explicit user approval.
- Must show which projects will be observed.

## Hook Command Shape

Target command:

```bash
cozmio hook claude-code
```

On Windows, the hook command should be an absolute path to a Cozmio CLI/helper executable:

```json
{
  "hooks": {
    "SessionStart": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "C:\\\\Users\\\\<user>\\\\AppData\\\\Local\\\\cozmio\\\\cozmio-hook.exe claude-code"
          }
        ]
      }
    ],
    "UserPromptSubmit": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "C:\\\\Users\\\\<user>\\\\AppData\\\\Local\\\\cozmio\\\\cozmio-hook.exe claude-code"
          }
        ]
      }
    ],
    "PreToolUse": [
      {
        "matcher": "*",
        "hooks": [
          {
            "type": "command",
            "command": "C:\\\\Users\\\\<user>\\\\AppData\\\\Local\\\\cozmio\\\\cozmio-hook.exe claude-code"
          }
        ]
      }
    ],
    "PostToolUse": [
      {
        "matcher": "*",
        "hooks": [
          {
            "type": "command",
            "command": "C:\\\\Users\\\\<user>\\\\AppData\\\\Local\\\\cozmio\\\\cozmio-hook.exe claude-code"
          }
        ]
      }
    ],
    "Stop": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "C:\\\\Users\\\\<user>\\\\AppData\\\\Local\\\\cozmio\\\\cozmio-hook.exe claude-code"
          }
        ]
      }
    ],
    "SessionEnd": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "C:\\\\Users\\\\<user>\\\\AppData\\\\Local\\\\cozmio\\\\cozmio-hook.exe claude-code"
          }
        ]
      }
    ]
  }
}
```

Implementation note:

- Do not commit this exact file.
- Generate it locally.
- Merge into existing settings safely.
- Respect Claude Code's hook review behavior; user may need to review hooks in Claude Code.

## Hook Receiver Behavior

### Input

Reads JSON from stdin.

Status:

- App command ingestion exists.
- CLI/stdin receiver helper is implemented.

### Mandatory validation

- JSON must parse.
- `hook_event_name` must exist.
- `session_id` must exist for session-linked events.
- `cwd` must be absolute.
- `transcript_path`, if present, must be normalized.
- Reject paths containing traversal sequences.

### Redaction

Do not store:

- environment variables;
- API keys;
- `.env` contents;
- credential file content;
- full command output if over configured limit;
- tool input bodies from sensitive paths.

For tool events:

- Store tool name.
- Store a short summary.
- Store paths if safe.
- Store command string for Bash only after redaction.

### Output

Default:

- exit 0;
- no stdout except for events where context injection is intentional.

For `SessionStart`:

- Cozmio may output a short context block only after user enables "inject Cozmio context into Claude Code".
- Default first implementation should not inject context; observe only.

For blocking:

- Do not block tools in first implementation.
- Later use exit code 2 only for explicit safety policies.

## Transcript Import Design

### Principle

Use `transcript_path` from official hook input. Do not guess paths.

Status:

- `transcript_path` is captured when present.
- Transcript import is implemented with persisted import state and line-offset resume.
- Screenshots/OCR/terminal scraping remain forbidden as primary data source.

### Import timing

- On `Stop`: import from transcript path up to current end.
- On `SessionEnd`: import final transcript.
- On user opening session detail: lazy import if transcript exists and not imported.

### Parser

The transcript is expected to be JSONL. Parser must:

- read line by line;
- skip invalid lines with error record;
- cap imported line count per run;
- cap stored content per message;
- preserve raw line reference offset;
- redact secrets;
- classify only mechanical event types.

Allowed mechanical types:

- user_message
- assistant_message
- tool_use
- tool_result
- system_event
- unknown

Forbidden semantic types:

- stuck
- wrong_direction
- user_confused
- high_value_task
- task_stage

### Mapping To Cozmio Timeline

Transcript events map to `ExecutionTimelineEvent`:

- `timestamp`
- `source = claude_code_transcript`
- `source_ref = transcript_path#line_offset`
- `event_kind`
- `title`
- `body_summary`
- `tool_name`

The UI may show transcript excerpts, but must never show raw JSON as the primary experience.

## Workstation UI Behavior

### Connected state

Shows:

- Claude Code session id
- cwd
- transcript connected
- last event time
- permission mode

Status:

- Basic observer status exists.
- Full connected card with transcript import status is pending.

### Not connected

Shows:

- "Claude Code 观测未连接"
- "安装本项目 Hook 后，Cozmio 才能显示 Claude Code 会话过程。"
- button: "安装本地 Hook"

### Active session

Shows:

- current user prompt summary
- latest tool call
- latest assistant stop message if available
- transcript import status

### Error state

Shows:

- hook parse error;
- permission error;
- transcript path unavailable;
- transcript import failed;
- rollback action.

## Monitoring Requirements

Cozmio must monitor:

- Claude Code hook event arrival rate;
- last hook event timestamp;
- sessions without transcript path;
- transcript import errors;
- hook command failures;
- hook events rejected by validation;
- events redacted due to sensitive content;
- sessions with no Stop/SessionEnd after long time;
- tool failures from PostToolUse if available.

UI must surface:

- connected / disconnected / stale;
- last event time;
- error count;
- transcript import status.

## RP Breakdown

Implementation order after Executor Adapter decision:

1. CC-A0: Define `ClaudeCodeAdapter` against the generic Executor Adapter contract.
2. CC-1: Persist hook event/session models.
3. CC-2: Build hook receiver CLI/command.
4. CC-3: Local hook installer.
5. CC-4: Transcript import.
6. CC-5: Session linkage.
7. CC-6: UI integration through normalized `ExecutorEvent`.

Do not expand provider-specific UI before CC-A0.

### CC-A0: ClaudeCodeAdapter

Files:

- `cozmio/src-tauri/src/executor_adapter.rs`
- `cozmio/src-tauri/src/claude_code_observer.rs`
- `cozmio/src-tauri/src/commands.rs`
- `cozmio/src-tauri/src/components/Sessions.js`

Tasks:

- Add adapter info:
  - `id = "claude-code"`
  - `display_name = "Claude Code"`
  - `kind = "coding_agent"`
- Map observer connection state to `ExecutorConnectionStatus`.
- Map hook events to normalized `ExecutorEvent`.
- Keep `transcript_path`, raw hook payload refs, and `last_assistant_message` in provider detail/raw refs.

Acceptance:

- Session Center common timeline can render Claude Code hook events without reading Claude-specific fields.
- Provider detail can still show transcript path and last assistant message.
- Missing hook connection shows `未连接`.

### CC-1: Add Hook Event Types And Store

Files:

- `cozmio/src-tauri/src/claude_code_observer.rs`
- `cozmio/src-tauri/src/main.rs`
- `cozmio/src-tauri/src/commands.rs`

Tasks:

- Define data structs:
  - `ClaudeCodeSession`
  - `ClaudeCodeHookEvent`
  - `ClaudeCodeTranscriptRef`
- Add persistence.
- Add command `get_claude_code_observer_status`.

Acceptance:

- Unit test stores a valid `Stop` event with session id and transcript path.
- Unit test rejects malformed JSON and path traversal.

Current status:

- Implemented and reviewed.
- Unit tests cover valid event persistence, filtering, truncation, malformed input, and empty files.

### CC-2: Build Hook Receiver CLI/Command

Files:

- `cozmio/cozmio-cli/*` or new helper crate
- `cozmio/src-tauri/src/claude_code_observer.rs`

Tasks:

- Read stdin JSON.
- Validate common fields.
- Redact.
- Write event to Cozmio store.
- Exit 0 on success.

Acceptance:

- Piping sample hook JSON into receiver creates an event.
- Receiver does not panic on unknown hook event.
- Receiver stores `last_assistant_message` from Stop.

Current status:

- Implemented.
- Receiver reads JSON from a reader/stdin helper and rejects empty, invalid, or missing-field input.

### CC-3: Local Hook Installer

Files:

- `cozmio/src-tauri/src/commands.rs`
- `cozmio/src-tauri/src/components/Settings.js`
- `cozmio/src-tauri/src/components/Sessions.js`

Tasks:

- Add command `preview_claude_code_hook_install`.
- Add command `install_claude_code_local_hooks`.
- Add command `remove_claude_code_local_hooks`.
- Merge settings safely.
- Back up previous `.claude/settings.local.json`.

Acceptance:

- Preview shows exact events to install.
- Install preserves unrelated settings.
- Remove deletes only Cozmio hook entries.

Current status:

- Implemented with preview/install/remove.
- Preview merge blocker is fixed.
- `exe_path` validation is implemented before preview/install writes: empty, relative, and path-traversal values are rejected.

### CC-4: Transcript Import

Files:

- `cozmio/src-tauri/src/claude_code_transcript.rs`
- `cozmio/src-tauri/src/executor_session_registry.rs`

Tasks:

- Import JSONL from hook-provided transcript path.
- Track offset.
- Map entries to timeline events.
- Redact content.

Acceptance:

- Valid JSONL imports timeline events.
- Invalid JSONL line creates import warning but does not fail full import.
- Transcript from unapproved path is rejected.

Current status:

- Implemented.
- Import state persistence is fixed and remaining tests now isolate `COZMIO_IMPORT_STATES_DIR`.

### CC-5: Session Linkage

Files:

- `cozmio/src-tauri/src/executor_session_registry.rs`
- `cozmio/src-tauri/src/relay_bridge.rs`
- `cozmio/src-tauri/src/claude_code_observer.rs`

Tasks:

- Link Claude Code session to Cozmio trace by cwd and active dispatch window.
- Allow manual linking from UI when automatic link is ambiguous.
- Store source refs.

Acceptance:

- A hook event from cwd `D:/C_Projects/Agent/cozmio` can appear under a Cozmio self-iteration session.
- Ambiguous sessions show "需要手动关联".

Current status:

- Implemented.
- `auto_link_by_cwd` is wired into hook ingestion and persists `link_method=auto_cwd` only when the cwd mechanically matches a single recent Cozmio trace.

### CC-6: UI Integration

Files:

- `cozmio/src-tauri/src/components/Sessions.js`
- `cozmio/src-tauri/src/components/Settings.js`
- `cozmio/src-tauri/src/styles.css`

Tasks:

- Add Claude Code connection card.
- Add transcript timeline source.
- Add install/rollback controls.

Acceptance:

- If hooks are not installed, UI says not connected.
- If hooks are installed and events arrive, UI shows session id, cwd, last event, transcript status.

Current status:

- Basic observer status exists in Sessions page.
- Full provider detail and transcript timeline remain pending.

## Verification Commands

Minimum:

- `cargo check -p cozmio`
- `cargo test -p cozmio claude_code`
- `cargo test -p cozmio --test semantic_boundary`

Manual:

- Start Claude Code in the Cozmio repo.
- Submit a prompt.
- Confirm hook events appear in Cozmio.
- Stop session.
- Confirm transcript path is captured.
- Open Cozmio session detail and see timeline.

## Security Requirements

- Hook input is untrusted.
- Quote all shell paths.
- Use absolute hook command path.
- Do not store secrets.
- Do not auto-install user-global hooks without explicit approval.
- Do not block Claude Code tools until blocking policy is separately implemented and tested.

## Done Means

Cozmio can truthfully say:

- "Claude Code 观测已连接";
- "当前 session id 是 claude-session-123";
- "transcript path 是 C:/Users/<user>/.claude/projects/<project>/<session>.jsonl";
- "最近一次工具调用是 Bash";
- "Claude Code 最后输出是：已完成本轮修改并运行验证。";
- "这些事件来自官方 hook 输入或 hook-provided transcript path."

Current done state:

- Cozmio can ingest and persist Claude Code hook payloads, install local hooks, import hook-provided transcript JSONL, link sessions, and expose normalized executor events through `ClaudeCodeAdapter`.
- Cozmio can claim code-level Claude Code observability stack completion after 181 unit tests and 3 semantic boundary tests passed.
- Cozmio still needs live desktop verification with real Claude Code hook/transcript data before claiming user-visible product completion.
