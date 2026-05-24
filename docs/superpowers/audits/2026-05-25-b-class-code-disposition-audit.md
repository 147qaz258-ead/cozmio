# B 类代码功能审计

Date: 2026-05-25
Auditor: context-gatherer subagent

---

## 审计原则

主线方向 6 条原则（用于判断 K/M/A/N）：

1. **环境就是本体**：屏幕 + fact_stream + screen_memory 是信息来源，不是用户输入
2. **模型主动触发**：模型主动判断，不是用户主动配置/点击
3. **工具越少越好**：给模型的工具 ≤ 7 个，不过度暴露接口
4. **不代码做语义判断**：`is_oscillating` / `task_stage` / `user_intent` = 违规；代码只传可验证事实
5. **记忆 = 6 类 md 文件**：不是向量数据库；memory_curator 管理 lessons/procedures/contacts/projects/references/dailies
6. **状态连续性靠 trace + memory**：不靠外部 graph / workflow / state machine

---

## 模块分诊表

| 模块 | 行数 | 分类 | 功能说明 | 理由 |
|---|---|---|---|---|
| `autonomy.rs` | 203 | A | 定义 AutonomyMode（ObserveOnly/ConfirmDispatch/AutoDispatchLowRisk）和 AutonomyBudget（max_minutes/max_tool_calls 等预算跟踪）——用于控制决策触发层的自主程度 | 功能本身有价值（agent 执行预算管理），但整个「显式 popup + 用户确认 + executor 派发」流程是上一代产品形态，当前主线还没有激活决策触发层；先归档而不是删 |
| `decision_queue.rs` | 394 | A | 维护一个持久化 JSONL 决策队列，存储需要用户确认的决策点（dispatch_confirmation/budget_exhaustion/memory_activation 等），提供 pending/resolved/dismissed 状态机 | 决策队列是「用户主动确认」流程的核心枢纽，符合旧的 popup-dispatch 形态；在决策触发层激活之前无法使用；先归档 |
| `shadow_mode.rs` | 807 | A | 影子模式提案系统：隐式记录 agent 提案（不打扰用户），支持 accepted/rejected/converted 反馈，还集成 BehaviorEvalResult 进行提案质量评估；与 self_iteration 协同 | 「影子提案 + 用户事后反馈」机制是决策触发层的重要组件，功能方向正确（可用来训练/评估模型），但当前优先级是推理记忆层，不是决策触发层；归档保留 |
| `executor.rs` | 243 | A | Executor 核心路由器：接收 ModelOutput，根据 InterventionMode（Continue/Abstain）路由到 handle_continue/handle_abstain，记录 FactualActionRecord；`#[cfg(test)]` 保护 | 整个「模型判断 → executor 路由 → 用户通知 → 执行」派发流程是上一代形态；代码已被 `#[cfg(test)]` 包裹（生产不编译），属于显式停用；归档即可 |
| `executor_adapter.rs` | 903 | A | 定义 ExecutorSession / ExecutorEvent / ExecutorAdapterInfo 等执行器适配层数据结构，包含 ExecutorConnectionStatus 枚举和允许的事件类型白名单 | 执行器适配层是连接 relay/claude-code 执行器的桥梁，功能有价值但整体依赖「多执行器派发」架构（未来阶段），当前推理记忆层优先；归档 |
| `executor_session_registry.rs` | 273 | A | 运行时 in-memory 注册表，跟踪已派发的 ExecutorSession，提供 record/update/list/get_detail API，并能生成 recent_executor_summary | 依附于执行器派发流程，是 executor_adapter 的运行时伴侣；当前主线未激活此路径；归档 |
| `executor_suggestion_commands.rs` | 98 | A | Tauri IPC 命令：list/accept/ignore ExecutorMemorySuggestion（从执行器输出中捕获的记忆建议），accept 时写入 AgentMemory DB | 执行器输出 → 记忆建议 → 用户接受 的流程是上一代产品形态（用户主动确认）；而且依赖执行器输出；归档 |
| `experience_recorder.rs` | 739 | M | 将 ExperienceEventInput 写入 cozmio.db 的 experience_sources 表，带 forbidden_semantic_labels 检查；与 memory_consolidation 共享同一 DB | 功能意图是「记录可验证的事实事件」，这与主线的「fact → memory」飞轮方向一致；但实现是写旧的 cozmio.db experience_sources 表，不是新的 6 类 md 体系；需要评估是否迁移到 memory_curator 输入管道或直接接 fact_stream |
| `self_iteration.rs` | 693 | A | ProjectProfile + FactSource 系统：读取项目 .cozmio/project.toml，收集文件/git 事实，组装 PendingSessionProposal，送给 shadow_mode；是「agent 主动迭代自身」的机制 | 功能方向上符合「模型主动」原则，但实现绑定了 popup/proposal/shadow_mode 流程（旧形态）；当前推理记忆层优先，决策触发层未激活；归档 |
| `scene_packet.rs` | 272 | K | ScenePacket：只包含可验证事实（timestamp/window_title/process_name/cwd/recent_event_summaries），内嵌 FORBIDDEN_FIELD_NAMES 检查，提供 to_prompt_lines() 供 prompt 注入 | 是事实数据载体，严格遵守语义边界原则（doc comment 明确禁止 intent/stuck 等字段），是 fact → prompt 通道的核心数据结构；与主线完全一致，应保留整合 |
| `run_guide.rs` | 258 | K | RunGuide（current_goal + interruption_preference）持久化为 JSON，提供 load/save/format_run_guide_channel；作为稳定的用户意图声明渠道 | RunGuide 是用户唯一「合法的语义输入」通道（GoalDeclaration.body 是用户手动写的字符串，不是代码推断），符合语义边界原则；prompt_context/builder.rs 正在引用它；应保留 |
| `resonance.rs` | 312 | M | 混合向量+文本召回：query_resonance() 接收事实查询文本，返回 ResonanceHit（body + score），不做语义解释；基于 cozmio_memory 的 HybridRecallBatch | 意图与 recall_agent 的记忆召回工具高度重叠；recall_agent 应该直接调用类似能力；需要判断 resonance.rs 是否被 recall_agent 复用，否则迁移/合并到 recall_agent 工具层 |
| `trace_ledger.rs` | 377 | K | 轻量级 JSONL 追踪日志：append_factual_event() 写 TraceEvent（无语义标签），提供 list/query 接口；MAX_TRACE_EVENTS = 500 循环缓冲 | 事实追踪基础设施，是 recall_agent + memory_curator 状态连续性的重要组件；recall_agent 的 trace 日志依赖此机制；应保留 |
| `ledger.rs` | 1297 | K | 完整事件账本：LedgerEvent（JSONL canonical + SQLite index）+ ContentRef + LedgerProjection + ContentStoreWriter + LedgerManager；是系统级事件溯源基础设施 | 通用基础设施，transcript_import/distill_commands/claude_code_observer 等多个模块依赖；是 trace + memory 连续性的底层存储；应保留 |
| `context_admission.rs` | 165 | A | 上下文入场管道：候选池 → Evidence Card（最多3张）→ Model Input Packet；基于软分（recency/score）做预算式筛选，生成 ContextAdmissionLineage | 功能是给「老 popup 流程」的模型输入做上下文筛选；prompt_context/ 目录中有更现代的实现；功能可能部分重叠；先归档，等 prompt_context 模块整合后评估 |
| `context_compiler.rs` | 132 | A | compile_observer_context()：把 current_screen + task_context + long_term_memory + recall_memory 拼装为 CompiledContextPacket；依赖 TaskContextPromptPacket | 是 old observer 架构（popup context + task_context_protocol）的 prompt 组装层；recall_agent 有独立的 context 构建逻辑；功能有重叠；归档，让 prompt_context/builder.rs 统一负责 |
| `memory_layers.rs` | 22 | K | 定义 4 个 memory layer 常量（episode/reflection/procedure/hot_context_proposal）和 is_runtime_recall_admissible_layer() 等判断函数 | 极小的配置/常量模块，但被 memory_consolidation/recall_agent 引用；是记忆层架构的枚举定义；应保留整合 |
| `memory_protocol.rs` | 790 | M | 定义 MemoryProtocolPhase（Synthesis/Compaction/SelfIteration）+ ProtocolStatusRecord + CheckpointRecord；管理 human_context.md / compaction 目录结构 | 意图是「记忆协议状态管理」，与 memory_curator 的 6 类 md 飞轮方向重叠；human_context.md 概念需要与新的 memory_curator md 结构对齐；需要评估哪些部分迁移到 memory_curator |
| `memory_compaction.rs` | 1415 | M | 记忆压实系统：CompactionSourceRef + MemoryCompactionRun 状态机，将大量 experience_sources + memory records 通过模型压实为更精炼的记忆；带 cooldown + in_progress 保护 | 功能意图与 memory_curator 的 Sleep-Dream 飞轮高度重叠（都是从原始事实 → 压缩记忆）；实现基于旧的 cozmio.db 而非新的 6 类 md 文件；需要迁移/合并到 memory_curator 飞轮 |
| `daily_dream.rs` | 474 | M | DailyDreamPacket：每日汇总 executor sessions + feedback + experience facts，生成 DailyDreamArtifact（pending_review → rejected/accepted 生命周期）；是一种离线记忆合成 | 功能是「每日记忆合成」，和 memory_curator 的 Sleep-Dream 飞轮同一类型；但实现是独立的 daily_dream 目录 + 生命周期，不是 6 类 md 文件；应迁移/合并 |
| `daily_dream_commands.rs` | 153 | M | Tauri IPC 层：list/accept/reject daily dream artifacts；accept 时写入 AgentMemory DB | 是 daily_dream.rs 的 UI 命令层，随 daily_dream.rs 一起迁移 |
| `session_episode.rs` | 333 | K | 从 ExecutorSession + ExecutorEvents 构建 SessionEpisode（factual summary：tool_calls 次数、error events 等）；纯数据聚合，无语义推断 | 纯事实摘要生成，符合语义边界原则（只计数/引用可验证事实）；是 executor 会话完成后写入 trace/memory 的数据结构；可作为 claude_code_observer → memory 管道的一部分保留 |
| `task_context_protocol.rs` | 604 | A | TaskContextPaths（brief/amendments/materials/decisions/open_questions 文件树）+ TaskProposalRecord（pending/accepted/rejected 状态机）；是显式任务上下文管理协议 | 显式「任务卡」管理是用户主动配置模式（旧形态）；与 memory_curator 6 类 md 的方向不同（curator 是模型驱动而非任务卡驱动）；先归档 |
| `task_proposal_commands.rs` | 438 | A | Tauri IPC：create/list/accept/edit_accept/reject task_proposal；依赖 task_context_protocol 的文件树 | task_proposal 是显式任务决策流程（用户主动 accept/reject），是旧形态；随 task_context_protocol 一起归档 |
| `built_in_source_adapter.rs` | 528 | K | import_file_path/transcript/link/command_output/app_log 到 memory DB；是「人工导入事实」的 Tauri 命令集合 | 功能是把外部事实（文件、URL、命令输出）写入记忆，是信息获取层的扩展；recall_agent 的 tools 需要这种能力；应保留整合到 agent_query_api 或 recall_agent 工具 |
| `screenpipe_adapter.rs` | 630 | K | 从 Screenpipe HTTP API 拉取 OCR/audio 数据写入 memory DB；带 health check + 限流（MAX 50条） | 外部屏幕事实导入适配器，是信息获取层的一部分（补充 screen_memory 本地方案）；功能方向正确；应保留，但可能需要对齐到新的 fact_stream/screen_memory 数据模型 |
| `mini_window.rs` | 34 | K | 创建 186×112 无边框浮动 always-on-top 小窗口（mini.html），定位到屏幕右下角 | 通用 UI 基础设施；是 agent 状态展示的入口层组件（未来「恢复现场卡片」所需）；应保留 |
| `popup_tool.rs` | 116 | A | 解析模型输出中的 `<cozmio_tool_call>` XML 标签，提取 request_user_attention 工具调用的 message 字段 | 老的「模型输出 XML tool call → popup」协议，是旧产品形态（显式 popup + 用户主动）；当前 recall_agent 使用标准 JSON 工具调用格式，不用 XML 标签；先归档 |
| `toast_verification.rs` | 224 | N | 仅用于技术验证 Windows Toast action button 的测试代码；doc comment 明确写「ONLY for technical verification - does NOT connect to real task flow」；包含硬编码中文 Toast 文本 | 自我声明的纯验证代码，不连接任何真实流程；功能已验证完毕（Windows Toast 机制已知可用）；可删 |
| `recovery.rs` | 747 | A | 会话失败分类（ContextInsufficient/PermissionBlocked/TestsFailed 等10种 FailureType）+ RecoveryAction 路由 + JSONL 持久化；是 executor 会话失败后的恢复状态机 | Recovery 是 executor 派发流程的异常处理层，功能有价值（失败分类 + 建议恢复路径），但依附于多执行器派发架构（未来阶段）；先归档，等决策触发层激活再评估 |
| `transcript_import.rs` | 266 | K | 导入 claude code transcript JSONL 文件到 LedgerManager；批量处理文件路径或目录；转为 LedgerEvent 写入 ledger | 是 claude_code_observer 的批量历史导入通道，将 Claude Code 会话历史变成可被 recall/curate 的事实；是信息获取层基础设施；应保留 |
| `claude_code_observer/` | 2311 | K | 监听 Claude Code 的 hook 事件（PreToolUse/PostToolUse/Stop 等），持久化 ClaudeCodeHookEvent，自动关联 trace_id；提供 import_transcript + install_hooks API | 是「Claude Code 作为执行器」的核心观察管道，将外部 agent 行为转为 cozmio 事实流；与 memory_curator 飞轮直接对接（session_ended → 触发 consolidation）；应保留 |
| `distill_commands/` | 1980 | M | 外部「蒸馏后端」适配器：查询 ledger trace events → 构建 DistillationMaterial（纯事实）→ 调外部 backend → 返回 DistillationArtifact → 写 MemoryCandidate | 功能意图是「trace → memory」，与 memory_curator 的 consumption 飞轮方向一致；但实现是外部 backend 进程（独立命令），而非 memory_curator 内置飞轮；需要评估是否替换/合并为 curator 的触发路径 |
| `memory_consolidation/` | 2574 | M | 记忆 consolidation 主体：ConsolidationPacket 构建、模型调用、MemoryOperation（create/supersede/abstain）应用、SQLite DB 管理；是旧版的「push-based consolidation」实现 | 功能与 memory_curator 的 Sleep-Dream 飞轮强重叠（都是「事实 → 模型 → 记忆写入」），但 memory_curator 是新的 6-class md 文件体系，memory_consolidation 是旧的 cozmio.db 体系；是迁移的核心目标 |
| `prompt_context/` | 1645 | A | build_popup_context：汇总 action log tail + hot stable context + run_guide + resonance recall → 组装 prompt 字符串供 popup 判断使用；内部包含 admission/builder/formatters/trace | 整个 popup_context 流是为旧的「截图 → 模型判断 → popup/toast」流程服务的；recall_agent 有独立的 context 组装逻辑（不需要这个 popup context builder）；先归档 |
| `evaluation/` | 1640 | K | Eval 框架：EvaluationSample 采集、EvalCase（含 forbidden_behavior 检查）、EvalRunner（语义边界扫描 + runtime 判断）、FeedbackStore、ResultStore | 是对 recall_agent/memory_curator 主线质量的评估基础设施；EvalRunner 已包含 FORBIDDEN_SEMANTIC_LABELS 检查，是 CI 质量门；应保留整合 |

---

## K 类（保留整合）

| 模块 | 与主线配合方式 |
|---|---|
| `scene_packet.rs` | 作为 fact → prompt 的标准事实数据载体，整合到 main_loop 或 recall_agent 工具调用入口 |
| `run_guide.rs` | 用户唯一合法语义输入渠道，作为 recall_agent system prompt 或 memory_curator 触发条件的补充输入 |
| `trace_ledger.rs` | recall_agent trace 追踪 + memory_curator 触发依据；保持现有 API，作为全局事实追踪基础设施 |
| `ledger.rs` | 系统级事件溯源基础设施；claude_code_observer / distill_commands / transcript_import 的底层存储；保留 |
| `memory_layers.rs` | memory_curator 6-class md 的 layer 枚举定义基础；recall_agent 检索过滤依据；极小代价保留 |
| `session_episode.rs` | claude_code_observer 会话结束后的事实摘要构建器，写入 trace → 供 memory_curator 消费 |
| `built_in_source_adapter.rs` | 人工事实导入工具（文件/URL/命令输出），整合为 recall_agent 的工具之一或 agent_query_api 端点 |
| `screenpipe_adapter.rs` | 外部屏幕事实导入适配器，是 screen_memory 本地方案的外部补充；对齐到 fact_stream 数据模型后保留 |
| `mini_window.rs` | 入口层 UI 基础设施（浮动状态窗口），将来用于展示 recall_agent 状态或恢复现场卡片 |
| `transcript_import.rs` | Claude Code 历史会话批量导入 → ledger，是信息获取层的历史数据通道 |
| `claude_code_observer/` | 核心观察管道：Claude Code hook → trace → consolidation trigger；与 memory_curator 飞轮直接对接 |
| `evaluation/` | 主线质量评估框架：EvalRunner 语义边界扫描 + recall/curator 行为 eval case；作为 CI 质量门保留 |

**K 类合计：12 个模块，约 11,669 行**

---

## M 类（重构迁移）

| 模块 | 应迁移到 |
|---|---|
| `experience_recorder.rs` | 评估是否将 experience_sources 事件迁移到 memory_curator 的 consumption.jsonl 输入管道，或保留为 fact_stream 的事件写入后端 |
| `resonance.rs` | 迁移/合并到 recall_agent 的记忆召回工具（`grep_memory` / `search_memory`），避免两套向量召回实现 |
| `memory_protocol.rs` | 将 MemoryProtocolPhase 状态管理迁移到 memory_curator；human_context.md 概念映射到 curator 的 references.md 或 procedures.md |
| `memory_compaction.rs` | 合并到 memory_curator 的 Sleep-Dream 飞轮（compaction 逻辑 → curator 的 consolidation 触发器），废弃旧 cozmio.db 路径 |
| `daily_dream.rs` | 合并到 memory_curator 的 Dream 阶段（每日汇总 = curator 一次完整 dream 轮次），统一生命周期管理 |
| `daily_dream_commands.rs` | 随 daily_dream.rs 一起迁移；UI 命令层改为调用 memory_curator 的 dream 结果查询 |
| `distill_commands/` | 评估是否将「外部蒸馏 backend」替换为 memory_curator 的模型调用路径，或作为 curator 的可插拔 backend |
| `memory_consolidation/` | **核心迁移目标**：将 ConsolidationPacket 逻辑 + apply_memory_operation 迁移到 memory_curator 的 6-class md 写入机制；废弃 cozmio.db 体系 |

**M 类合计：8 个模块，约 11,766 行**

---

## A 类（归档）

| 模块 | 归档原因 |
|---|---|
| `autonomy.rs` | 决策触发层预算管理，依赖「popup + executor 派发」流程（未来阶段），当前不可用 |
| `decision_queue.rs` | 用户确认决策队列，是旧的「显式决策点」形态；决策触发层未激活 |
| `shadow_mode.rs` | 影子提案 + 用户反馈，是「模型观察 → 用户后确认」的旧流程；推理记忆层优先 |
| `executor.rs` | 模型输出路由器，已被 `#[cfg(test)]` 停用；整体 executor dispatch 流程待未来重设计 |
| `executor_adapter.rs` | 执行器适配层数据结构，依赖多执行器派发架构（未来阶段） |
| `executor_session_registry.rs` | 执行器会话运行时注册表，依附于 executor 派发流程 |
| `executor_suggestion_commands.rs` | 执行器记忆建议的用户确认 IPC，是旧的「用户主动接受记忆」流程 |
| `self_iteration.rs` | ProjectProfile + FactSource 收集，绑定了 shadow_mode/proposal 旧流程 |
| `context_admission.rs` | popup 上下文筛选管道，被 prompt_context/ 替代；决策触发层激活前无用 |
| `context_compiler.rs` | 旧 popup context 组装器，与 prompt_context/builder.rs 功能重叠 |
| `task_context_protocol.rs` | 显式任务卡协议（brief/amendments/materials 文件树），是用户主动配置模式 |
| `task_proposal_commands.rs` | 显式任务提案 IPC（用户 accept/reject），随 task_context_protocol 一起归档 |
| `popup_tool.rs` | 老的 XML `<cozmio_tool_call>` 解析器，协议已弃用 |
| `recovery.rs` | executor 失败恢复状态机，依附于多执行器派发架构（未来阶段）；代码有价值但不可用 |
| `prompt_context/` | 整套 popup context 构建流程（admission + builder + formatters），为旧 popup 服务 |

**A 类合计：15 个模块，约 8,218 行**

---

## N 类（删除）

| 模块 | 删除原因 |
|---|---|
| `toast_verification.rs` | doc comment 自我声明「ONLY for technical verification - does NOT connect to real task flow」；Windows Toast 机制已验证完毕；无任何生产逻辑 |

**N 类合计：1 个模块，224 行**

---

## 总结

| 分类 | 模块数 | 估计行数 |
|---|---|---|
| **K（保留整合）** | 12 | ~11,669 |
| **M（重构迁移）** | 8 | ~11,766 |
| **A（归档）** | 15 | ~8,218 |
| **N（删除）** | 1 | ~224 |
| **合计** | 36 | ~31,877 |

> 注：行数包含子目录模块（claude_code_observer/2311、distill_commands/1980、memory_consolidation/2574、prompt_context/1645、evaluation/1640）

### 建议下一步行动

**立即（当前 Sprint）**：
1. 删除 `toast_verification.rs`（N 类，零风险）
2. 将 `memory_consolidation/` 整体标记为「待迁移」，确认 memory_curator 覆盖后再删除旧 cozmio.db 路径
3. 确认 `resonance.rs` 是否被 recall_agent 调用；若未被调用，迁移其核心召回逻辑到 recall_agent 工具层

**中期（决策触发层激活前）**：
4. 将 A 类 15 个模块移入 `src-tauri/src/archive/` 子目录，保留代码但不参与主构建（`#[cfg(feature = "legacy")]` 保护）
5. 评估 `experience_recorder.rs` 的 experience_sources 是否可直接作为 memory_curator 飞轮的输入源（如是，则升级为 K）
6. 将 `daily_dream.rs` + `memory_compaction.rs` 的核心逻辑 merge 进 memory_curator dream 阶段

**长期（决策触发层激活时）**：
7. 从 A 类模块中取回 `autonomy.rs`、`decision_queue.rs`、`shadow_mode.rs`、`recovery.rs`，重设计并对接真实的 recall_agent 推理结果（而非旧的单次 model_client 输出）
