# Bytebot Executor Adapter Decision (RP-11)

## Date
2026-05-20

## Context

Cozmio's executor (`executor.rs`) is a thin routing layer: it receives `ModelOutput` with `InterventionMode::Continue` or `InterventionMode::Abstain`, maps to `ExecutionResult` (Notified/Confirmed/Executed/Skipped), logs a `FactualActionRecord`, and returns the result. The actual execution (notification, dialog, action dispatch) is the caller's responsibility. The semantic boundary principle requires that Cozmio does not pre-judge what actions mean -- it proposes and lets the user decide.

The decision queue (`decision_queue.rs`) provides JSONL-persisted `DecisionItem`s with pending/resolved/dismissed status, risk levels, alternatives, and blocked session IDs. The self-iteration system (`self_iteration.rs`) creates `PendingSessionProposal`s from fact evidence, requiring user acceptance before dispatch. Proposals carry a `suggested_executor` field (default: `"relay_executor"`, fallback: `"pending_user_or_agent_selection"`).

Bytebot is a self-hosted AI desktop agent (Apache 2.0, by Tantl Labs) that runs inside a Docker container with Ubuntu 22.04 + XFCE. It provides REST APIs for task creation (port 9991) and desktop control (port 9990), supports multiple AI providers (Anthropic, OpenAI, Gemini, LiteLLM for 100+ others), and returns results via a web UI and API. The project was archived on 2026-03-07.

## Use Cases Evaluated

### Browser/document workflows

Bytebot's full Linux desktop with Firefox and VS Code can handle multi-step browser workflows (form filling, document editing, navigation sequences) that Cozmio's observer model currently cannot execute. Cozmio observes and proposes; Bytebot could carry out the actual browser interaction.

However, Cozmio runs as a local Tauri desktop app on Windows. Bytebot runs in Docker on Linux. The user's actual browser session (with their logged-in state, cookies, extensions) is on the host machine, not inside the Bytebot container. Browser workflows that depend on the user's existing session state would require either credential injection or re-authentication inside the container -- both of which add friction and security surface.

**Verdict:** Partial fit. Useful for isolated browser tasks; poor fit for workflows that depend on the user's existing browser state.

### Vendor portal extraction

This is a strong use case for a sandboxed computer-use agent: repetitive GUI interaction with vendor portals to extract data. Bytebot's persistent environment and password manager integration (1Password, Bitwarden) could handle authentication.

However, vendor portal credentials are sensitive. Bytebot's self-hosted model means credentials stay on the user's infrastructure, but the credential passing path (password manager integration inside Docker) adds attack surface. Cozmio's proposal loop would need to pass task descriptions to Bytebot, but the actual credential flow is opaque to Cozmio.

**Verdict:** Strong use case in theory. Credential path needs hardening before adoption.

### Sandboxed desktop execution

Bytebot's containerized execution is genuinely sandboxed -- the agent operates inside a Docker container, not on the host. This is a meaningful isolation boundary that Cozmio's current executor (which runs actions on the host) does not provide.

However, this creates a split execution model: Cozmio (local Tauri app, Windows) dispatches to Bytebot (Docker container, Linux). The user must maintain a running Docker environment, configure API keys, and manage a separate service. This operational complexity is significant for a desktop user who installed Cozmio as a single app.

**Verdict:** The sandbox is valuable but the operational cost is high for Cozmio's target user.

### Tasks where Claude Code/Codex is not the right executor

Claude Code and Codex operate in text/code space. For tasks that require visual GUI interaction (clicking buttons, reading screens, navigating applications), a computer-use agent is the right tool. Bytebot fills this gap.

However, Cozmio's self-iteration system already has a `suggested_executor` field that can route to different executors. The question is whether Bytebot's value proposition (GUI automation in a sandbox) justifies the integration cost given Cozmio's current maturity.

**Verdict:** Valid gap, but premature given Cozmio's current state.

## Reject Criteria Assessment

### Unsafe credentials path

Bytebot supports password manager integration (1Password, Bitwarden) for credential management inside the container. This is a reasonable approach for self-hosted deployments. However, the credential flow from Cozmio's proposal acceptance to Bytebot's task execution is not defined. Cozmio would need to either:

1. Pass credentials through its IPC layer (unsafe -- credentials in Rust process memory)
2. Rely on Bytebot's password manager integration (requires user to configure separately)
3. Use a shared credential store with proper access controls (not yet implemented)

Without a defined credential path, there is a risk of credentials leaking through logs, crash dumps, or the JSONL decision store.

**Assessment:** UNSAFE. No defined credential path between Cozmio proposals and Bytebot execution.

### No clean trace/result return

Bytebot returns results through its web UI (live desktop view) and REST API (task status, screenshots). It does not provide a structured trace format with timestamps, action records, execution results, and error details comparable to Cozmio's `FactualActionRecord`.

Cozmio's logging system expects:
- `timestamp` (i64)
- `trace_id` (Option)
- `session_id` (Option)
- `window_title` (String)
- `event_type` (FactualEventType)
- `system_route` (SystemRoute)
- `original_judgment` (String)
- `execution_result_str` (String)
- `raw_model_text` (Option)
- `error_text` (Option)
- `user_feedback` (Option)

Bytebot's API returns task status and screenshots, not structured action traces. Integrating Bytebot results into Cozmio's trace ledger would require a translation layer that may lose fidelity.

**Assessment:** FAILS. No structured trace format compatible with Cozmio's logging.

### Too much user trust required

Adopting Bytebot as an executor requires the user to:
1. Install and maintain Docker
2. Configure Bytebot containers
3. Supply AI provider API keys (Anthropic/OpenAI/Gemini)
4. Configure password manager integration
5. Understand that actions execute in a Linux container, not on their Windows desktop

This is a significant trust and operational burden, especially when Cozmio's proposal loop (the mechanism for user approval before execution) is still being stabilized. Dispatching to an external executor before the proposal loop is reliable risks creating a system where actions execute without proper user oversight.

**Assessment:** FAILS. Too much operational trust required before proposal loop is stable.

## Decision

**DEFER**

Bytebot addresses a real gap (GUI automation in a sandbox) but fails two of three reject criteria (no clean trace return, too much trust required). The credential path is also undefined.

Adoption is premature because:
1. Cozmio's proposal loop needs to be stable and reliable before introducing external executors
2. Bytebot was archived on 2026-03-07 -- its long-term maintenance status is uncertain
3. The architectural mismatch (local Tauri app on Windows vs. Docker container on Linux) adds significant operational complexity
4. Cozmio's `suggested_executor` field already supports future executor routing -- the plumbing exists, but the trust model does not

## Evidence

- `executor.rs`: Executor is a thin routing layer (Continue/Abstain -> ExecutionResult), not an action executor. Actual execution is the caller's responsibility.
- `decision_queue.rs`: DecisionItem supports risk levels, alternatives, blocked sessions -- the proposal infrastructure exists but is not yet wired to external executors.
- `self_iteration.rs`: PendingSessionProposal has `suggested_executor` field (default `"relay_executor"`), evidence-triggered proposals require threshold crossing, user acceptance is mandatory before dispatch.
- Bytebot GitHub (github.com/bytebot-ai/bytebot): Archived 2026-03-07. Self-hosted Docker architecture. REST APIs at ports 9990/9991. No structured trace format. Password manager integration for credentials. Apache 2.0 license.

## Revisit Triggers

- Cozmio's proposal loop reaches stable operation (user acceptance flow works reliably for 2+ weeks)
- Bytebot is unarchived or a fork provides structured trace output
- A user explicitly requests GUI automation capability and is willing to operate Docker
- Cozmio adds a formal executor adapter interface that defines trace format contracts for external executors
- An alternative computer-use agent with structured trace output and simpler deployment (e.g., single binary, no Docker) becomes available
