# 设计与实现偏差记录

> 日期: 2026-05-12
> 性质: 设计意图与实际实现之间的重大偏差，作为后续设计文档的素材

---

## 问题一：human_context.md 路径错位（严重）

### 设计意图

human_context.md 是 Cozmio 的"人的电脑记忆文件"。设计上：
- consolidation agent 通过 `update_hot_context` 操作提出修改草案
- 草案存储在 memory DB 的 `hot_context_proposal` layer
- 用户通过 MemoryInspector UI 手动确认后写入文件
- 每次模型调用前，`prompt_context.rs` 读取此文件注入 prompt

### 实际实现

**文件实际位置**：
```
%LOCALAPPDATA%\cozmio\docs\context\human_context.md
```

**代码读取路径**（3 处全部相同，全部错误）：
```
%LOCALAPPDATA%\cozmio\human_context.md    ← 文件不存在
```

| 代码位置 | 函数 | 读取路径 |
|---------|------|---------|
| `prompt_context.rs:624-629` | `load_hot_stable_context()` | `%LOCALAPPDATA%\cozmio\human_context.md` |
| `memory_consolidation.rs:774-776` | `default_hot_context_path()` | 同上 |
| `memory_compaction.rs:1340-1342` | `human_context_path()` | 同上 |

**后果**：
- `load_hot_stable_context()` 每次返回空字符串
- hot_context 从未注入过任何一次模型 prompt
- `set_hot_context()` 写入到错误路径，写入内容也不会被读取
- 用户在 MemoryInspector 看到的可能是旧文件内容（通过 `get_hot_context` 读错误路径返回空）

### 维护链路（设计 vs 实际）

```
设计意图：
  consolidation agent → update_hot_context → DB proposals → 用户手动确认 → 写入文件 → 注入 prompt

实际状态：
  consolidation agent → update_hot_context → DB proposals（写入成功）
  用户手动确认 → set_hot_context() → 写到错误路径（无人读取）
  prompt_context → load_hot_stable_context() → 读错误路径 → 返回空
```

### 相关死代码

`human_memory.rs` import 了 `crate::context_files::{human_context_path, HUMAN_CONTEXT_SOURCE_PATH}`，但 `context_files` 模块不存在于 `main.rs` 的 mod 声明中。此文件从未被编译，是死代码。

### 原始设计文档

- `docs/superpowers/specs/2026-04-28-context-harness-h1-design.md`
- `docs/superpowers/specs/2026-04-27-context-module-design.md`（内容为空）
- `docs/superpowers/specs/2026-05-07-agent-self-maintained-memory-flywheel-design.md`（核心设计文档）

### 设计文档里的明确要求

**关于持续更新**（flywheel-design 第 91 行，设计原则第 4 条）：
> `human_context.md` is hot memory for stable context, not a rolling observation summary.

**关于更新频率**（flywheel-design 第 109 行，当前问题诊断）：
> The hot path rewrites `human_context.md` too often and treats the file as a current rolling summary.

**关于更新方式**（flywheel-design 第 202-210 行，Layer 4: Hot Stable Context）：
> Small always-loaded memory, replacing the current rolling use of `human_context.md`.
> This file should be updated by consolidation, not every observation.

**关于压缩**（flywheel-design 第 500-513 行，17.8 Forgetting, Decay, And Compression）：
> - Hot stable context must have a hard character budget.
> - Consolidation should merge near-duplicate memories instead of appending forever.
> - Forgetting must be visible and reversible.

**实施方向**（flywheel-design 第 356 行）：
> Stop treating hot memory maintenance as an every-observation rewrite.

**设计选择**（flywheel-design 第 117-133 行）：
- Approach A "Keep rewriting human_context.md" → **rejected**
- Approach C "Agent-owned consolidation over factual experience" → **chosen**

### 压缩触发机制（已实现但路径断路）

`memory_compaction.rs` 中 `evaluate_compaction_triggers()` 实现了阈值触发：

| 触发条件 | 默认阈值 |
|---------|---------|
| run_guide 行数 | > 200 行 |
| run_guide 字符 | > 25,000 字符 |
| 新 feedback 记录 | >= 5 条 |
| 新 recovery 记录 | >= 3 条 |
| 有文件变更的 session | >= 1 个 |
| 有失败的 session | >= 1 个 |
| 有用户反馈的 session | >= 1 个 |

但 `human_context_path()` 读的也是错误路径，压缩流程无法正确读取现有内容。

### 压缩实际运行情况（2026-05-12 20:00）

最新执行结果：`status: "failed"`, `failure_reason: "invalid_output"`。

原因：
1. 压缩提示词文件 72KB，远超 `qwen2.5:0.5b` 的处理能力
2. 模型输出无法解析为要求的 JSON 格式
3. 失败后无降级策略

### 压缩与 human_context.md 是两条独立路径

| 路径 | 写入内容 | 写入方式 |
|------|---------|---------|
| `memory_compaction/run_guide.md` | 压缩后的 run_guide | 模型生成 → 自动写入 |
| `%LOCALAPPDATA%\cozmio\human_context.md` | 热稳定上下文 | consolidation proposals → 用户手动应用（路径错误） |

设计意图是两者应该合并或协同，实际是完全独立的两条路径，且 human_context.md 路径错误导致从未生效。

---

## 问题二：记忆召回是纯机械管道（设计缺失）

### 设计意图

记忆系统应该有智能的召回策略，能根据场景自适应。

### 实际实现

`prompt_context.rs:build_popup_context()` 每次窗口变化时执行完全相同的管道：

```
每次窗口变化 → 完全相同的管道 → 完全相同的逻辑
  ├── get_recent_tail(18) — 固定条数
  ├── load_hot_stable_context() — 返回空（路径错误）
  ├── load_compact_run_guide() — 读文件
  ├── load_run_guide() — 读文件
  ├── open_memory_db().ok() — 静默失败
  ├── create_provider(FastEmbed).ok() — 静默失败
  └── build_recall_admission()
      ├── recent_feedback_facts(4) — 固定上限
      └── admitted_memories(4) — 固定上限
          └── recall_active_hybrid_with_status() — 每次相同查询逻辑
```

### 缺失的能力

| 能力 | 状态 |
|------|------|
| 召回质量评估 | 无。召回了什么、有没有用，完全不知道 |
| 自适应召回策略 | 无。不管当前场景是否需要记忆 |
| 失败检测与报警 | 无。`.ok()` 静默吞掉所有错误 |
| 召回效果追踪 | 无。不记录召回结果是否对模型有用 |
| 跳过无用召回 | 无。刚召回过、结果为空的，下次照样查 |
| 查询优化 | 无。始终用窗口标题+进程名拼接 |

### 静默失败点

```rust
// prompt_context.rs:100-102
let db = crate::memory_consolidation::open_memory_db().ok();  // 静默吞掉错误
let store = db.as_ref().map(AgentMemoryStore::new);
let embedding_provider = create_provider(ProviderType::FastEmbed).ok();  // 静默吞掉错误
```

如果 DB 打开失败或 embedding provider 创建失败，整个召回过程静默跳过，没有任何日志。

---

## 问题三：prompt 没有信息来源标签（核心设计缺陷）

### 用户洞察

> 模型现在收到的 prompt 里，所有信息混在一起，没有标注来源。截图内容、记忆内容、系统日志——模型不知道哪个是"现在看到的"，哪个是"之前记住的"。这就是为什么它会把 Claude 对话窗口里的文字当成工作上下文来处理。

### 当前 prompt 结构

```
[系统指令 - 四个固定输出字段]
窗口标题: {title}
进程名: {process}

process_context_facts: stay_duration_seconds=..., switches_last_minute=...

local_context:
[所有信息混合在一起，无来源标签]
  - process_context_facts（重复）
  - current_window
  - hot_stable_context（空，因为路径错误）
  - compact_run_guide
  - run_guide
  - recall_admission（记忆召回结果）
  - action_log_tail
  - memory_suggestion_instruction
```

### 问题

模型无法区分：
- `current_window` 的标题 = 当前屏幕
- `admitted_memories` 的 body = 历史记忆
- `action_log_tail` 的内容 = 系统日志
- `hot_stable_context` = 用户长期偏好

### 用户提出的最小修复

给 prompt 输入加两个语义标签：
- `【当前屏幕】` — 当前看到的内容
- `【历史记忆】` — 之前积累的记忆

---

## 问题四：四个固定字段仍然强制渲染

### 设计意图

模型输出应该是自由的自然语言，不被格式约束。

### 实际实现

四个字段（看到什么/可能能帮什么/为什么现在不行动/如果要行动需要用户确认什么）在三层独立存在：

| 层 | 文件 | 作用 |
|----|------|------|
| Prompt | `model_client.rs:229-234` | 指示模型按四字段输出 |
| 后端 fallback | `main_loop.rs:917-931` | 模型输出为空时补全四字段 |
| 前端解析 | `StatusPanel.js:536-593` | 强制解析为四字段，缺失的用硬编码默认值 |

即使修改 prompt 不要求四字段输出，前端仍会强制解析并渲染。

### 违反的原则

`product-types.md` 中明确写了：

> 模型输出是高维语义产物，系统（程序）是低维结构。系统必须适配模型的自然输出，而不是反过来约束模型。
>
> 违反此原则的典型症状：Prompt 写死 MODE: / REASON: / USER_HOW: 格式，模型输出被限制成一两句话。

当前的四字段结构与此症状完全一致。

---

## 问题五：通知弹窗是居中模态对话框

### 设计意图

通知应该是右下角的非侵入式 toast。

### 实际实现

`config.rs` 中 `request_use_native_dialog` 默认为 `true`，导致：
- 走 `notification_manager.rs:show_confirmation_dialog()`
- 使用 `tauri_plugin_dialog` 的 `app.dialog().show()`
- 渲染为**屏幕居中的 OS 模态对话框**，阻塞交互

`request_use_native_dialog` 设为 `false` 时走 `send_confirmation_notification()`，使用 Windows Toast API，渲染为右下角通知。

### 修复

将 `config.rs` 中 `request_use_native_dialog` 默认值改为 `false`。

---

## 问题六：内部错误可能泄漏到模型上下文

### 问题描述

当 Ollama HTTP 请求失败时，错误信息可能进入 action_log，进而被 `prompt_context.rs` 的 `action_log_tail` 拼入下一次模型 prompt。模型收到"HTTP request failed"后可能将其解读为用户工作内容，触发不必要的弹窗。

### 当前状态

`action_log_tail` 会包含最近 6 条 ActionRecord，其中可能包含 `error_text` 字段。这些错误没有被过滤。

### 需要确认

- 是否真的有 error 记录进入了 action_log_tail
- 如果有，是否需要在 `format_action_log_tail()` 中过滤掉 `status_label=DIAG_ERROR` 的记录

---

## 新功能需求：聊天页面

### 背景

记忆页面显示 `total=0 active=0`，用户无法验证"长期记忆功能是否真的在工作"。需要一个更直观的验证方式。

### 需求

在左侧导航栏新增"聊天"页面，与工作台、会话、记忆、设置并列。

**核心功能**：用自然语言问 Cozmio 它自己知道什么。

**用户输入示例**：
- "你现在记得关于我项目的什么"
- "刚才那个报错是怎么回事"
- "我最近在做什么"

**实现方式**：
- 调用本地模型
- 把当前记忆上下文、最近的 action_log、session episodes 作为背景
- 用自然语言回答
- 不需要多轮对话，一问一答
- 每次问题都带上当前完整记忆上下文

**UI 要求**：
- 底部输入框
- 上方显示对话记录
- 只显示自然语言，不需要技术字段

**目的**：让用户用一句话验证"长期记忆功能是否真的在工作"。

---

## 问题七：模型调用超时（已修复）

### 原因

`qwen3-vl:4b` 图像推理需要 60-100 秒，但 `model_timeout_secs` 默认 45 秒。每次调用超时后重试 3 次（指数退避 2s/4s/8s），总耗时约 195 秒。

### 已执行修复

- `config.rs` 中 `default_model_timeout_secs()` 从 45 改为 120
- 添加了模型调用诊断日志（`request_source`, `has_image`, `http_status`, `transport_error`）
- 诊断记录写入 `action_log.jsonl`

### 验证

重启后所有 `qwen3-vl:4b` 调用显示 `DIAG_OK`，响应时间 23-101 秒。

---

## 问题八：Executor 侧 Consolidation 实现不完整

### 设计文档描述

`flywheel-design.md` 第 448-451 行描述了 5 种 consolidation 触发时机：

| 时机 | 描述 | 推荐顺序 |
|------|------|---------|
| Manual developer command | 最安全的第一步 | Stage 1 |
| Local idle-time consolidation | 空闲时运行 | Stage 6 |
| Nightly local consolidation | 夜间运行 | 未排期 |
| Post-executor consolidation | 任务完成后自动运行 | **Stage 4** |
| Cloud/executor consolidation | 云端/executor 侧，需明确授权 | **Stage 7** |

设计推荐：先做 manual + post-executor consolidation。

### 实际实现状态

**Executor Memory Suggestion Channel**（`2026-05-11-executor-memory-suggestion-channel.md`）：

已实现。完整链路：

```
Executor 输出末尾写 "Cozmio 记忆建议：- ..."
  → executor_adapter.rs:extract_memory_suggestion() 提取
  → commands.rs:capture_executor_memory_suggestions_from_events() 捕获
  → ExecutorMemorySuggestionStore 存储（lifecycle=pending）
  → Sessions.js 显示 "记忆建议" 面板
  → 用户手动 接受/修改后接受/忽略
  → accept → 写入 AgentMemory → embedding backfill
```

关键代码：
- `executor_adapter.rs:555` — `MEMORY_SUGGESTION_MARKERS` 定义标记
- `executor_adapter.rs:571` — `extract_memory_suggestion()` 扫描文本
- `executor_suggestion_commands.rs` — 完整 Tauri commands
- `prompt_context.rs:636-640` — 每次 popup prompt 注入记忆建议指令
- `Sessions.js:563-688` — UI 面板

**Post-Executor Consolidation**（Stage 4）：

未实现。设计要求"任务完成后自动运行 consolidation agent"，但：
- `memory_consolidation.rs:939-942` 只有约束检查注释，没有自动触发逻辑
- 没有 executor 完成事件 → consolidation agent 的自动管道
- Stage 4 的"post-executor"是指自动运行 consolidation agent，不是 suggestion channel

**Cloud/Executor Consolidation**（Stage 7）：

未实现。设计要求"review-before-send"，完全没有对应代码。

### 偏差总结

| 设计意图 | 实际状态 |
|---------|---------|
| Executor 留下自然语言建议 | 已实现（suggestion channel） |
| 用户手动审核建议 | 已实现（Sessions UI） |
| 任务完成后自动跑 consolidation agent | 未实现（Stage 4） |
| 云端/executor 侧 consolidation | 未实现（Stage 7） |

---

## 问题九：向量认知循环（Cognition Loop）完全未实现

### 设计文档

`docs/superpowers/specs/2026-05-11-vector-cognition-loop-design.md`

### 设计意图

统一的 `CognitionCandidate` 类型，支持多种候选来源（屏幕观察、会话记忆、用户目标、反馈记忆、程序记忆、恢复记录、评估样本、executor 能力、项目笔记），通过 `run_cognition_competition` 在每次模型调用前进行多源竞争。

### 实际状态

| 设计组件 | 状态 |
|---------|------|
| `CognitionCandidate` 统一结构体 | 未实现 |
| `CognitionQuery` / `CognitionCompetitionTrace` | 未实现 |
| 中心化 embedding 配置（`[embedding]` section） | 未实现，硬编码各处 |
| `run_cognition_competition` 主循环调用 | 未实现 |
| Intent competition（多目标候选竞争） | 未实现 |
| `memory-cli recall --semantic` 语义召回 | 未实现，CLI 用 `ProviderType::Disabled` |

### 根本原因

**运行时 embedding 完全不工作**。`RP-LIVE1` 被阻塞：运行时 `cozmio.db` 中零条 agent memory 被 embedding。配置的 embedding 模型返回空输出。整个 向量召回 → 上下文改变 → 行为改变 的链条在运行时断裂。

---

## 问题十：记忆生命周期不完整

### 设计文档

`flywheel-design.md` Section 17.1

### 设计的生命周期状态

| 状态 | 含义 | 实现 |
|------|------|------|
| Draft | Agent 提出，未进入 popup context | 未实现 |
| Active | 可被召回 | 已实现 |
| Superseded | 被更新的记忆替代 | 已实现 |
| Rejected | 用户/审核者标记为错误 | 未实现（只有 DailyDream 有 Rejected） |
| Expired | 过期或场景特定 | 未实现 |
| Archived | 保留用于审计，不参与活跃召回 | 未实现 |

### 后果

记忆只增不减。没有过期、没有归档、没有拒绝状态。长期运行后记忆无限膨胀。

---

## 问题十一：遗忘/衰减/去重机制缺失

### 设计文档

`flywheel-design.md` Section 17.8

### 设计要求

- 被动观察记忆短保留期
- 反思记忆比原始记忆保留更久
- 不同层不同保留策略
- 热稳定上下文硬字符预算
- Consolidation 合并近似重复记忆（而非无限追加）

### 实际状态

| 机制 | 状态 |
|------|------|
| 被动观察短保留 | 未实现 |
| 分层保留策略 | 未实现 |
| 近似重复合并 | 未实现 |
| 硬字符预算（prompt 层） | 部分实现（`MAX_HOT_CONTEXT_CHARS=360`） |
| `use_count` / `last_used_at` 追踪 | 已实现 |

---

## 问题十二：自适应感知频率未实现

### 设计文档

`feature-closed-loop-fix-design.md` Section 3.4

### 设计要求

- 用户频繁切换窗口 → 缩短轮询间隔
- 用户静止 → 延长轮询间隔
- 新窗口切换时立即触发，不等轮询

### 实际状态

`main_loop.rs` 使用固定 `poll_interval`，无自适应逻辑。

---

## 问题十三：模型连续失败无降级策略

### 设计文档

`feature-closed-loop-fix-design.md` Section 3.5

### 设计要求

- 连续 N 次 `MODEL_ERROR` → 自动切换轻量模型或延长超时
- 模型恢复后自动切回原配置

### 实际状态

只有 404 fallback（发现第一个可用模型）。无连续错误计数，无系统性降级。

---

## 问题十四：Session 反馈机制不完整

### 设计文档

`product-gap-verification-and-design.md` Section 2

### 设计要求

- Session episode 上有 "有用/没用" 按钮
- "转为评估样本" 按钮
- "转为记忆候选" 按钮

### 实际状态

只有 executor memory suggestion 的 接受/忽略。Session episode 本身没有反馈控件。

---

## 问题十五：三个热上下文文件职责重叠

### 问题

| 文件 | 来源 | 用途 |
|------|------|------|
| `human_context.md` | 用户/consolidation 手动维护 | 热稳定上下文（路径错误，从未生效） |
| `run_guide.json` | `run_guide.rs` 结构化 | 当前目标、中断偏好 |
| `compact_run_guide.md` | 压缩流程生成 | 压缩后的 run_guide |

三个文件服务重叠目的，没有清晰的所有权。设计说 `human_context.md` 应被 consolidation 管理的 compact guide 替代，但三个文件同时存在。

---

## 问题十六：评估回放机制未实现

### 设计文档

`flywheel-design.md` Section 17.12

### 设计要求

- 回放历史事件窗口，有记忆 vs 无记忆对比 popup 质量
- 包含负面案例（预期沉默）
- 包含隐私案例（consolidation 应 abstain）

### 实际状态

`evaluation.rs` 有 `EvalCase` 和样本捕获，但没有回放对比机制。

---

## 问题十七：Self-Iteration 只有手动触发

### 设计文档

`product-gap-verification-and-design.md` Section 3

### 设计要求

- `SelfIterationProposal` 结构体
- 证据触发：失败评估、重复恢复、负面反馈达到阈值时自动触发

### 实际状态

`self_iteration.rs` 只有 `create_self_iteration_session(user_goal)` 手动调用。无自动触发。

---

## 总结：设计意图 vs 实际状态

### 严重（阻塞核心飞轮）

| 设计意图 | 实际状态 |
|---------|---------|
| human_context.md 注入每次 prompt | 路径错位，从未生效 |
| 向量认知循环（CognitionLoop） | 完全未实现，运行时 embedding 零条 |
| 记忆生命周期完整（Draft/Active/Superseded/Rejected/Expired/Archived） | 只有 Active 和 Superseded |
| 遗忘/衰减/去重机制 | 未实现，记忆无限膨胀 |

### 高

| 设计意图 | 实际状态 |
|---------|---------|
| prompt 信息有来源标签 | 所有信息混合，模型无法区分 |
| 模型连续失败自动降级 | 只有 404 fallback |
| 评估回放（有记忆 vs 无记忆对比） | 未实现 |
| Session episode 反馈控件 | 只有 executor suggestion 的接受/忽略 |

### 中等

| 设计意图 | 实际状态 |
|---------|---------|
| 记忆召回有智能策略 | 纯机械管道，无自适应 |
| 模型输出自由自然语言 | 四字段强制约束，三层独立执行 |
| Post-executor consolidation (Stage 4) | 未实现 |
| 自适应感知频率 | 固定轮询间隔 |
| Self-Iteration 自动触发 | 只有手动 |
| 三个热上下文文件职责清晰 | 三个文件重叠 |

### 低 / 配置问题

| 设计意图 | 实际状态 |
|---------|---------|
| 通知为右下角 toast | 默认居中模态对话框 |
| Cloud/executor consolidation (Stage 7) | 未实现（远期） |
| 内部错误不进入模型上下文 | 可能通过 action_log_tail 泄漏 |

### 已修复

| 设计意图 | 实际状态 |
|---------|---------|
| 模型调用超时合理 | 已修复（45s→120s） |
| Executor suggestion channel | 已实现，无偏差 |

---

## 后续行动

### 立即修复（配置/路径问题）

1. 修复 human_context.md 路径（统一为 `%LOCALAPPDATA%\cozmio\human_context.md`）
2. 将 `request_use_native_dialog` 默认改为 `false`
3. 给记忆召回加失败日志（`.ok()` → 带日志的错误处理）

### Prompt 层修复（影响模型行为质量）

4. 给 prompt 加 `【当前屏幕】`/`【历史记忆】` 来源标签
5. 去掉四字段强制渲染，让模型自由输出
6. 确认并修复内部错误泄漏问题

### 功能补全

7. 设计聊天页面（验证记忆功能）
8. 解决运行时 embedding 零条问题（RP-LIVE1）
9. 考虑实现 Post-executor consolidation（Stage 4）

### 架构级（需要新设计文档）

10. 三个热上下文文件职责统一（human_context.md / run_guide.json / compact_run_guide.md）
11. 向量认知循环 vs 当前碎片化召回的整合路径
12. 记忆生命周期补全（Draft/Rejected/Expired/Archived）
13. 遗忘/衰减机制
