# Stage 1 Plan 06: Recall Main Loop Anchor And Project Memory

日期：2026-06-01

输入 spec：
- `docs/superpowers/specs/2026-05-31-stage1-context-compression-and-world-agent-design.md`
- `docs/superpowers/plans/2026-05-31-stage1-02-biological-memory-compression-plan.md`
- `docs/superpowers/plans/2026-05-31-stage1-04-markdown-skill-and-profile-plan.md`

Tier：2

## Current Truth

Claude Code 源码事实：
- `D:\C_Projects\Agent\claude-code\src\utils\claudemd.ts` 明确加载顺序：Managed memory、User memory、Project memory、Local memory。
- `claudemd.ts` 的 Project memory 包含 `CLAUDE.md`、`.claude/CLAUDE.md`、`.claude/rules/*.md`。
- `claudemd.ts` 支持 `@path` include，递归上限是 `MAX_INCLUDE_DEPTH = 5`。
- `D:\C_Projects\Agent\claude-code\src\context.ts` 的 `getUserContext()` 会把 `getClaudeMds(...)` 结果放进 `claudeMd`，并和 `currentDate` 一起作为 user context。
- `D:\C_Projects\Agent\claude-code\src\commands\memory\memory.tsx` 的 `/memory` 是打开 memory 文件编辑器，不是让模型填结构字段。
- `D:\C_Projects\Agent\claude-code\src\commands\context\context.tsx` 展示 API view，用 `getMessagesAfterCompactBoundary()`、`microcompactMessages()` 后再分析上下文。
- `D:\C_Projects\Agent\claude-code\src\commands\compact\compact.ts` 的 `/compact` 在成功后清缓存、标记 post-compaction，并让后续 API call 使用压缩后的消息视图。

Cozmio 源码事实：
- `cozmio/src-tauri/src/recall_agent/session.rs` 的 `RecallSession::send()` 是聊天页主循环入口：build system prompt -> append history/user -> `run_react()` -> save history。
- `session.rs` 每轮调用 `build_system_prompt_for_send(data_dir)`，当前已经会注入 `INDEX.md` 和 `context_bundle`。
- `cozmio/src-tauri/src/recall_agent/context_bundle.rs` 当前只读取 `world/current.md` 和最多 3 个 `world/sessions/*.md`。
- 当前 `context_bundle.rs` 不读取 `memory/context_spine.md`、`memory/project.md`、`memory/profile.md`、`memory/skills`。
- `memory_curator/reactor.rs` 是另一个 ReAct loop，但 Stage 1 用户验证入口不是它。
- `memory_curator/trigger_monitor.rs` 是后台触发 loop。
- 旧 `main_loop.rs`、`shadow_mode.rs`、`decision_queue.rs` 属于决策触发层，不是 Stage 1 第一落点。

## Main Loop Anchor

Stage 1 只锚定一个用户可验证主循环：

```text
Chat panel
  -> recall_send_message
  -> RecallSession::send()
  -> build_system_prompt_for_send(data_dir)
  -> context_bundle::build(...)
  -> run_react(...)
  -> tool calls
  -> final assistant message
  -> session history
```

其他 loop 的定位：
- `memory_curator`：后台压缩和长期 Markdown 维护者，服务 Recall 主循环。
- `world_projector`：事实投影者，服务 Recall 主循环。
- `context_compactor` / `daily_context_summary`：低成本上下文生产者，服务 Recall 主循环。
- `subagent`：只在 Recall 主循环选择 `agent` 工具时被调用，不是默认第二主循环。
- 旧主动观察/决策模块：等 Recall 主循环证明能消费世界后再接。

验收口径：
- 没有进入 Recall 主循环 context view 的文件，不算 Stage 1 有效记忆。
- 没有被 Recall 主循环工具读取的文件，不算 Stage 1 有效记忆。
- 没有最终 assistant message 的 turn，不算闭环。

## Project Memory Design

Cozmio 对应 Claude Code Project memory，但落点在 runtime memory root：

```text
%LOCALAPPDATA%\cozmio\memory\project.md
```

语义：
- `memory/project.md` 是当前 Cozmio 项目的长期工作说明、开发原则、用户授权的项目级偏好。
- 它是普通 Markdown。
- 模型可以在最终回答中提出一段可保存的项目记忆文本。
- 写入必须由用户确认，或用户明确说“记住到项目记忆 / 更新项目记忆 / 删除项目记忆”。
- 代码只负责创建、打开、覆盖、删除、读取路径。
- 代码不解析项目记忆内容，不提取字段，不路由行为。

Context Spine 对它的引用：

```markdown
## Useful Memory Paths

- Project memory: ~/.cozmio/memory/project.md
- Profile: ~/.cozmio/memory/profile.md
- Skills: ~/.cozmio/memory/skills/
```

Context Bundle 对它的消费：
- 默认列路径。
- 当 `project.md` 小于 8 KB 时，允许作为 Project Memory section 注入全文。
- 超过 8 KB 时只注入路径、mtime、char count，并让模型用 `read/grep` 查看。

## Acceptance Evidence

主路径：
- 用户在 chat 输入“以后这个项目的原则是：代码只传事实，语义由模型合成，请记到项目记忆”。
- UI 显示需要用户确认保存到 `memory/project.md`。
- 用户确认后文件 fresh。
- 下一轮 Recall context bundle 包含 `memory/project.md` 路径或全文。
- 下一轮模型可以基于该 Markdown 自然回答，不需要字段。

证据：
- Gate-0 exit 0。
- Unit test: `context_bundle` includes `memory/context_spine.md` before other sections.
- Unit test: `context_bundle` lists `memory/project.md` path.
- Unit test: small `memory/project.md` content appears in bundle.
- Unit test: large `memory/project.md` content is not injected wholesale.
- Command/UI test: project memory write requires user confirmation.
- Bench trace: second chat turn reads or sees `memory/project.md` before final answer.
- Runtime file: `%LOCALAPPDATA%\cozmio\memory\project.md` mtime is fresh after confirmed write.
- Runtime report: `verification/stage1/report.json` records `main_loop_anchor=recall_agent`, `project_memory_path`, `project_memory_consumed=true`, `final_answer_present=true`.

## RP-1: Main Loop Inventory And Anchor Report

**Current Truth**
- Cozmio has multiple loops; Stage 1 lacks one explicit main-loop anchor document in runtime evidence.
- `RecallSession::send()` is the only loop that maps directly to the chat page user experience.

**Implementation Shape**
- Add a Stage 1 runtime report writer or extend existing `verification/stage1/report.json`.
- Report mechanical fields:
  - `main_loop_anchor`: `"recall_agent"`
  - `entry_command`: `"recall_send_message"`
  - `session_id`
  - `context_bundle_built`: bool
  - `context_spine_path`
  - `project_memory_path`
  - `tools_called`
  - `final_answer_present`
- Do not report semantic fields.

**Key Path Tracing**

```text
recall_send_message
  -> RecallSession::send
  -> context bundle built
  -> run_react
  -> final answer
  -> report mechanical evidence
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| 优化错 loop | report `main_loop_anchor` mismatch |
| context bundle skipped | report `context_bundle_built=false` |
| turn ends at tool output | report `final_answer_present=false` |

**Acceptance Evidence**
- `verification/stage1/report.json` contains `main_loop_anchor="recall_agent"` after bench run.

## RP-2: Project Memory Store

**Current Truth**
- Plan04 defines `memory/profile.md` and `memory/skills/*.md`.
- Project-level memory is not yet named as a separate runtime file.

**Implementation Shape**
- Add project memory commands or reuse existing memory-file command surface with a fixed path:

```text
<data_dir>/memory/project.md
```

- Operations:
  - create if missing.
  - open/edit whole Markdown file.
  - replace content after user confirmation.
  - delete after user confirmation.
- Path validation:
  - canonical path starts with `<data_dir>/memory/project.md`.
  - file extension is `.md`.
  - max direct injection size is 8 KB.
- No parser for headings.
- No JSON schema.

**Key Path Tracing**

```text
user asks to remember project instruction
  -> assistant proposes Markdown text
  -> user confirms
  -> write memory/project.md
  -> context_spine lists project.md
  -> context_bundle consumes project.md path/content
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| unconfirmed model output writes project memory | command test requires confirmation |
| project memory lands outside memory root | path test |
| code parses headings as behavior | scan for project memory parser |

**Acceptance Evidence**
- Confirmed write creates fresh `memory/project.md`.
- Unconfirmed proposal creates no file.

## RP-3: Context Bundle Project Memory Consumption

**Current Truth**
- `context_bundle.rs` does not read `memory/project.md`.
- Plan02 already requires `context_spine` first.

**Implementation Shape**
- Extend `context_bundle.rs` after RP-0/RP-1 from Plan02:
  - include spine first.
  - include project memory section second or under durable memory section.
  - if `project.md` <= 8 KB, inject content.
  - if larger, inject path + mtime + char count only.
- Keep `profile.md` and `skills/` path-only by default.

**Key Path Tracing**

```text
build_system_prompt_for_send
  -> context_bundle::build(data_dir, session_id)
  -> read memory/context_spine.md
  -> read/list memory/project.md
  -> inject Markdown bundle
  -> provider request
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| project memory never reaches model | context bundle snapshot fails |
| large project memory bloats prompt | size fixture fails |
| project memory outranks latest chat turn | prompt order snapshot checks latest user message remains in messages after system |

**Acceptance Evidence**
- Snapshot contains `Project memory` section.
- Large file fixture contains path only, not full body.

## RP-4: Context View Command For What The Model Sees

**Current Truth**
- Claude Code has `/context` showing transformed API view.
- Cozmio currently lacks a single user-facing or bench-facing “what did Recall see” artifact.

**Implementation Shape**
- Add a bench/debug command that writes:

```text
verification/stage1/context_view.md
```

- Content is the final system prompt plus context bundle for one test send.
- It must include:
  - `memory/context_spine.md` section when file exists.
  - `memory/project.md` section or path.
  - `world/current.md` excerpt.
  - omitted large-file notices.
- It must exclude:
  - provider API keys.
  - raw huge day files.
  - forbidden semantic fields.

**Key Path Tracing**

```text
stage1 bench
  -> build_system_prompt_for_send
  -> write context_view.md
  -> parse report
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| debug artifact differs from real prompt | command calls same builder |
| artifact leaks secrets | scan for provider keys and token labels |
| artifact contains forbidden fields | Gate-0 |

**Acceptance Evidence**
- `verification/stage1/context_view.md` exists after bench.
- It contains `context_spine.md` and `project.md`.

## Parallelization

Can run after Plan02 RP-0/RP-1:
- RP-2 Project Memory Store.
- RP-4 Context View Command.

Must run sequentially:
- Plan02 RP-0 Context Spine Writer before Plan02 RP-1 Context Bundle Consumption.
- Plan02 RP-1 before this plan RP-3.
- This plan RP-3 before Plan04 skill/profile recall bench.

Plan04 can start in parallel with Plan02 only for file store commands:
- `memory/profile.md` command work.
- `memory/skills/*.md` confirmed write work.

Plan04 recall behavior waits for Plan02 context bundle and this plan project-memory/context-view anchor.

## M1/M2/M3

- M1：master commit includes context spine loading, project memory file commands, context view report.
- M2：default Recall chat path calls context bundle builder that reads spine and project memory.
- M3：runtime has fresh `memory/project.md`, fresh `verification/stage1/context_view.md`, and a trace where final answer appears after project memory was present in context.

## A-F Self Review

- A. Spec input complete: Stage 1 context design plus Plan02 and Plan04 read.
- B. Current Truth grounded: Claude Code `claudemd.ts`, `context.ts`, `/memory`, `/compact`, `/context`; Cozmio `session.rs` and `context_bundle.rs`.
- C. Data flow closed: user confirmed memory -> file -> spine -> bundle -> model -> tool/read or final answer.
- D. Risks mapped: wrong loop, unconsumed file, unconfirmed write, huge prompt, final answer absence.
- E. Open choices closed.
- F. Verification mechanical: unit snapshots, Gate-0, bench trace, runtime report, context view artifact.
