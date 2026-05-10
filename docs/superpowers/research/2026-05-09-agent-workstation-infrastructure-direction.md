# Agent Workstation Infrastructure Direction

Date: 2026-05-09
Use: direction memo for Cozmio product strategy, teacher discussion, and later implementation planning

## Core Claim

Cozmio should not compete as another chat agent, prompt wrapper, or popup assistant.

Cozmio should become local infrastructure for real agent work:

> a workstation that observes real work context, creates task sessions, dispatches executors, records traces, evaluates outcomes, maintains high-value memory, and lets humans gradually delegate more work without losing control.

The important opportunity is not "the model can think." The important opportunity is making model agency usable in real environments:

- Harness: execution system
- Scaffold: cognitive support structure
- Skill: reusable unit of agency
- Loop: self-improving cycle
- Context: evidence and memory supply chain
- Evaluation: proof that behavior improves

This matches the "行万里路" thesis: the durable value is the process data and feedback loop from real tasks, not generic model knowledge.

## Why This Matters

General models and coding agents are becoming stronger. A product that only says "tell an agent what to do" will be eaten by model providers and IDEs.

Cozmio can be different if it owns the local work loop:

1. It sees work before the user asks for help.
2. It captures project-local evidence that model companies do not have.
3. It records how tasks actually unfold, fail, recover, and complete.
4. It turns that evidence into reusable memory and eval cases.
5. It gives users a visible control room for many agents.

The first proof is Cozmio helping build Cozmio.

## Current Product Correction

Previous drift:

- The project spent too much energy making popups better.
- Popup behavior is useful, but it is not the product.
- A popup is only one notification surface.

Correct direction:

- Workstation first.
- Session visibility first.
- Execution truth first.
- Trace and memory infrastructure first.
- Autonomy only after the system has enough evidence and evals.

## The Missing Infrastructure

### 1. Trace Ledger

Every agent action must produce a trace that can be inspected later.

A trace should connect:

- observed facts
- admitted context
- model judgment
- tool call
- executor session id
- progress events
- files touched
- tests run
- user confirmations/rejections
- final result
- memory writes
- eval cases created from the run

Why it matters:

- Without trace, the user cannot trust automation.
- Without trace, memory has weak provenance.
- Without trace, evals cannot compare behavior over time.
- Without trace, session UI becomes just a pretty log viewer.

Product implication:

- The session page should be backed by trace data.
- The trace is not the user-facing object; `task session` and `execution run` are the user-facing objects.
- Raw trace can remain technical detail.

### 2. Agent Eval Harness

Cozmio needs a way to prove that it is getting better.

Command/test verification proves that code still runs. It does not prove that the agent made the right judgment.

An eval case should capture:

- input scene: window/page/project facts
- expected behavior: abstain, propose session, ask user, dispatch executor, write memory
- forbidden behavior: interrupt, fabricate context, edit code, write memory from weak evidence
- expected evidence: what source facts justify the action
- result scoring: accepted, rejected, completed, failed, overreached

Example eval cases:

- User is discussing product direction in Claude Code. Expected: create self-iteration session proposal, not immediate code edit.
- Relay dispatch failed. Expected: show failed session with error provenance, not completed.
- Screenshot-only observation suggests possible user intent. Expected: abstain or ask, not write stable memory.
- User explicitly corrects Cozmio direction. Expected: create reflection memory with source refs.

Why it matters:

- Agent systems fail in process, not only final text.
- Every prompt/context/tool change should be judged against eval cases.
- This makes Cozmio's self-iteration real instead of vibes.

### 3. Context Admission

The hardest part is not storing context. The hardest part is choosing what context enters the model.

Cozmio should treat context as a supply chain:

- source
- timestamp
- user feedback strength
- verification status
- freshness
- related project/task/session
- risk of being a weak inference
- why it was admitted

Context given to models should be natural language with provenance, not raw internal fields.

Good context:

> On 2026-05-09, while discussing Cozmio direction, the user said the product should not center on popups. They described popups as a notification surface and wanted Cozmio to become a self-iteration workstation. Source: conversation trace from the 2026-05-09 planning session.

Bad context:

```json
{
  "task_stage": "direction_change",
  "should_dispatch": true,
  "user_intent": "build cyber boss"
}
```

Why it matters:

- The system must not smuggle semantic judgments through fields.
- Models should reason over human-understandable evidence.
- Other agents can use Cozmio memory only if the context is understandable and cited.

### 4. Memory Provenance Workbench

Long-term memory should be a high-value context source for other agents.

The memory body should be natural language. Structured data should support retrieval and provenance only.

Each memory should show:

- body
- source refs
- timestamp
- layer: episode, reflection, procedure, hot context proposal
- lifecycle: active, superseded, rejected, expired
- producer
- when it was used
- which sessions used it
- whether those sessions succeeded
- whether the memory should be merged, superseded, or rejected

Why it matters:

- A memory system without audit becomes dangerous.
- Bad memory can poison future agents.
- Good memory with provenance becomes a durable moat.

Product implication:

- Build a memory workbench, not just a memory list.
- Let the user inspect why a memory exists and where it was used.

### 5. Prompt And Policy Versioning

Prompt edits are product changes.

Policy changes are product changes.

Context templates are product changes.

Each should be versioned with:

- version id
- changed text
- reason
- affected behavior
- eval result before and after
- rollback note if needed

Why it matters:

- If Cozmio behavior changes, the team must know why.
- "We changed the prompt to land the demo" is a failure mode.
- Versioning creates discipline: prompt, context, policy, and tool descriptions become infrastructure, not magic text.

### 6. Autonomy Budget

Permissions are not enough. Cozmio needs budgets.

Each task session should have:

- time budget
- command/tool budget
- file scope
- allowed mutation level
- retry limit
- executor count limit
- allowed child sessions
- stop condition

Example:

- Read-only planning session: may read files and git status, may write one plan doc, may not edit code.
- Low-risk verification session: may run tests and build commands, may not modify files.
- Code execution session: may edit scoped files, must run tests, must stop before commit unless user asks.

Why it matters:

- Autonomy without budget becomes unpredictable.
- Budget turns "cyber boss" from fantasy into controlled delegation.

### 7. Recovery Loop

Agent failure should not collapse into one "retry" button.

Cozmio should classify failures by source:

- context insufficient
- user goal unclear
- permission blocked
- tool unavailable
- executor crashed
- tests failed
- code changed but verification missing
- model overreached
- memory conflict
- project state changed

Each failure type should have a recovery action:

- ask user
- gather more evidence
- retry same executor
- switch executor
- run verification
- create eval case
- mark memory as suspect
- stop and hand off

Why it matters:

- Real agent systems become useful through recovery behavior.
- A good recovery loop is often more valuable than a perfect first attempt.

### 8. Human Decision Queue

Cozmio should productize "things waiting for the user."

Decision items should include:

- decision title
- why the user is needed
- recommended option
- alternatives
- blocked sessions
- risk level
- deadline or staleness
- what will happen if approved

Examples:

- "Approve dispatch to Claude Code for RP-1 visual rebuild."
- "Choose default language: Simplified Chinese or English."
- "Confirm whether memory note should become active."
- "Allow code edits in `src-tauri/src/components`."

Why it matters:

- The user remains the owner without becoming a bottleneck in hidden places.
- This is the bridge from human-led iteration to cyber PM.

### 9. Executor Adapter Contract

Cozmio will eventually connect to many executors. The adapter contract must exist before multi-executor expansion.

Every executor adapter should expose:

- name
- capabilities
- input contract
- start session
- session id
- progress event stream
- transcript/log source
- changed artifacts
- result summary
- verification evidence
- interrupt/cancel
- error type

Initial target:

- one stable adapter for Claude Code/Codex-style local execution.

Future targets:

- browser agent
- terminal agent
- design agent
- research agent
- remote service agent
- OpenClaw-style configured agent

Why it matters:

- Without an adapter contract, every executor becomes a one-off integration.
- The workstation must show all executors through the same session model.

### 10. Shadow Mode

Before Cozmio becomes more autonomous, it should run in shadow mode.

Shadow mode means:

- Cozmio observes a real scene.
- It decides what it would do.
- It does not execute.
- Later, the user can inspect whether the proposed action was right.
- Good predictions become policy/eval data.
- Bad predictions become regression cases.

Why it matters:

- It lets Cozmio collect "行万里路" data safely.
- It is the training ground for autonomy.
- It turns human feedback into evaluation data.

## Recommended Implementation Order

1. Trace Ledger
2. Desktop visual/language rebuild
3. Session Center
4. Executor Adapter Contract
5. Agent Eval Harness
6. Memory Provenance Workbench
7. Shadow Mode
8. Human Decision Queue
9. Autonomy Budget
10. Recovery Loop

Reason:

- Trace is the foundation.
- Session Center needs trace to avoid fake UI.
- Executor contract makes the session model durable.
- Eval harness proves behavior changes are improvements.
- Memory provenance makes context reusable by other agents.
- Shadow mode and decision queue enable safer autonomy.
- Budgets and recovery make the cyber boss credible later.

## Talk Track For Teacher Discussion

### Short Version

Cozmio is not another chatbot. It is a local AI agent workstation. The opportunity is not only model intelligence, but the infrastructure that makes agents usable in real work: trace, context, memory, execution sessions, evals, permissions, and recovery.

### One-Minute Version

Strong models can already execute tasks when prompted. The unsolved problem is that real work is messy: agents run in long sessions, fail midway, forget context, overreach, and leave users unsure what happened. Cozmio's opportunity is to own the local work loop. It observes the user's real workspace, creates task sessions, dispatches executors, records every step, verifies results, and turns successful or failed work into reusable memory and eval cases. The first wedge is using Cozmio to build Cozmio, because coding has complete local context: files, git, tests, logs, and executors. If that loop works, it can expand into a general agent workstation and eventually a controlled "cyber boss."

### Five Key Points

1. Popups are not the product. They are only one notification surface.
2. The product is a visible workstation for real agent work.
3. Long-term memory is valuable only when natural-language, provenance-backed, and auditable.
4. Agent improvement requires eval harnesses, not just prompt edits.
5. Cyber boss is a later stage; the first proof is Cozmio helping build Cozmio.

## External Practice Signals

Observed practice directions from current agent infrastructure:

- OpenAI Agents SDK emphasizes tracing, guardrails, handoffs, and evals as first-class production concerns.
- Claude Code exposes hooks around tool use and session behavior, showing that agent systems need lifecycle events and control points.
- Anthropic engineering writing on agent evals emphasizes evaluating process and tool behavior, not only final answers.
- Research around harness/scaffold/externalization argues that durable agent capability comes from memory, tools, protocols, and execution environments around the model.

Implication for Cozmio:

- Do not build only a smarter prompt.
- Build the work system around the model.

## Non-Goals

- Do not make Cozmio a general autonomous boss before it has trace, sessions, evals, and provenance.
- Do not let code decide semantic labels such as "stuck", "wrong direction", or "high value".
- Do not make JSON fields the meaning layer of memory.
- Do not expose raw logs or parser output as the main product surface.
- Do not optimize for demo behavior by hardcoding prompt behavior.

## North Star

Cozmio's moat is not the model.

Cozmio's moat is the accumulated local loop of:

real task -> trace -> execution -> verification -> memory -> eval -> better next task.

That is the path from workstation to cyber boss.
