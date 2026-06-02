# Stage 1 Plan 02：Context Spine 上下文脊柱与低成本压缩总线

日期：2026-05-31

输入 spec：
- `docs/superpowers/specs/2026-05-31-stage1-context-compression-and-world-agent-design.md`
- `docs/superpowers/specs/2026-05-31-legacy-module-activation-design.md`
- `cozmio_stage1_targets.md`

Tier：2

## Current Truth

- 运行时数据根目录是 `%LOCALAPPDATA%\cozmio`。
- 当前机器已有 `C:\Users\29913\AppData\Local\cozmio\world\current.md`。
- 当前机器已有 `C:\Users\29913\AppData\Local\cozmio\world\days\2026-05-28.md`，大小约 3.0 MB。
- 当前机器已有 `C:\Users\29913\AppData\Local\cozmio\world\days\2026-05-29.md`，大小约 2.8 MB。
- 当前机器已有旧 `memory_compaction/latest_packet.json` 和 `latest_run_guide_prompt.md`，但它们在 `<data_dir>/memory_compaction/`，不在现有 `read/grep/glob` allowlist 的 `<data_dir>/memory/` 下。
- 当前代码已有 `cozmio/src-tauri/src/context_budget.rs`，默认预算是 chat 32k chars、tool 16k chars、world 8k chars、compact 4k chars、total 64k chars。
- 当前代码已有 `cozmio/src-tauri/src/context_compactor/`，能写 `memory/compact/<session-id>/<compact-id>.packet.json`、`.prompt.md`、`.summary.md`。
- 当前代码已有 `cozmio/src-tauri/src/daily_context_summary/`，能写 `memory/daily/YYYY-MM-DD.packet.json`、`.prompt.md`、`.summary.md`。
- 当前代码已有 `cozmio/src-tauri/src/recall_agent/context_bundle.rs`，但它只读取 `world/current.md` 和最近 3 个 `world/sessions/*.md` 的短截断，不消费 `memory/compact`、`memory/daily`、`memory/profile.md`、`memory/skills`。
- 当前 `read/grep/glob` 工具 allowlist 只包含 `<data_dir>/world` 和 `<data_dir>/memory`。

## 一句话落地目标

```text
每一轮 agent 调用都先加载一个小而稳定的 context spine；
world 原始文件和各种 summary 只通过 spine 回到模型视野；
压缩产物默认是审计材料，只有被 spine 引用才算进入上下文；
模型先读 spine，再按 spine 的路径用 read/grep/glob 回查原始 world。
```

## Claude Code 借鉴点

Claude Code 的记忆不是“到处有文件，所以模型自己找”。它有稳定加载入口：
- `CLAUDE.md` / `~/.claude/CLAUDE.md` 会在启动时进入上下文。
- `CLAUDE.md` 可以用 `@path/to/import` 引入额外文件。
- `/memory` 让用户查看和编辑实际加载的记忆。
- `/compact` 不是把摘要扔到角落，而是让会话继续时拿到压缩后的上下文。

Cozmio 对应：
- `memory/context_spine.md` 是每轮 Recall 默认注入的上下文入口。
- `memory/compact/**.summary.md`、`memory/daily/*.summary.md`、`memory/profile.md`、`memory/skills/*.md` 只有被 spine 引用或被工具读取时才影响 agent。
- `context_bundle.rs` 的第一职责是加载 spine，不是扫描全世界。
- 压缩流程的第一验收不是“写了 summary 文件”，而是“spine 更新后下一轮 agent 真的看见并使用它”。

## Context Spine

唯一稳定入口：

```text
%LOCALAPPDATA%\cozmio\memory\context_spine.md
```

这个文件是 Cozmio 的“第一秒在场”载体。它必须小、可读、可查证、每轮默认进入 Recall 上下文。

目标大小：
- 正常：4 KB 以下。
- 上限：8 KB。
- 超过 8 KB 时先压缩 spine 自身，保留路径索引和最近事实，不追加新段落。

文件形态是普通 Markdown：

```markdown
# Cozmio Context Spine

generated_at: 2026-05-31T...
data_dir: C:\Users\29913\AppData\Local\cozmio

## Now

- 当前世界入口：~/.cozmio/world/current.md
- 最近会话入口：~/.cozmio/world/sessions/<session-id>.md
- 最近压缩摘要：~/.cozmio/memory/compact/<session-id>/<compact-id>.summary.md

## Recent Continuity

<最多 5 条模型生成的上下文摘要句，每条带 source path 或 source_ref>

## Useful Memory Paths

- Profile: ~/.cozmio/memory/profile.md
- Skills: ~/.cozmio/memory/skills/
- Daily summaries: ~/.cozmio/memory/daily/

## How To Ground Answers

- 最近问题先读 world/current.md 和最近 session。
- 旧问题先 grep world/days 或 memory/daily。
- 不确定时说明没有足够可用记忆。
```

规则：
- `context_spine.md` 可以包含模型生成摘要，但每条摘要必须带来源路径或 source_ref。
- 代码不解析 `Recent Continuity` 的语义。
- 代码只按文件大小、mtime、路径、source_ref 检查它。
- 没有进入 `context_spine.md` 或当前 context bundle 的文件，不算被 agent 消费。

## Consumption Ladder

执行者按这条顺序接线，不增加新业务工具：

```text
L-1 context spine
  memory/context_spine.md

L0 hot context
  world/current.md excerpt
  current RecallSession short history

L1 session facts
  world/sessions/<session-id>.md excerpt
  agents/main/<session-id>.jsonl path

L2 compact summaries
  memory/compact/<session-id>/<compact-id>.summary.md
  memory/session/<session-id>.md

L3 daily summaries
  memory/daily/YYYY-MM-DD.summary.md

L4 durable Markdown
  memory/profile.md
  memory/skills/*.md
```

规则：
- L-1 每轮默认进入 context bundle，优先级最高。
- L0/L1 是最近材料，允许短截断直接进入 context bundle。
- L2/L3 默认不直接全量进入 context bundle；只有最新一份或 spine 指向的一份允许短截断进入。
- L4 只列路径和简短文件名，模型需要时用 `read/grep/glob` 读取。
- 大于 64 KB 的 `world/days/*.md` 不直接进入 context bundle；只作为 `grep/read` 查证对象。
- 任何层都不写业务语义字段。

## 压缩触发点

压缩只由机械事实触发：

| 触发点 | 条件 | 动作 |
|---|---|---|
| Chat turn before model call | `ContextBudget.evaluate_budget` 中任一 category exceeded | compact oldest cold sources, then rebuild bundle |
| Tool result append | single tool result body > 16k chars or accumulated tool result body > 16k chars | compact tool result body into current session compact |
| Session history append | chat history chars > 32k chars | compact oldest message span, keep latest 8 turns raw |
| World excerpt build | selected world excerpts > 8k chars | do not include full world excerpt; include path plus grep/read instruction |
| Total bundle build | total context chars > 64k chars | compact coldest source group until total <= 64k chars |
| Session end | session has raw transcript and no `memory/session/<session-id>.md` | build session summary |
| Daily run | manual command or first idle tick after local date changes | build `memory/daily/YYYY-MM-DD.summary.md` from day/session/compact files |
| Spine refresh | current spine missing, >8k chars, stale mtime, or new compact summary exists | rewrite `memory/context_spine.md` from current/session/latest summaries |

冷源顺序是机械时间顺序：

```text
old tool results
-> old chat messages
-> old world/session excerpts
-> previous compact summaries when compact summary budget exceeds 4k
```

禁止：
- 不按“重复、重要、卡住、阶段、意图”触发。
- 不用代码决定什么内容有价值。
- 不把模型摘要自动写入 profile 或 skill。

## 压缩产物位置

所有新压缩产物必须落在现有工具可读根目录：

```text
%LOCALAPPDATA%\cozmio\memory\compact\<session-id>\<compact-id>.packet.json
%LOCALAPPDATA%\cozmio\memory\compact\<session-id>\<compact-id>.prompt.md
%LOCALAPPDATA%\cozmio\memory\compact\<session-id>\<compact-id>.summary.md

%LOCALAPPDATA%\cozmio\memory\context_spine.md

%LOCALAPPDATA%\cozmio\memory\session\<session-id>.summary.md

%LOCALAPPDATA%\cozmio\memory\daily\YYYY-MM-DD.packet.json
%LOCALAPPDATA%\cozmio\memory\daily\YYYY-MM-DD.prompt.md
%LOCALAPPDATA%\cozmio\memory\daily\YYYY-MM-DD.summary.md
```

旧目录 `<data_dir>/memory_compaction/` 只读迁移，不作为 Stage 1 新写入位置。

## Context Bundle 目标形态

`recall_agent/context_bundle.rs` 输出一个 Markdown 字符串。执行者按下列内容和顺序生成：

```markdown
## Cozmio Context Spine

来源：~/.cozmio/memory/context_spine.md
<全文，最大 8 KB>

## 当前世界

来源：~/.cozmio/world/current.md
<最多 2000 chars>

## 本会话最近内容

来源：
- ~/.cozmio/world/sessions/<session-id>.md
- ~/.cozmio/agents/main/<session-id>.jsonl

<最近 8 turns 或最近 session md 最多 3000 chars>

## 已压缩上下文

来源：
- ~/.cozmio/memory/compact/<session-id>/<compact-id>.summary.md
- ~/.cozmio/memory/session/<session-id>.summary.md

<只包含 spine 指向的最新 compact/session summary，最多 4000 chars>

## 可查长期文件

- ~/.cozmio/memory/daily/YYYY-MM-DD.summary.md
- ~/.cozmio/memory/profile.md
- ~/.cozmio/memory/skills/

需要更多证据时，用 read/grep/glob 查这些路径。

## 查证顺序

1. 先读当前 world/current.md。
2. 再读最近 session md。
3. 再读 compact/session summary。
4. 需要原始证据时 grep world/days 或 world/sessions。
```

这不是字段协议；这是给模型阅读的 Markdown。

## Acceptance Evidence

主路径：
- 用户使用 20 分钟后问“我刚才在做什么，接下来怎么推进”。
- Agent 不直接读取 3 MB day file 全文。
- Agent 先看到 context bundle 中的 `memory/context_spine.md` 全文。
- Agent 从 spine 看到 current/session/summary 路径。
- Agent 通过 `grep/read/glob` 查原始 world 或 memory summary。
- Agent 给最终中文自然语言回答。

证据：
- `powershell -NoProfile -ExecutionPolicy Bypass -File verification/scan_stage1_no_field_protocols.ps1` exit 0。
- `cargo check -p cozmio --lib` exit 0。
- `cargo check -p cozmio --bin cozmio` exit 0。
- Unit test: context bundle includes latest compact summary path/content when summary exists。
- Unit test: context bundle always includes `memory/context_spine.md` content when present。
- Unit test: context bundle excludes full `world/days/*.md` body when file > 64 KB。
- Unit test: budget overflow produces compaction request with mechanical reason only。
- Runtime: fresh `memory/compact/<session-id>/*.summary.md` after budget overflow fixture。
- Runtime: fresh `memory/context_spine.md` after compact summary creation。
- Runtime: next chat trace includes `memory/compact` path before final answer。
- Bench case `stage1_compact_recall` PASS。
- Bench case `stage1_raw_world_backcheck` PASS。

## RP-0：Context Spine Writer

**Current Truth**
- 当前没有 `memory/context_spine.md` 这个稳定上下文入口。
- 现有文件散在 `world/`、`memory/`、`memory_curator/`、旧 `memory_compaction/`。

**Implementation Shape**
- 新建 `recall_agent/context_spine.rs` 或 `runtime/context_spine.rs`。
- 输入：
  - `data_dir`
  - current session id
  - latest `world/current.md` path
  - latest `world/sessions/<session-id>.md` path
  - latest `memory/compact/<session-id>/*.summary.md` path
  - latest `memory/session/<session-id>.summary.md` path
  - latest 3 `memory/daily/*.summary.md` paths
  - `memory/profile.md` path if exists
  - `memory/skills/` path if exists
- 输出：
  - `memory/context_spine.md`
- 写入策略：
  - atomic tmp + rename。
  - file size target <= 8 KB。
  - content is Markdown。
  - source paths always included。
  - no model call required for first version。
- 第一版 spine 可以完全机械生成：
  - paths。
  - mtime。
  - one-line excerpts from latest summary files。
  - no semantic labels。

**Key Path Tracing**

```text
runtime files
  -> context_spine::build
  -> memory/context_spine.md
  -> context_bundle includes spine
  -> model sees stable world entry
  -> model reads raw files when needed
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| spine 变成另一个大文件 | unit test fails when size > 8 KB |
| spine 不含 source paths | snapshot test |
| spine 里写业务语义字段 | Gate-0 + forbidden scan |
| spine 生成但 context_bundle 不加载 | integration test |

**Acceptance Evidence**
- `memory/context_spine.md` fresh。
- Context bundle snapshot includes full spine content。

## RP-1：Context Bundle Consumption Ladder

**Current Truth**
- `context_bundle.rs` currently reads `world/current.md` and up to 3 recent `world/sessions/*.md` files.
- It does not read `memory/context_spine.md`, `memory/compact`, `memory/session`, `memory/daily`, `memory/profile.md`, or `memory/skills`.

**Implementation Shape**
- Extend `context_bundle.rs` with explicit sections from the Consumption Ladder.
- Add helpers:
  - `read_context_spine(data_dir) -> Option<String>`
  - `latest_compact_summary(data_dir, session_id) -> Option<PathBuf>`
  - `latest_session_summary(data_dir, session_id) -> Option<PathBuf>`
  - `latest_daily_summaries(data_dir, count) -> Vec<PathBuf>`
  - `list_durable_markdown_paths(data_dir) -> Vec<PathBuf>`
- Include content:
  - `memory/context_spine.md`: full content, max 8 KB.
  - `world/current.md`: max 2000 chars.
  - current session md: max 3000 chars.
  - latest compact summary: max 6000 chars.
  - latest session summary: max 4000 chars.
  - daily summaries: paths only, unless user asks date-specific question.
  - profile/skills: paths only.
- Existing `read_truncated` must become char-safe by collecting `.chars().take(max_chars)` instead of byte slicing.

**Key Path Tracing**

```text
recall_send_message
  -> context_bundle::build(data_dir, session_id)
  -> include context_spine first
  -> include hot world excerpt
  -> include latest compact/session summary
  -> list daily/profile/skill paths
  -> model sees paths
  -> model uses read/grep/glob
  -> final answer
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| context bundle still ignores compact summaries | snapshot test with fixture summary fails |
| context bundle ignores spine | snapshot test with fixture spine fails |
| context bundle reads huge day file | fixture >64 KB day file test fails |
| byte slicing panics on UTF-8 | Unicode truncation test |
| profile/skills content bloats prompt | snapshot asserts paths only |

**Acceptance Evidence**
- Snapshot includes `~/.cozmio/memory/context_spine.md` content first。
- Snapshot includes `~/.cozmio/memory/compact/` when compact summary exists。
- Snapshot lists `~/.cozmio/memory/profile.md` and `~/.cozmio/memory/skills/` as paths only。

## RP-2：Budget Gate Before Model Call

**Current Truth**
- `context_budget.rs` can measure and evaluate budgets.
- The default chat path must call it before provider request.

**Implementation Shape**
- Wire `context_budget::measure_context` into Recall before provider call.
- Inputs:
  - rendered chat history string
  - accumulated tool result string for this turn
  - rendered world excerpt string
  - rendered compact summary string
- If `evaluate_budget.within_budget == false`, emit a compact boundary event in transcript and call RP-3 compaction request builder.
- Rebuild context bundle after compaction completes.
- If compaction model is unavailable, use deterministic fallback:
  - do not delete raw source files.
  - include latest compact summary if present.
  - include newest raw material within per-section caps.
  - append mechanical warning event to transcript.

**Key Path Tracing**

```text
user message
  -> build raw bundle pieces
  -> measure_context
  -> if within budget: provider call
  -> if overflow: compact cold sources
  -> rebuild bundle
  -> provider call
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| overflow silently drops old context | transcript compact boundary test |
| compactor unavailable blocks chat | fallback test |
| budget reasons become semantic labels | scan for forbidden semantic words in trigger types |

**Acceptance Evidence**
- Unit test over 64k total creates compaction request before model call。
- Unit test model unavailable still returns a provider request with capped context。

## RP-3：Compaction Source Selection

**Current Truth**
- `context_compactor` builds packets from entries, but source selection is not defined in plan-level detail.

**Implementation Shape**
- Source selection is mechanical and oldest-first.
- Build entries in this order:
  1. tool results older than latest tool result.
  2. chat messages older than latest 8 turns.
  3. world/session excerpts older than current 30-minute window.
  4. previous compact summaries when compact summary section exceeds 4k chars.
- Each `CompactionSourceRef` must include:
  - `ref_id`
  - `source_kind`
  - `created_at`
  - `path`
  - `session_id`
  - `line_count`
  - `char_count`
- Packet body may contain plain text source material.
- Packet JSON is mechanical metadata plus body snapshot; it is not a product schema.

**Key Path Tracing**

```text
budget overflow
  -> collect cold sources by timestamp
  -> ContextCompactionPacketEntry[]
  -> build_compaction_packet
  -> write packet/prompt
  -> model returns markdown summary
  -> write summary
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| source selection filters by semantics | code scan rejects semantic predicate names |
| latest user turn gets compacted away | unit test keeps latest 8 turns raw |
| source refs missing | packet test checks every entry has source_ref |

**Acceptance Evidence**
- Unit test keeps latest 8 turns raw and compacts older turns。
- Unit test compact packet includes path/session_id/char_count for every source。

## RP-4：Compaction Prompt And Summary Contract

**Current Truth**
- `build_compaction_prompt` asks for Markdown and source refs.
- `run_compaction` writes summary with a small header plus model output.

**Implementation Shape**
- Keep prompt as natural-language Markdown instruction.
- Summary file starts with mechanical provenance block:

```markdown
# Context Compact Summary

source_refs: [...]
session_id: <session-id>
compact_id: <compact-id>
created_at: <unix-ts>

<model markdown summary>
```

- The model output must remain Markdown text.
- Do not parse model headings.
- Do not require model to fill sections.
- Do not route behavior from summary contents.

**Key Path Tracing**

```text
packet -> prompt.md -> model markdown -> summary.md -> next context bundle
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| summary becomes JSON schema | file content test |
| summary loses provenance | source_refs test |
| code parses summary headings | scan for heading parser in context bundle path |

**Acceptance Evidence**
- Summary content test contains source_refs/session_id/compact_id and arbitrary Markdown body。

## RP-5：Daily Summary As Low-Cost Background Compression

**Current Truth**
- `daily_context_summary` can build packet/prompt/summary.
- Daily summary is not connected as a context source.

**Implementation Shape**
- Daily summary is low frequency:
  - manual command.
  - first idle tick after date changes.
  - bench fixture command.
- Inputs:
  - `world/days/YYYY-MM-DD.md` path and capped excerpts.
  - `world/sessions/*.md` for that date.
  - `memory/compact/*/*.summary.md` for that date.
- Output:
  - `memory/daily/YYYY-MM-DD.packet.json`
  - `memory/daily/YYYY-MM-DD.prompt.md`
  - `memory/daily/YYYY-MM-DD.summary.md`
- Daily summary is pending-review Markdown.
- It does not update `memory/profile.md`.
- It does not create `memory/skills/*.md`.

**Key Path Tracing**

```text
date boundary or manual command
  -> collect day/session/compact files
  -> build daily packet
  -> model writes daily markdown
  -> context bundle lists latest daily summaries
  -> model may read daily summary later
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| daily summary auto-mutates profile/skill | write path scan |
| daily summary reads huge day file into prompt | source cap test |
| daily task runs every chat turn | log count test |

**Acceptance Evidence**
- Manual fixture creates daily packet/prompt/summary。
- Context bundle lists latest daily summary path。

## RP-6：Raw World Backcheck Protocol

**Current Truth**
- Day files are large and cannot be injected wholesale.
- Agent still needs to ground answers in raw world when necessary.

**Implementation Shape**
- Context bundle includes this instruction in natural language:

```text
如果摘要不足以回答，请用 grep 在 ~/.cozmio/world/days、~/.cozmio/world/sessions 或 ~/.cozmio/memory 中查关键词；再用 read 读取命中的文件片段。
```

- Bench requires:
  - for “刚才/最近” questions, agent reads current/session before final answer.
  - for older-date questions, agent greps `world/days` or reads `memory/daily`.
  - for skill/profile questions, agent reads `memory/profile.md` or `memory/skills`.

**Key Path Tracing**

```text
question
  -> context bundle has summary + raw paths
  -> model chooses grep/read
  -> tool result returns raw lines
  -> final answer cites source path or source ref
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| agent answers from stale summary only | bench requires raw backcheck for selected cases |
| agent reads entire day file | tool call arg test rejects read full day without offset/limit |
| context bundle forces a fixed output | prompt scan |

**Acceptance Evidence**
- Bench case `stage1_raw_world_backcheck` includes a grep/read call before final answer。

## RP-7：Runtime Report And M3 Evidence

**Current Truth**
- Stage 1 needs proof from runtime files, not only unit tests.

**Implementation Shape**
- Add `verification/stage1/report.json` generation to bench or eval command.
- Report fields are mechanical:
  - `data_dir`
  - `world_current_mtime`
  - `world_session_files`
  - `context_spine_path`
  - `context_spine_mtime`
  - `compact_summary_files`
  - `daily_summary_files`
  - `profile_exists`
  - `skill_files`
  - `tool_calls`
  - `final_answer_present`
- Report must not include semantic labels.

**Key Path Tracing**

```text
stage1 bench
  -> run chat cases
  -> inspect runtime files
  -> inspect traces
  -> write verification/stage1/report.json
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| code says feature works without runtime file | report missing file fails |
| final answer absent | report final_answer_present false |
| tool calls absent | report tool_calls empty |

**Acceptance Evidence**
- `verification/stage1/report.json` exists and has context spine + compact summary evidence after overflow case。

## M1/M2/M3

- M1：master commit includes context spine writer, context bundle consumption ladder, budget gate, compaction source selector, daily summary source integration, stage1 report.
- M2：default Recall chat path refreshes/loads `memory/context_spine.md`, calls context bundle builder, then budget gate before provider request.
- M3：runtime creates fresh `memory/context_spine.md` and `memory/compact/<session-id>/*.summary.md`; next chat trace includes spine and reads or lists compact summary path; `verification/stage1/report.json` records both facts.

## A-F 自审

- A. 输入完整：已读 Stage 1 corrected spec、legacy activation spec、targets doc。
- B. Current Truth 真实：已检查 runtime world/day file sizes、existing memory dirs、current context_budget/context_compactor/context_bundle code。
- C. 数据流闭环：world raw -> context spine -> bundle paths/excerpts -> budget -> compact summary -> spine refresh -> next bundle -> model tool backcheck -> final answer。
- D. 风险映射完整：覆盖 silent drop、huge day injection、semantic trigger、summary not consumed、runtime no evidence。
- E. 口子词清零。
- F. 验证可机械执行：unit、bench、runtime file mtime、trace、report 全部指定。
