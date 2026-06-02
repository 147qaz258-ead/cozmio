# Cozmio Stage 1 重新设计：世界事实、上下文压缩、通用 Agent 闭环

日期：2026-05-31

状态：取代同日早先的 Stage 1 “复盘卡 / 页面锚点 / Skill 字段化”设计。

输入：
- `cozmio_stage1_targets.md`
- `AGENTS.md`
- `docs/superpowers/specs/2026-05-31-agent-loop-methodology.md`
- Claude Code 源码：`D:\C_Projects\Agent\claude-code\src`

外部参考：
- Claude Code subagents 文档：https://code.claude.com/docs/en/subagents
- Claude Code SDK subagents 文档：https://code.claude.com/docs/en/agent-sdk/subagents
- Anthropic Building Effective Agents：https://www.anthropic.com/engineering/building-effective-agents
- Hermes Agent docs：https://hermes-agent.nousresearch.com/docs/
- OpenHuman：https://github.com/tinyhumansai/openhuman

## 0. 先撤销早先错误

早先文档有 4 个方向错误：

1. 把“产品希望看到的表达”写成了模型必须输出的字段。
2. 设计了 `page_anchor_card`、`recap_card`、`flow_candidate`、`skill_draft` 这类结构化业务协议。
3. 把“保存 Skill”写成漏斗主轴，过早固定了用户价值形态。
4. 增加了 `session_search`、`skill_search` 等专用工具，偏离了已经建立的通用 `read / grep / glob` 工具路线。

这些都容易把语义变成代码约束。Cozmio 的原则不是“禁止模型说这些话”，而是“代码不要规定模型必须按这些语义字段说话”。

## 1. Stage 1 的正确 Framing

Stage 1 不是“让模型填复盘字段”。

Stage 1 是：

```text
把世界事实压缩成 Agent 能读的上下文，
让主 Agent 在聊天 / 复盘 / 后续任务中自由使用这些上下文，
必要时自己调用通用工具或子 Agent，
最后自然语言回答或写普通 Markdown 文件。
```

也就是说，Stage 1 的核心产物不是某张卡，也不是某个字段 schema，而是：

- world 文件越来越能被 Agent 读懂。
- session 历史不会丢。
- 上下文会压缩。
- 工具结果会回灌。
- 子 Agent 能被主 Agent 按需调用。
- UI 能渲染模型真实输出和工具活动，而不是解析业务字段。

## 2. Claude Code 给出的真实设计参考

### 2.1 Subagent 是上下文隔离工具，不是固定工作流

Claude Code 文档说明：subagent 用于把会污染主上下文的大量搜索、日志、文件内容放到独立上下文里，只把最终结果返回主会话。Claude 根据 subagent description 决定是否委派；用户也可以显式点名。

对应 Cozmio：

- 不要设计“每次复盘必调用某个子 Agent”。
- 只提供 `Agent` / `Task` 这类可选能力。
- 主 Agent 判断任务是否需要隔离上下文。
- 子 Agent 输出就是普通文本结果或输出文件路径，不是产品字段。

### 2.2 Subagent 落地为 Markdown 定义 + JSONL transcript

Claude Code subagent 定义是 Markdown + YAML frontmatter。

典型形态：

```markdown
---
name: research
description: Use when broad codebase search would flood the main context
tools:
  - Read
  - Grep
  - Glob
model: haiku
---

Search the codebase and return concise findings with file paths.
```

运行产物不是一个业务 schema，而是 transcript：

```text
~/.claude/projects/<project>/<sessionId>/subagents/agent-<agentId>.jsonl
```

对应 Cozmio：

- 子 Agent 定义用 Markdown。
- 子 Agent 运行历史用 JSONL。
- 主会话只拿最终文本 summary 或输出文件路径。
- UI 可以显示“某个 Agent 运行中 / 完成 / 可打开 transcript”，但不解析业务语义。

### 2.3 Compact 是普通文本摘要，不是业务字段

Claude Code 的 compact prompt 让模型总结对继续工作有用的内容，输出 `<summary>` 文本。它会强调用户请求、文件、错误、当前工作、下一步，但这是压缩指令，不是运行时代码字段协议。

对应 Cozmio：

- Cozmio 的记忆压缩应该是 Markdown / text summary。
- 可以有模板标题作为人类阅读和压缩指导。
- 不能让业务代码依赖这些标题判断含义。
- 旧内容进入 summary，新内容保留原文。

### 2.4 Session Memory 是 Markdown 模板，但代码不消费语义字段

Claude Code session memory 模板有标题：

```markdown
# Current State
# Task specification
# Files and Functions
# Workflow
# Errors & Corrections
# Learnings
# Worklog
```

重点不是“每个标题都是业务字段”，而是给模型编辑普通 Markdown 的稳定骨架。代码只负责读写文件和预算，不靠某个 section 做业务判断。

对应 Cozmio：

- 可以有 `memory/session.md`、`memory/world.md`、`memory/skills/*.md`、`memory/profile.md`。
- 它们是 Agent 可读文本，不是代码可路由字段。
- UI 可以把 Markdown 原样渲染。
- 如果模型没生成某段，就不渲染对应内容。

### 2.5 Task output 是文件，UI 读 tail / final result

Claude Code 后台任务会把输出写到文件，UI 轮询 tail，完成后主 Agent 可读输出文件。它没有把每种任务输出做业务字段。

对应 Cozmio：

- 长过程复盘、压缩、检索可以作为后台任务。
- 任务输出落普通 `.md` 或 `.jsonl` transcript。
- UI 显示任务状态、tail、完成摘要、打开文件。
- 不需要设计“复盘卡 schema”。

## 3. Cozmio 世界原则的正确落点

代码允许做：

- 采集事实。
- 写 append-only 事件。
- 生成机械投影。
- 压缩文本长度。
- 做路径、权限、预算、错误处理。
- 调用模型。
- 调用工具。
- 记录 transcript。
- 按类型渲染工具事件、文本、错误、文件链接。

代码不允许做：

- 判断任务语义。
- 给事件写业务状态。
- 要求模型输出固定业务字段。
- 因为某个字段存在就触发业务路由。
- 把模型的未确认判断写成事实。

模型允许做：

- 用自然语言描述它从上下文中看到的模式。
- 自己决定是否需要读取更多事实。
- 自己决定是否需要子 Agent。
- 自己决定是否要生成 Markdown 文件。
- 在回答中提出可保存、可复用的做法。

但系统不把这些内容强制成字段。

## 4. Stage 1 文件形态

### 4.1 世界事实文件

```text
world/current.md
world/days/YYYY-MM-DD.md
world/sessions/<session-id>.jsonl
```

原则：

- 只写事实。
- JSONL 只服务 replay / trace。
- Markdown 服务模型阅读。
- 不出现任务状态、意图、重要性、卡点、重复等代码字段。

### 4.2 压缩文件

```text
memory/session/<session-id>.md
memory/daily/YYYY-MM-DD.md
memory/project/*.md
```

原则：

- 普通 Markdown。
- 可有标题，但标题只是模型写作引导，不是业务协议。
- 代码只按文件路径、时间、来源、大小、引用关系处理。
- 如果模型没写某部分，UI 不补、不伪造、不报错。

### 4.3 Agent transcript

```text
agents/main/<session-id>.jsonl
agents/subagents/<parent-session-id>/agent-<agent-id>.jsonl
```

原则：

- 每条消息、工具调用、工具结果、错误、压缩边界都 append。
- transcript 用于恢复、审计、压缩。
- 子 Agent transcript 独立，不污染主上下文。

### 4.4 可复用能力文件

```text
memory/skills/<name>.md
```

原则：

- Skill 是 Markdown，不是表单 schema。
- 用户可以编辑整个文件。
- 可以有建议模板，但代码不解析业务字段。
- 保存动作只是“保存一个 Agent 可读 Markdown 能力文件”，文件落在运行时 `%LOCALAPPDATA%\cozmio\memory\skills\`。

一个 Skill 可以长这样：

```markdown
# 路演材料检查

当我在整理路演材料时，先帮我看最近打开的 PPT、文档和浏览器资料。

请优先做三件事：
- 找出我刚才反复修改或查看的内容。
- 帮我写一个下一步清单。
- 如果材料里出现评委、融资、demo、技术路线，帮我列可能追问。

不要自动修改源文件。需要写文件时先问我。
```

这就是 Skill。它不需要 `输入信息 / 执行步骤 / 风险边界` 这些代码字段。

## 5. Stage 1 主循环

```text
User message / UI trigger
  -> build context bundle from world + memory + transcript summary
  -> model
     -> maybe use read / grep / glob
     -> maybe spawn subagent
     -> maybe write Markdown file
     -> final natural-language response
  -> UI renders:
       text
       tool activity
       subagent activity
       file links
       errors
```

唯一正常终点：模型给出最终自然语言回答。

工具调用、子 Agent 完成、压缩完成、文件写完，都不是用户最终回答。

## 6. 工具设计

保留通用工具：

- `read`
- `grep`
- `glob`
- `write` 或受控文件编辑工具
- `agent` / `task`，用于隔离上下文或后台运行

不设计 Stage 1 专用工具：

- 不设计 `session_search`
- 不设计 `skill_search`
- 不设计 `page_anchor`
- 不设计 `recap_card`
- 不设计 `flow_candidate`

如果要查 session，就让模型用 `glob` 找文件、用 `grep` 搜关键词、用 `read` 读上下文。

如果后续证明通用工具太低效，再做机械索引工具，但工具名仍描述事实访问能力，不描述业务语义。

## 7. UI 渲染原则

UI 渲染 message stream，不渲染业务字段。

可渲染类型：

- assistant text
- thinking / reasoning 折叠块
- tool use summary
- tool result summary
- subagent started / running / completed
- file link
- error chrome
- compact boundary

不渲染类型：

- `recap_card.title`
- `page_anchor.current_task`
- `state=stuck`
- `skill.required_inputs`

如果模型自然语言写了一个复盘，UI 就把它当 Markdown 渲染。

如果模型写了一个文件，UI 就显示文件链接。

如果模型没有写，就不显示。

## 8. 上下文压缩优先级

Stage 1 优先解决这些问题：

1. 主会话历史不要丢。
2. 工具结果不能无限塞进主上下文。
3. world/day/session 文件要能被通用工具查。
4. 长 session 要有 compact summary。
5. 子 Agent 的大规模搜索不污染主上下文。
6. 压缩结果可读、可编辑、可追溯。

压缩不是“提取字段”，而是把旧上下文变成可继续工作的文本。

## 9. 旧模块处理

这些旧模块不能直接重新激活：

- `main_loop.rs`
- `shadow_mode.rs`
- `decision_queue.rs`
- `autonomy.rs`
- `task_proposal_commands.rs`
- `task_context_protocol.rs`
- `recovery.rs`
- `self_iteration.rs`
- `memory_compaction.rs`
- `daily_dream.rs`
- `executor_adapter.rs`
- `ledger.rs`
- `popup_tool.rs`
- `prompt_context/`

处理原则：

- 先审计它们是否违反语义边界。
- 能复用的只有事实采集、压缩、trace、预算、权限、错误透传。
- 不能复用任务状态、主动判断、决策队列、卡点分类、语义标签。
- 复用时必须通过新通用主循环接线，不恢复旧 v1 主动系统。

## 10. Stage 1 成功画面

用户问：

```text
我刚才在做什么？帮我整理一下接下来怎么推进。
```

Cozmio：

- 调用 `grep/read/glob` 看 world 和 memory。
- 必要时启动一个子 Agent 去读大量历史。
- 主对话中显示工具和子 Agent 活动。
- 最后给出一段中文回答。
- 如果它认为有可复用做法，可以自然语言建议“我可以把这段做法保存成一个 Markdown skill”。
- 用户同意后，写一个普通 `memory/skills/*.md` 文件。

没有固定复盘字段。没有代码解析语义。没有页面锚点卡 schema。

## 11. 验收

验收不是字段完整率。

验收是：

- 主会话能连续追问，不丢上下文。
- 工具和子 Agent 的大量输出不会污染主上下文。
- 压缩文件能帮助下一轮回答。
- UI 不空白，能显示文本、工具、子 Agent、文件链接、错误。
- 用户可以把模型自然语言生成的 Markdown 保存下来，并在之后被通用工具读到。
- 没有 FORBIDDEN_FIELDS 进入 Bronze / Silver / model context。

## 12. 结论

Cozmio Stage 1 应该像 Claude Code 一样：给模型通用工具、上下文、压缩和子 Agent 隔离能力，让模型自己决定怎么表达。产品可以把自然语言结果渲染得好看，但代码不能要求模型填业务字段。
