# Cozmio 旧模块激活设计：只复用机械能力，不复活语义状态机

日期：2026-05-31

上游设计：
- `docs/superpowers/specs/2026-05-31-stage1-context-compression-and-world-agent-design.md`
- `docs/superpowers/specs/2026-05-31-agent-loop-methodology.md`

输入材料：
- `C:\Users\29913\.codex\attachments\ca7d8973-622c-498b-a4a9-161e9a1eb691\pasted-text.txt`
- `cozmio/src-tauri/src/main_loop.rs`
- `cozmio/src-tauri/src/archive/**`

参考：
- Claude Code subagents: https://code.claude.com/docs/en/subagents
- Claude Code SDK subagents: https://code.claude.com/docs/en/agent-sdk/subagents
- Anthropic Building Effective Agents: https://www.anthropic.com/engineering/building-effective-agents
- OpenHuman: https://github.com/tinyhumansai/openhuman
- Hermes Agent: https://hermes-agent.nousresearch.com/docs/

## 0. 设计立场

旧模块不能因为“已经写了很多代码、能编译”就重新接上主线。Cozmio 当前要纠错，不是兼容旧错。

激活原则：

```text
能保存事实的，保留。
能压缩上下文的，改造。
能隔离长任务的，重写成 task/subagent。
会替模型判断语义的，禁止恢复。
```

## 1. 从参考项目抽出的可用原则

### Claude Code

可借：
- Subagent 是按需工具，不是固定流程。
- Subagent 有独立上下文，主会话只收最终结果或输出路径。
- Compact 是文本摘要，不是业务字段。
- Session memory 是 Markdown 模板，代码不靠标题判断业务。
- 后台任务输出落文件，UI 读 tail / final answer。

不能借错：
- 不要把 Todo / Task 工具变成 Cozmio 的业务语义状态。
- 不要让 UI 解析模型自然语言成“复盘字段”。

### OpenHuman

可借：
- 定期同步外部/本地事实进入可检索 memory tree。
- HTML / 工具结果 / 抓取结果进入模型前做 token 压缩。
- SQLite 可以做索引，但 Markdown vault 给用户和 Agent 看。
- 安全策略分 read-only / supervised / full 这样的机械权限层。

不能借错：
- 不照搬 118+ integrations。
- 不把 memory tree 变成代码决定语义的分类树。
- 不用连接器数量替代 Cozmio 的世界事实质量。

### Hermes Agent

可借：
- 工具运行时、技能文件、任务 transcript、后台执行。
- Agent 自己选择工具和行动。

不能借错：
- Stage 1 不上长链自动执行。
- 不做高风险自动操作。

## 2. 激活分类

### A 类：可以优先改造激活

这些模块有可救的机械能力。

| 模块 | 可复用部分 | 必须删除/改名的部分 | 新角色 |
|---|---|---|---|
| `memory_compaction.rs` | packet 构建、source_refs、预算触发、prompt/artifact 文件 | run guide promotion、proposal 语义、状态类输出 | `context_compactor` |
| `daily_dream.rs` | daily packet、pending review artifact、source_refs、Markdown 输出 | “dream”产品名、promotion 语义 | `daily_context_summary` |
| `executor_adapter.rs` | event kind whitelist、transcript ref、tool/stdout/stderr/file/error 事件 | executor dispatch、任务语义、自动执行 | `external_task_trace` |
| `ledger.rs` | append-only 记录、文件落盘、时间戳 | decision/task semantic ledger | `trace_journal` |
| `autonomy.rs` | 预算数字、权限 mode、用户可配置开关 | autonomy 命名、主动出击语义 | `permission_budget` |

### B 类：只能拆零件，不能整体激活

| 模块 | 可拆零件 | 禁止恢复 |
|---|---|---|
| `main_loop.rs` | model health、watchdog、output inbox、window monitor polling | 主动观察后直接判断/弹窗/提议 |
| `prompt_context/` | clip、format helper、trace persistence | current_screen/task_context/long_term_memory 这种字段化 prompt packet |
| `recovery.rs` | HTTP/tool/provider 错误文本、失败透传 | failure classification 驱动业务路由 |
| `task_context_protocol.rs` | 文件路径组织、Markdown 文件读写 | TaskContextPromptPacket 字段协议 |
| `task_proposal_commands.rs` | 用户确认写入 pattern | proposed_title/proposed_next_step/missing_questions/risk_notes schema |

### C 类：保持归档，暂不激活

| 模块 | 原因 |
|---|---|
| `shadow_mode.rs` | 容易恢复旧“影子观察 -> 语义提议”模式 |
| `decision_queue.rs` | “decision”命名和队列职责会诱导代码路由语义 |
| `self_iteration.rs` | 自动改进过早，容易越过用户确认和验证门 |
| `popup_tool.rs` | 弹窗解析与主动提示会把 Stage 1 拉回旧主动系统 |
| `dashboard_commands.rs` | 依赖旧 proposal/decision/shadow surface |
| `daily_dream_commands.rs` | accept/reject dream proposal 仍是旧语义操作面 |

## 3. 模块逐项设计

### 3.1 `memory_compaction.rs` -> `context_compactor`

保留：
- `CompactionSourceRef`
- packet 构建。
- line / char / token 预算。
- prompt_path / packet_path / artifact_path。
- source_refs。

改动：
- 删除或不接 `RunGuide`、`TopicNote` 这类业务化 artifact kind。
- 输出普通 Markdown summary。
- 触发原因只允许机械预算：token、line、char、age、manual。
- 模型只产出文本 summary。
- 代码不解析 summary 的章节。

文件形态：

```text
memory/compact/<session-id>/<compact-id>.packet.json
memory/compact/<session-id>/<compact-id>.prompt.md
memory/compact/<session-id>/<compact-id>.summary.md
agents/main/<session-id>.jsonl
```

### 3.2 `daily_dream.rs` -> `daily_context_summary`

保留：
- 每日 source packet。
- pending review。
- Markdown artifact。
- source_refs。

改动：
- 名称从 dream 改成 daily context summary。
- 不进入长期记忆，除非用户明确保存或后续被验证使用。
- 不写“状态判断”类字段。

文件形态：

```text
memory/daily/YYYY-MM-DD.packet.json
memory/daily/YYYY-MM-DD.prompt.md
memory/daily/YYYY-MM-DD.summary.md
```

### 3.3 `executor_adapter.rs` -> `external_task_trace`

保留：
- event kinds: `assistant_message`、`tool_call`、`tool_result`、`stdout`、`stderr`、`file_changed`、`permission_requested`、`error`。
- forbidden event kind scan。
- transcript refs。

改动：
- 不做 executor dispatch。
- 不让 `task_summary` 变成语义路由依据。
- 只作为外部任务/子 Agent transcript ingestion。

### 3.4 `main_loop.rs` -> `runtime_watchdog_parts`

保留零件：
- ModelHealth。
- OutputInbox。
- watchdog。
- window monitor fact polling。

禁止恢复：
- 对窗口变化的主动判断。
- popup output。
- decision queue。
- task proposal。
- shadow/autonomy route。

新位置：

```text
runtime/watchdog.rs
runtime/model_health.rs
runtime/output_inbox.rs
```

### 3.5 `prompt_context/` -> `context_bundle_builder`

保留：
- clip。
- source block formatting。
- trace persistence。

改动：
- 不输出字段化 `current_screen / task_context / long_term_memory` packet。
- 输出自然语言/Markdown context bundle。
- 不追加 `memory_suggestion_instruction` 这种固定业务尾巴。

正确形态：

```markdown
# Current world facts

...

# Recent conversation summary

...

# Available files

...
```

这些标题是阅读辅助，不是代码协议。

### 3.6 `task_context_protocol.rs` -> `workspace_notes`

保留：
- 基于目录的 Markdown 文件组织。
- manifest hash。
- append amendment。

改动：
- 不使用 `TaskContextPromptPacket`。
- 不再有 proposal buckets。
- 用户或 Agent 写普通 `notes.md`。

### 3.7 `autonomy.rs` -> `permission_budget`

保留：
- read-only / confirm / supervised 之类权限预算。
- 每日/每小时计数。

改动：
- 命名不叫 autonomy。
- 不决定 Agent 是否主动出击。
- 只在工具调用执行前 gate。

### 3.8 `decision_queue.rs`

不激活。

原因：
- “decision queue”会让后续代码把模型表达变成待处理业务对象。
- 若确实需要用户确认，未来新建 `approval_queue`，只存机械确认请求：

```json
{
  "approval_id": "...",
  "created_at": 0,
  "requested_by": "tool_call",
  "action": "write_file",
  "target_ref": "...",
  "raw_message": "...",
  "status": "pending"
}
```

### 3.9 `self_iteration.rs`

不激活。

未来只允许用户显式触发：

```text
请检查 Cozmio 最近的失败日志并写一份改进计划
```

输出为普通 Markdown plan，不自动改代码。

## 4. 激活顺序

第一批：压缩和上下文
1. `context_compactor`
2. `daily_context_summary`
3. `context_bundle_builder`

第二批：任务/子 Agent 隔离
4. `external_task_trace`
5. `runtime/output_inbox`
6. `subagent transcript`

第三批：权限和审计
7. `permission_budget`
8. `trace_journal`

暂不激活：
- shadow
- decision queue
- task proposal
- self iteration
- popup

## 5. 设计结论

旧模块真正有价值的是工程骨架：文件、trace、预算、压缩、错误、权限。旧模块危险的是语义命名和主动系统。Stage 1 的激活必须把这些工程骨架拆出来，放进新的通用 Agent loop，而不是复活旧产品逻辑。
