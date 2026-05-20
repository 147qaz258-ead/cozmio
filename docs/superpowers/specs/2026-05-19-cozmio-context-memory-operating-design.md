# Cozmio Context Memory Operating Design

Date: 2026-05-19
Status: Draft design anchor
Scope: Memory, recall, context assembly, task-change proposal, and user-visible product direction.

## 1. Why This Document Exists

Cozmio has been drifting between implementation patches: recall, embeddings, prompt context, UI diagnostics, self-iteration, desktop observation, and hardware. The core missing anchor is:

> What should memory become so it can serve the product, instead of becoming a standalone technical toy?

This document fixes the product and architecture center:

> Cozmio is not trying to let code decide what the user means. Cozmio records and organizes facts from the user's work environment, then helps an agent turn those facts into a proposed next step that the user can confirm, edit, or reject.

In plain language:

> Cozmio helps AI stop starting from zero. It gathers what happened across your screen, files, links, logs, tools, and feedback, then prepares the right working context when you ask an agent to continue.

The product direction is not "long-term memory" as a slogan. The product direction is:

> A local context layer that turns real work traces into usable task memory.

## 2. External References Worth Copying

### 2.1 MIRIX: typed multimodal memory, not one bucket

MIRIX is the closest external reference to Cozmio's direction. Its paper describes a modular multi-agent memory system with six memory types: Core, Episodic, Semantic, Procedural, Resource Memory, and Knowledge Vault. It explicitly targets visual and multimodal experience, reports ScreenshotVQA evaluation, and provides a packaged app that monitors the screen in real time while storing long-term data locally.

Cozmio should copy the structural idea, not the exact implementation:

- split memory by job, not by database table accident
- allow screen/log/file/link/input sources
- treat screenshot/window events as raw experience, not stable memory
- use specialist memory agents for consolidation and retrieval
- keep local storage and provenance visible

Sources:
- MIRIX paper: https://arxiv.org/abs/2507.07957
- MIRIX repo: https://github.com/Mirix-AI/MIRIX

### 2.2 Graphiti / Zep: time matters

Graphiti's strongest idea is temporal context graphs: facts have validity windows, provenance, and can be superseded without deleting history. This maps directly to the user's concern that today's requirement may override last week's preference.

Cozmio should copy:

- every derived memory traces back to raw episodes
- current truth and past truth are different queries
- invalidated facts remain auditable
- retrieval combines semantic, keyword, and graph/time signals

Source: https://github.com/getzep/graphiti

### 2.3 Mem0: memory operation API and multi-signal retrieval

Mem0's useful lesson is engineering discipline: memory is an application layer with add/search APIs, hybrid retrieval, entity linking, temporal reasoning, and evaluation. It is not just "dump everything into a vector DB".

Cozmio should copy:

- explicit add/search/update/reject operations
- hybrid retrieval: semantic + BM25 + entity/source/time signals
- memory quality evaluation before making benchmark claims
- user/session/agent levels

Source: https://github.com/mem0ai/mem0

### 2.4 Swarm / AutoGen: conversation and handoff over complex code graphs

OpenAI Swarm is now replaced by the OpenAI Agents SDK for production, but its educational design is still useful: lightweight agents and handoffs, with messages and context variables passed forward. AutoGen also emphasizes layered agent orchestration and event-driven message passing.

Cozmio should copy:

- do not encode semantic workflow stages into code graphs
- pass natural language context and factual evidence to agents
- treat handoff as "here is the conversation and evidence", not "here is a hard-coded task enum"
- keep execution tools separate from memory/context tools

Sources:
- Swarm: https://github.com/openai/swarm
- AutoGen: https://github.com/microsoft/autogen

### 2.5 MemPalace: local verbatim storage is valuable, but benchmark claims need caution

MemPalace's reliable idea is local-first verbatim storage plus structured filing and temporal graph support. Its public benchmark claims are disputed across materials, so Cozmio should not copy the marketing. The design lesson is still valuable:

- do not throw away raw source too early
- keep original text/screens/logs as source of truth
- use directories/rooms/projects to narrow recall scope
- indexing should happen in the background, not block the hot path

Source: https://mempalaceofficial.com/

### 2.6 iFlow MemFly status

The exact "iFlow MemFly workflow memory center" described in the user's note was not found in reliable first-party sources during this pass. Search results show a MemFly paper about on-the-fly memory optimization, but not the workflow product described. Therefore it should not be treated as a factual external anchor until a repo, paper, or docs page is provided.

## 3. Product Object: Task Context, Not Memory

The primary product object should be:

> Task Context

Not "memory", not "agent", not "popup".

A Task Context is the current working package for a real user goal. It contains:

- current brief: what the user is trying to do now
- latest amendments: what the user changed mid-task
- materials: links, notes, files, screenshots, logs, documents
- decisions: user-confirmed choices
- open questions: missing information the agent must ask about
- proposed next steps: suggestions waiting for user confirmation
- outcome history: what was tried, what worked, what failed

Memory exists to serve this object.

## 4. Memory Jobs

Cozmio should split memory by job:

| Layer | Human analogy | Job | Hot path? | Stable? |
|---|---|---|---|---|
| Raw Evidence | senses | store screen/window/log/link/file/tool facts | no | no |
| Episode | episodic memory | narrate what happened in time order | sometimes | no |
| Working Brief | working memory | current task goal and constraints | yes | temporary |
| Amendment | attention update | newest user correction or new material | yes | temporary but highest priority |
| Semantic Memory | knowledge | stable user/project facts | sometimes | yes |
| Procedural Memory | habit/skill | reusable ways of doing tasks | sometimes | yes |
| Resource Memory | external references | links, files, docs, assets | sometimes | source stable |
| Proposal | prefrontal candidate | possible next action waiting for user | UI hot path | no until accepted |
| Reflection | learning | lesson from feedback/failure/success | recall path | candidate before promotion |

This is the concrete answer to "记忆打成什么样才能服务好功能":

> Memory must be typed by how it is used in the task loop, not by where it came from.

## 5. Non-Negotiable Semantic Boundary

Code must not produce user/task semantics.

Code may store:

- timestamp
- source id
- source type
- raw text
- window title
- process name
- file path
- URL
- screenshot path
- command output
- model raw output
- user feedback action
- execution status
- retrieval score
- route name
- provider availability

Code must not store or pass as fact:

- user intent
- task stage
- stuck / not stuck
- important / not important
- relevance as final truth
- current goal inferred from screen
- "should notify" as semantic conclusion

Allowed alternative:

> Code may create candidates with mechanical provenance. The agent may write a natural-language interpretation that explicitly says it is a proposal. The user decides whether it becomes task state.

## 6. Ingestion Design

Current information sources are too narrow. Cozmio should ingest more sources, but each source must remain factual.

### 6.1 Source Types

| Source | Example | Storage target | Notes |
|---|---|---|---|
| Screen/window | title, process, screenshot ref | raw evidence | no semantic label |
| App logs | Ollama error, build output | raw evidence / episode | keep stderr/stdout raw |
| Agent transcript | Claude Code/Codex session text | episode / procedure candidate | only after session boundary |
| User chat | user correction, requirement | amendment / decision candidate | latest has priority |
| Links | article URL, page title, extracted text | resource memory | provenance required |
| Files | markdown, docs, code refs | resource memory | file hash/version |
| Commands | test result, build result | execution outcome | factual only |
| Feedback | useful/useless/edit/reject | reflection candidate | strongest learning signal |

### 6.2 Ingestion Contract

Every ingested item must have:

- `id`
- `captured_at`
- `source_type`
- `source_ref`
- `raw_excerpt`
- `storage_path`
- `content_hash`
- `provenance`

Optional mechanical metadata:

- `window_title`
- `process_name`
- `file_path`
- `url`
- `command`
- `exit_code`
- `provider`
- `trace_id`

No semantic fields at ingestion.

## 7. Recall Design

Recall should not ask "which memory is semantically true?" in code.

Recall should ask:

> Which evidence packets are mechanically plausible candidates for this model call, and why were they admitted?

### 7.1 Candidate Generation

Candidates can come from all factual sources:

- current task brief
- latest amendments
- recent raw evidence
- episode summaries
- semantic stable memory
- procedures
- resources
- execution outcomes
- feedback/reflections

### 7.2 Candidate Scoring

Scoring is mechanical, not semantic:

| Signal | Meaning |
|---|---|
| recency | how recent is it |
| source match | same file/process/window/project/task |
| lexical match | BM25 / keyword |
| vector match | embedding similarity |
| entity match | same URL/file/person/project name |
| feedback weight | user marked related/useful before |
| lifecycle weight | active vs rejected/expired/superseded |
| task priority | current brief/amendment outranks stable memory |

The score is an admission reason, not a truth claim.

### 7.3 Admission Output

The context compiler should output a readable evidence packet:

```text
Current task brief:
- ...

Latest user amendments:
- ...

Candidate evidence:
- [source: link, captured_at: ..., score: ...] raw excerpt...
- [source: log, captured_at: ..., score: ...] raw excerpt...

Rejected or skipped evidence:
- [source: memory, reason: superseded]
- [source: route, reason: provider_unavailable]
```

The model decides whether these materials matter.

### 7.4 98 Percent Target

Do not claim "98% recall usefulness" from route health or a few examples.

The minimum evaluation gate is:

- at least 50 labeled runtime cases
- each case has a query/task, admitted candidates, expected useful refs, forbidden refs
- all active source routes must be free of provider/database errors
- precision target: at least 98% of admitted items are judged useful or harmless by labels
- recall target: at least 90% of required refs are present in the candidate set
- abstention target: irrelevant cases should admit little or no evidence

Until then, the honest status is:

> recall route observable, not quality-proven.

## 8. Task Loop Design

Cozmio's loop should be:

```mermaid
flowchart TD
  A["Raw work signals"] --> B["Evidence store"]
  B --> C["Episode builder"]
  C --> D["Context compiler"]
  D --> E["Agent interpretation"]
  E --> F["Task proposal"]
  F --> G{"User decision"}
  G -->|accept/edit| H["Task brief / decision update"]
  G -->|reject| I["Feedback / negative example"]
  H --> J["Optional executor / external agent"]
  J --> K["Execution outcome"]
  K --> C
  I --> C
```

This means:

- system observes
- memory organizes
- agent proposes
- user confirms
- executor acts only after permission
- result returns as evidence

## 9. User-Visible Feature Direction

### 9.1 First visible surface: Task Context Card

The user should see a card like:

```text
检测到新的任务材料

来源:
- Chrome: article A
- Get笔记: note B
- terminal: model_call error C

我可以帮你整理成一个当前任务:
"调研别人怎么做 AI 记忆，并更新 Cozmio 记忆设计文档"

缺少确认:
- 这次是写路演材料，还是改代码设计?
- 是否需要直接生成实现计划?

操作:
[加入当前任务] [编辑后加入] [忽略] [保存为材料]
```

Important: the card is a proposal, not a decision.

### 9.2 Current task brief editor

The user must be able to edit:

- goal
- output type
- latest amendments
- source materials
- "do not do" constraints

This solves the user's real concern:

> AI cannot know what is in my head unless I can quickly add or correct the task brief.

### 9.3 Recall debugger

The memory panel should answer:

- vector provider is compiled?
- vector provider is available?
- how many memories are embedded?
- which sources were searched?
- which candidates were admitted?
- why were candidates skipped?
- which trace proves this?

It must not answer:

- "this is definitely relevant"
- "the user is stuck"
- "the user wants X"

## 10. Implementation Direction

### Phase A: Design lock and docs

Deliverables:

- this design document
- implementation plan
- source matrix
- recall eval target definition

### Phase B: Evidence source expansion

Deliverables:

- factual source registry
- ingestion schema
- source adapters for logs, files, links, transcripts
- no semantic labels

### Phase C: Context compiler v1

Deliverables:

- current brief highest priority
- latest amendment overrides stable memory
- multi-source candidates
- readable evidence packet with provenance
- skipped/rejected evidence section

### Phase D: Task proposal queue

Deliverables:

- proposal artifact
- accept/edit/reject/defer UI
- accepted proposal updates task brief
- rejected proposal creates feedback example

### Phase E: Memory lifecycle

Deliverables:

- Draft
- Active
- Superseded
- Rejected
- Expired
- Archived

Only Active enters normal recall. Superseded/Rejected/Expired can appear in debugger/eval but not hot prompt unless specifically requested.

### Phase F: Evaluation

Deliverables:

- 50+ labeled runtime cases
- precision/recall/abstention metrics
- regression cases for "latest amendment overrides old preference"
- no 98% claim before this passes

## 11. Design Decisions

### D1. Do not use code fields to restrict semantic recall

Rejected:

```text
only recall agent_memories
only recall feedback
only recall task-stage-specific records
```

Accepted:

```text
recall candidates can come from any factual source, but all admitted candidates must include source, time, route, score, and provenance.
```

### D2. Do not feed all raw data into every prompt

Rejected:

```text
take all computer changes and send them to the model
```

Accepted:

```text
store broad raw evidence; compile a bounded, provenance-rich packet for each model call.
```

Reason: human brain analogy supports broad sensing, but attention is selective. The equivalent in Cozmio is context compilation, not prompt flooding.

### D3. Vector search is useful, but not sovereign

Rejected:

```text
embedding similarity decides usefulness
```

Accepted:

```text
embedding is one mechanical route among BM25, source/time/entity/lifecycle/feedback signals.
```

### D4. Current task beats stable memory

Accepted priority:

```text
latest user amendment > current task brief > explicit decision > procedure > project stable memory > user stable memory > historical episode
```

This is the answer to "AI不能总拿上一次我的想法做这一次".

## 12. Success Criteria

The design is working when:

- user can see what information sources Cozmio has
- user can correct current task direction quickly
- recall trace shows where candidates came from
- code no longer decides user intent/task stage/stuck state
- new user amendments override old memory
- proposals do not mutate task state before confirmation
- 50+ labeled eval cases can measure recall usefulness
- user experience changes from "它老乱弹" to "它把材料接住了，我可以决定要不要继续"

## 13. Out of Scope For This Design

- fully autonomous execution without confirmation
- cloud sync
- enterprise admin policy
- hardware industrial design
- claiming benchmark superiority
- replacing Claude Code / Codex / OpenClaw execution ability

## 14. The Short Product Sentence

> Cozmio 是一个本地上下文层：它把你电脑里的屏幕、链接、文件、日志、Agent 结果和反馈整理成可审计的任务记忆，再把正确上下文交给 AI，让下一步先变成可确认的提案，而不是让系统擅自替你决定。

