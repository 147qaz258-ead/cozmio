# B 类代码最终处置报告

Date: 2026-05-25
Source audit: 2026-05-25-b-class-code-disposition-audit.md
Method: 深度读 36 个模块代码 + 按主线方向直接判断
Build entry: `cozmio/src-tauri/src/main.rs`（mod 列表是真相）

---

## 关键发现（一页摘要）

读完 36 个模块的真实代码 + 引用关系后，最大的发现是**审计有 9 处分类错了**——其中 4 个文件是**根本没在 main.rs mod 列表里的孤儿**（编译时根本不参与构建，是事实上的死代码）。

### 总量
- **总计 ~36,500 行**（按当前 wc -l 重新统计，比审计估算多约 4,600 行）
- **DELETE-NOW（立刻删）**：9 模块 / 约 6,400 行
- **ARCHIVE（移到 src/archive/，cfg 守卫）**：14 模块 / 约 9,950 行
- **MERGE-INTO（迁主线模块）**：3 模块 / 约 1,800 行（核心逻辑迁出后原文件 ARCHIVE）
- **REWRITE（保留模块名，瘦身重写）**：1 模块 / 2,831 行 → 约 200 行
- **KEEP-AS-IS**：6 模块 / 约 5,500 行
- **DELETE-AFTER-X（带前置条件的删除）**：3 模块 / 约 1,000 行

### 9 处审计错判（详见第三节）
1. `scene_packet.rs`：审计 K → 实际 **DELETE-NOW**（生产 0 引用）
2. `ledger.rs`：审计 K → 实际 **ARCHIVE**（仅被 3 个 orphan 用，无主线调用）
3. `transcript_import.rs`：审计 K → 实际 **DELETE-NOW**（main.rs 未声明，孤儿）
4. `resonance.rs`：审计 M → 实际 **DELETE-NOW**（生产 0 引用，recall_agent 不用）
5. `distill_commands/`：审计 M → 实际 **DELETE-NOW**（main.rs 未声明，孤儿）
6. `executor.rs`：审计 A → 实际 **DELETE-NOW**（已 `#[cfg(test)]` 死代码，没有归档价值）
7. `executor_session_registry.rs`：审计 A → 实际 **DELETE-NOW**（孤儿 + 引用了 AppState 不存在的字段，连编译都过不了）
8. `context_admission.rs`：审计 A → 实际 **DELETE-NOW**（main.rs 未声明，孤儿）
9. `memory_consolidation/`：审计 M（"核心迁移目标"）→ 实际 **REWRITE**（split 成"cozmio.db 兼容 facade（保留）"+"consolidation 逻辑（archive）"两部分；生产里 7 个模块在调它的 `open_memory_db`，纯迁移会把那些一起拖进归档）

### 主线净化效果
- 主线（recall_agent + memory_curator + fact_stream + screen_memory + agent_query_api + model_call_coordinator）已经**完全不依赖**任何 audit 里的 36 个模块（确认：grep `recall_agent/` 和 `memory_curator/` 对 36 模块的引用为 0，仅 reactor 间接通过 `agent_query_api/server.rs` 路由到 `memory_curator::http_handlers`，那条线在主线内部）
- 完成本处置后 `src-tauri/src/` 顶层文件数从 50 个降到 ~17 个，瘦身约 65%

---

## 处置详表

| 模块 | 行数 | 旧分类 | 处置 | 目标 | 一句话理由 |
|---|---|---|---|---|---|
| `scene_packet.rs` | 299 | K | **DELETE-NOW** | — | 生产 0 引用（只有自身测试），main_loop 走 prompt_context 不走 ScenePacket |
| `run_guide.rs` | 286 | K | **KEEP-AS-IS** | 原位置 | 唯一合法的"用户写一句话告诉 agent 当前目标"通道，UI 直接通过 Tauri IPC 调 |
| `trace_ledger.rs` | 419 | K | **KEEP-AS-IS** | 原位置 | 8 个模块在用，schema 干净，主线 recall_agent 飞轮的事实层依据 |
| `ledger.rs` | 1509 | K | **ARCHIVE** | `archive/legacy_ledger/` | 主线零调用，仅被 3 个 orphan（distill/transcript/dashboard）用；与 trace_ledger 角色重叠 |
| `memory_layers.rs` | 27 | K | **MERGE-INTO** | `memory_consolidation/types.rs` 内联 | 27 行常量被 memory_consolidation/* 用，不需要独立文件 |
| `session_episode.rs` | 358 | K | **DELETE-AFTER-X** | X = daily_dream + executor_adapter archived | 仅 daily_dream 和 commands/session_commands 用，两者都 archive |
| `built_in_source_adapter.rs` | 568 | K | **DELETE-AFTER-X** | X = memory_consolidation facade 替换完 | 6 个 IPC 写 cozmio.db，路径过时；recall_agent 工具应替代 |
| `screenpipe_adapter.rs` | 680 | K | **ARCHIVE** | `archive/legacy_external_facts/` | 跟 fact_stream + screen_memory 角色重叠（外部事实导入），目前没人调，但跨机场景以后可能要 |
| `mini_window.rs` | 40 | K | **KEEP-AS-IS** | 原位置 | 40 行 Tauri 浮窗 bootstrap，不碍事 |
| `transcript_import.rs` | 301 | K | **DELETE-NOW** | — | main.rs **未** `mod transcript_import` → 是孤儿；唯一调用者也是孤儿（distill_commands） |
| `claude_code_observer/` | 2625 | K | **KEEP-AS-IS** | 原位置 | hook 事件 → trace_ledger，主线在用，符合"环境就是本体" |
| `evaluation/` | 1826 | K | **KEEP-AS-IS** | 原位置 | EvalRunner 自带 FORBIDDEN_SEMANTIC_LABELS 扫描，是项目第一硬约束的 CI 闸 |
| `experience_recorder.rs` | 792 | M | **MERGE-INTO** | trace_ledger 调用保留；cozmio.db 写入逻辑随 memory_consolidation archive | trace_ledger 部分干净，cozmio.db experience_sources 随 consolidation 走 |
| `resonance.rs` | 350 | M | **DELETE-NOW** | — | 生产 0 引用；recall_agent 直接调 memory_curator/grep_memory，不需要这层 |
| `memory_protocol.rs` | 869 | M | **ARCHIVE** | `archive/legacy_memory_v1/` | human_context.md 协议被 memory_curator 6-class md 完全取代 |
| `memory_compaction.rs` | 1528 | M | **ARCHIVE** | `archive/legacy_memory_v1/` | run_guide.md 压实路径被 memory_curator supersede 协议取代 |
| `daily_dream.rs` | 527 | M | **ARCHIVE** | `archive/legacy_memory_v1/` | 跟 memory_curator dream 周期重叠，写 cozmio.db 不是 6-class md |
| `daily_dream_commands.rs` | 173 | M | **ARCHIVE** | `archive/legacy_memory_v1/` | 跟 daily_dream 一起走 |
| `distill_commands/` | 2257 | M | **DELETE-NOW** | — | main.rs **未** `mod distill_commands` → 孤儿；外部 backend 路线已被放弃 |
| `memory_consolidation/` | 2831 | M | **REWRITE** | 拆成 `cozmio_db_facade.rs`（约 200 行，保留）+ archive 其余 | 7 个生产模块调它的 `open_memory_db`/`hot_context_path`，整体 archive 会断裂；分离 DB facade 可让其余 archive |
| `autonomy.rs` | 226 | A | **ARCHIVE** | `archive/legacy_decision_layer/` | popup 派发预算管理，依附旧形态 |
| `decision_queue.rs` | 441 | A | **ARCHIVE** | `archive/legacy_decision_layer/` | popup 用户确认队列 |
| `shadow_mode.rs` | 858 | A | **ARCHIVE** | `archive/legacy_decision_layer/` | 影子提案飞轮，依附 self_iteration 和 evaluation |
| `executor.rs` | 274 | A | **DELETE-NOW** | — | 已 `#[cfg(test)]` 整模块，无生产价值；归档徒增噪音 |
| `executor_adapter.rs` | 980 | A | **ARCHIVE** | `archive/legacy_executor_layer/` | Sessions UI 数据壳，未来主线不一定会用同样形态 |
| `executor_session_registry.rs` | 310 | A | **DELETE-NOW** | — | main.rs **未**声明 + 引用了 AppState 不存在的 `executor_sessions` 字段 → 编译都过不了的死代码 |
| `executor_suggestion_commands.rs` | 107 | A | **ARCHIVE** | `archive/legacy_executor_layer/` | 用户确认接受 executor 输出当记忆，跟 executor 一起 |
| `experience_recorder.rs` | 见上 M | A 关联 | — | — | (在 M 段处置) |
| `self_iteration.rs` | 772 | A | **ARCHIVE** | `archive/legacy_decision_layer/` | 用 memory_protocol + trace_ledger，跟 shadow_mode 联动 |
| `context_admission.rs` | 187 | A | **DELETE-NOW** | — | main.rs **未**声明 → 孤儿；prompt_context 内部已有 admission |
| `context_compiler.rs` | 148 | A | **ARCHIVE** | `archive/legacy_prompt_context/` | 仅被 prompt_context/builder 用，一起走 |
| `task_context_protocol.rs` | 653 | A | **ARCHIVE** | `archive/legacy_decision_layer/` | "任务卡 brief/amendments/decisions"是显式产品形态，跟主线"模型从事实合成"方向反 |
| `task_proposal_commands.rs` | 482 | A | **ARCHIVE** | `archive/legacy_decision_layer/` | 跟 task_context_protocol 一起 |
| `popup_tool.rs` | 139 | A | **DELETE-AFTER-X** | X = main_loop popup 分支移除 | 解析 `<cozmio_tool_call>` XML，recall_agent 走 JSON tool_calls 不需要 |
| `recovery.rs` | 821 | A | **ARCHIVE** | `archive/legacy_decision_layer/` | 失败分类 + 恢复动作状态机，依附 executor 派发流程 |
| `prompt_context/` | 1783 | A | **ARCHIVE** | `archive/legacy_prompt_context/` | popup 上下文组装，主线 recall_agent 自带 system prompt |
| `toast_verification.rs` | 255 | N | **DELETE-NOW** | — | 自我声明的纯验证模块，Windows AUMID 已验证；`send_result_toast` 由 `notification_manager` 替代 |

---

## 详细处置（按动作分组）

### A. DELETE-NOW（9 模块 / ~6,400 行）

#### 1. `scene_packet.rs` — 299 行
- **当前在做什么**：定义 `ScenePacket` 数据结构，纯事实事件载体，自带 `FORBIDDEN_FIELD_NAMES` 检查。
- **为什么删**：grep 全仓库 `ScenePacket | build_from_facts | to_prompt_lines | validate_scene_packet_output`，**生产代码引用为 0**（只有自身 #[cfg(test)] 测试用）。审计写"应保留整合到 main_loop 或 recall_agent 工具调用入口"，但 main_loop 已经走 `prompt_context::build_popup_context_debug`，recall_agent 走 system prompt，**两边都不需要 ScenePacket**。FORBIDDEN_FIELD_NAMES 校验在 `evaluation::runner::FORBIDDEN_SEMANTIC_LABELS` 已经独立实现。
- **删除时要清的引用点**：仅 `main.rs:45 mod scene_packet;`

#### 2. `transcript_import.rs` — 301 行
- **当前在做什么**：把 Claude Code transcript JSONL 文件批量写入 `LedgerManager`。
- **为什么删**：`main.rs` 的 mod 列表里**没有** `mod transcript_import;`——这文件根本没参与构建。grep `transcript_import::|crate::transcript_import` 命中 0 次。审计在 K 类列了它说"应保留整合"，是把 doc comment 当现实读了。
- **删除时要清的引用点**：仅文件本身。

#### 3. `resonance.rs` — 350 行
- **当前在做什么**：基于 `cozmio_memory::HybridRecallBatch` 包了一层"原文召回"——返回 `ResonanceHit { body, score, source_refs, layer }`。
- **为什么删**：grep `query_resonance | ResonanceHit`，**生产代码 0 引用**（只有自身测试）。recall_agent 的 `grep_memory` / `read_memory` 工具已经直接调 `memory_curator::http_handlers`，不需要再过一层 resonance。审计标 M 说"迁移到 recall_agent 工具层"——其实根本不用迁，删除即可。
- **删除时要清的引用点**：仅 `main.rs:42 mod resonance;`

#### 4. `distill_commands/` — 2,257 行（6 个文件）
- **当前在做什么**：定义"外部蒸馏 backend"接口，从 `LedgerManager` 拉 trace events → 调外部子进程 → 写 `MemoryCandidate`。
- **为什么删**：`main.rs` 的 mod 列表里**没有** `mod distill_commands;`——孤儿。grep `distill_commands::|crate::distill_commands` 命中 0 次。这是早期"用外部进程做记忆蒸馏"的研究分支，已被 memory_curator 内置 reactor 完全取代。审计标 M（"待替换"）是被文件名误导，实际 = 孤儿。
- **删除时要清的引用点**：整目录。

#### 5. `executor.rs` — 274 行
- **当前在做什么**：定义 `Executor` 路由器，根据 `InterventionMode::{Continue,Abstain}` 分派到 `handle_continue/handle_abstain`，记录 `FactualActionRecord`。
- **为什么删**：`main.rs:18` 已经 `#[cfg(test)] mod executor;`——生产二进制根本不编译它。审计标 A 说"归档保留以备未来重设计"，但归档也是噪音。`InterventionMode` 已经是项目第一硬约束的反例（"代码解析模型输出为 Continue/Abstain 枚举再路由行为"——AGENTS.md 明确禁止）。无论是否归档，这文件**未来都不会被复活**。直接删。
- **删除时要清的引用点**：`main.rs:17-18` 的 `#[cfg(test)] mod executor;`

#### 6. `executor_session_registry.rs` — 310 行
- **当前在做什么**：声称要在 AppState 里维护 `executor_sessions: RwLock<Vec<ExecutorSessionSummary>>`，提供 record / list / detail / recent_summary。
- **为什么删**：双重死代码。
  1. `main.rs` mod 列表**没有** `mod executor_session_registry;` → 孤儿
  2. 文件正文 `let mut sessions = state.executor_sessions.write().unwrap();`——但 `AppState` 里**没有 `executor_sessions` 字段**（已读 `commands/mod.rs:73-91`）。即便有人把 mod 加回 main.rs，这文件也**编译失败**。
  
  审计错认它是"executor_adapter 的运行时伴侣"，归档保留——其实它从来没运行过，是失联的设计稿。
- **删除时要清的引用点**：仅文件本身。

#### 7. `context_admission.rs` — 187 行
- **当前在做什么**：候选池 → 软分排序 → 取 top 3 → `ContextAdmissionLineage`。
- **为什么删**：`main.rs` mod 列表**没有** `mod context_admission;` → 孤儿。`prompt_context/admission.rs` 是真正在用的 admission（不一样的 admission，只是同名）。审计错把这个孤儿当成了 prompt_context 的等价品。
- **删除时要清的引用点**：仅文件本身。同时 `types.rs` 里的 `ContextAdmissionLineage` 和 `EvidenceCard` 也仅本文件 + 类型定义引用，可以一起清。

#### 8. `toast_verification.rs` — 255 行
- **当前在做什么**：Windows Toast AUMID 验证 harness（`send_verification_toast`），外加一个 0 调用的 `send_result_toast` helper。
- **为什么删**：自身 doc comment 明确写"ONLY for technical verification - does NOT connect to real task flow"。Windows Toast 机制已验证完毕（`notification_manager::send_result_notification` 在 `relay_bridge.rs:457` 和 `main_loop.rs` 已生产调用，证明机制可用）。Tauri IPC `send_verification_toast` / `get_verification_result` / `reset_verification` 在 main.rs invoke_handler 里注册了，但 UI 层不再使用——纯历史包袱。
- **删除时要清的引用点**：
  - `main.rs:52 mod toast_verification;`
  - `main.rs:205,300-302` 三个 IPC 注册
  - `commands/mod.rs:1099-1151` 三个 IPC 包装函数
  - `commands/toast_commands.rs` 整文件（已是空委托）

#### 9. `memory_layers.rs` 的 27 行常量 — MERGE 不删
将这 6 个常量 + 4 个 helper fn **inline 进 `memory_consolidation/types.rs`**（见 D 段 REWRITE memory_consolidation）。删除独立文件，保留语义。

---

### B. ARCHIVE（14 模块 / ~9,950 行）

物理移到 `src-tauri/src/archive/<group>/`，用 `#[cfg(feature = "legacy")]` 守卫，默认 feature 不开。`Cargo.toml` 加 `[features] legacy = []`。

#### B1. `archive/legacy_decision_layer/` — 决策触发层旧形态
| 模块 | 行数 | 归档原因 | 与主线的隔离边界 |
|---|---|---|---|
| `autonomy.rs` | 226 | popup 派发预算管理，依附 main_loop 旧形态 | main_loop popup 分支同步 archive 之前不能删 |
| `decision_queue.rs` | 441 | 显式决策点 JSONL 队列 | 仅被 main_loop 和 recovery 调，archive 同组无外部依赖 |
| `shadow_mode.rs` | 858 | 影子提案 + 行为评估 | 用 `evaluation::EvalCase` —— evaluation 保留即可 |
| `self_iteration.rs` | 772 | ProjectProfile + FactSource 收集 | 用 memory_protocol（同 archive）+ trace_ledger（保留） |
| `recovery.rs` | 821 | 会话失败分类 + 恢复路由 | 用 decision_queue（同 archive） |
| `task_context_protocol.rs` | 653 | "任务卡 brief/amendments" 显式协议 | 跟主线"模型自合成"方向反 |
| `task_proposal_commands.rs` | 482 | task 提案 IPC | 仅依赖 task_context_protocol（同 archive） |

合计 **4,253 行**

#### B2. `archive/legacy_executor_layer/` — 执行器派发旧形态
| 模块 | 行数 | 归档原因 |
|---|---|---|
| `executor_adapter.rs` | 980 | Sessions UI 数据壳 |
| `executor_suggestion_commands.rs` | 107 | 用户确认 executor 记忆建议 IPC |

合计 **1,087 行**。归档时同步把 `commands/session_commands.rs` 里 `ExecutorSessionDetail` 字段改 `Option`，让 UI 在 `legacy` feature off 时降级显示。

#### B3. `archive/legacy_memory_v1/` — 老的 cozmio.db 记忆体系（非 facade 部分）
| 模块 | 行数 | 归档原因 |
|---|---|---|
| `memory_protocol.rs` | 869 | human_context.md 协议被 6-class md 取代 |
| `memory_compaction.rs` | 1,528 | run_guide.md 压实被 supersede 取代 |
| `daily_dream.rs` | 527 | 跟 memory_curator dream 周期重叠 |
| `daily_dream_commands.rs` | 173 | daily_dream 的 IPC 层 |

合计 **3,097 行**。归档前要先做 D 段的 memory_consolidation REWRITE（split DB facade）。

#### B4. `archive/legacy_prompt_context/` — popup 上下文组装
| 模块 | 行数 | 归档原因 |
|---|---|---|
| `context_compiler.rs` | 148 | 仅被 prompt_context/builder 调 |
| `prompt_context/` | 1,783 | popup 流程的上下文组装，main_loop 用，recall_agent 不用 |

合计 **1,931 行**

#### B5. `archive/legacy_external_facts/`
| 模块 | 行数 | 归档原因 |
|---|---|---|
| `screenpipe_adapter.rs` | 680 | 跟 fact_stream + screen_memory 角色重叠，跨机场景以后可能要 |

合计 **680 行**

#### B6. `archive/legacy_ledger/`
| 模块 | 行数 | 归档原因 |
|---|---|---|
| `ledger.rs` | 1,509 | 主线零调用；与 trace_ledger 角色重叠 |

合计 **1,509 行**。`AppState::ledger_manager` 字段同时移除，`commands/mod.rs` 里 AppState::new 不再初始化 ledger 目录。

---

### C. MERGE-INTO（核心逻辑迁主线，原文件随之 archive 或 delete）

#### C1. `experience_recorder.rs` — 792 行 → 拆成两半
- **保留迁移**（约 200 行）：所有 `crate::trace_ledger::append_factual_event(...)` 调用——这些是干净的事实日志。建议**直接 inline 到调用方**（main_loop / shadow_mode / recovery / self_iteration），不再独立模块。
- **archive**（约 590 行）：`record_experience_with_store` / `record_memory_feedback_with_store` / `record_session_feedback_memory_candidate_with_store`——写 cozmio.db `experience_sources` 表的部分。这些跟 memory_consolidation 一起 archive 进 `archive/legacy_memory_v1/`。

#### C2. `memory_layers.rs` — 27 行 → inline
全部 6 个常量 + 4 个 helper 移到 `memory_consolidation/types.rs` 内（在 REWRITE 步骤同步做）。

#### C3. `session_episode.rs` — DELETE-AFTER-X
- 当前 `commands/session_commands.rs::ExecutorSessionDetail.session_episode` 字段使用它
- 当前 `daily_dream.rs:298` 使用它
- 两个调用方都 archive 之后，session_episode 自然 0 引用 → DELETE。

---

### D. REWRITE（保留模块名，瘦身）

#### D1. `memory_consolidation/` — 2,831 行 → ~200 行
**为什么不能整体 archive**：grep `memory_consolidation::open_memory_db` 命中 7 个生产文件（`experience_recorder` / `built_in_source_adapter` / `screenpipe_adapter` / `daily_dream` / `chat_commands` / `commands/state_commands` / `memory_compaction` / `prompt_context/builder`），整体 archive 会让所有调用者编译失败。

**重写计划**：把 `memory_consolidation/` 缩成纯 DB facade `cozmio_db_facade.rs`：

保留（搬到新文件 `cozmio_db_facade.rs`，约 200 行）：
- `open_memory_db()` / `memory_db_path()`
- `hot_context_path()` / `get_hot_context()` / `resolve_hot_context_path()`
- `EPISODE_LAYER` / `REFLECTION_LAYER` 等常量（来自 `memory_layers.rs`）

archive（移到 `archive/legacy_memory_v1/memory_consolidation/`）：
- `runner.rs`（除 open_memory_db 之外的全部 819 行）
- `inspector.rs`（188 行）
- `output_parser.rs`（237 行）
- `privacy.rs`（85 行）
- `mod.rs` 里的 `apply_memory_operation_impl` 等（397 行的大部分）
- 整个 `tests.rs`（859 行）

迁移完之后所有 `crate::memory_consolidation::open_memory_db()` 调用改成 `crate::cozmio_db_facade::open_memory_db()`。

**这一步是整个清理的关键瓶颈**：facade 替换完成 → built_in_source_adapter / experience_recorder / screenpipe_adapter / chat_commands / state_commands 都可以转向 memory_curator 工具集 → cozmio_db_facade 自己也可以归档掉。

#### D2. `popup_tool.rs` — DELETE-AFTER-X (X = main_loop popup 分支移除)
139 行的 XML 解析器，仅 `main_loop.rs:714-748` 在用。不需要重写，不归档；等 main_loop 的 popup 分支被推理记忆层替换（未来阶段），随之删除。

---

### E. KEEP-AS-IS（6 模块 / ~5,500 行）

| 模块 | 行数 | 为什么保留 |
|---|---|---|
| `run_guide.rs` | 286 | 用户唯一合法的语义输入（一句话目标），UI 直接走 Tauri IPC；值得作为 recall_agent system prompt 的可选输入 |
| `trace_ledger.rs` | 419 | 主线事实日志层，被 8 个模块用，schema 干净（无 FORBIDDEN_FIELDS） |
| `mini_window.rs` | 40 | 40 行 Tauri 浮窗 bootstrap，不碍事，未来"恢复现场卡片"可能复用 |
| `claude_code_observer/` | 2,625 | hook → trace_ledger → memory_curator 飞轮的真实数据来源 |
| `evaluation/` | 1,826 | EvalRunner 自带 FORBIDDEN_SEMANTIC_LABELS 扫描，CI 闸 |
| `commands/dashboard_commands.rs` | (未在审计 36 内) | — |

---

### F. DELETE-AFTER-X（3 模块 / ~1,000 行，带前置条件）

| 模块 | 行数 | 前置条件 X |
|---|---|---|
| `built_in_source_adapter.rs` | 568 | memory_curator 提供"导入文件/URL/命令输出"工具 → 6 个 IPC 失去意义 |
| `session_episode.rs` | 358 | daily_dream + executor_adapter 完成 archive |
| `popup_tool.rs` | 139 | main_loop 的 popup 分支被推理记忆层替换 |

合计 **1,065 行**

---

## 审计错判修正

| 模块 | 审计判断 | 实际处置 | 错的原因 |
|---|---|---|---|
| `scene_packet.rs` | K（保留整合） | DELETE-NOW | 审计基于 doc comment 推测"被 main_loop 用"，实际 grep 0 引用。main_loop 走 prompt_context |
| `ledger.rs` | K（基础设施保留） | ARCHIVE | 审计说"claude_code_observer/distill_commands/transcript_import 都依赖"——但 claude_code_observer 用的是 trace_ledger 不是 ledger，distill 和 transcript 本身是孤儿。主线 0 调用 |
| `transcript_import.rs` | K | DELETE-NOW | 审计没看 main.rs mod 列表：根本没声明 mod transcript_import |
| `resonance.rs` | M | DELETE-NOW | 审计说"评估是否被 recall_agent 复用"——评估结果就是 0，删 |
| `distill_commands/` | M | DELETE-NOW | 审计没看 main.rs mod 列表：根本没声明 mod distill_commands |
| `memory_consolidation/` | M（核心迁移目标） | REWRITE（split） | 审计低估了它当前 7 个生产模块的依赖面，整体 M 会断裂构建 |
| `executor.rs` | A | DELETE-NOW | 已 `#[cfg(test)]` 整模块，归档徒增噪音；且 `InterventionMode` 是 AGENTS.md 明令禁止的反例，不会"未来重设计" |
| `executor_session_registry.rs` | A | DELETE-NOW | 审计没注意它引用了 AppState 不存在的字段——是失联的死稿 |
| `context_admission.rs` | A | DELETE-NOW | 审计把它和 prompt_context/admission.rs 当一个东西，实际是孤儿同名文件 |

**模式识别**：审计的 9 处错判中，6 处是因为只看了 doc comment + struct/fn 列表，没确认 main.rs 是否真的声明了模块；3 处是因为没追到调用方、把"理论上能用"误认为"实际在用"。

---

## 实施建议（按风险/收益排）

### 第 1 步：零风险立刻做（DELETE-NOW，9 模块 / ~6,400 行）

按以下顺序删（每步独立编译可过）：

1. `executor_session_registry.rs`——孤儿且不可编译，零依赖
2. `context_admission.rs`——孤儿，零依赖（注意 `types.rs::ContextAdmissionLineage` + `EvidenceCard` 也可一并清）
3. `transcript_import.rs`——孤儿，零依赖
4. `distill_commands/`——孤儿目录，零依赖
5. `resonance.rs`——main.rs 删 mod 行，零外部依赖
6. `scene_packet.rs`——main.rs 删 mod 行，零外部依赖
7. `executor.rs`——main.rs 删 `#[cfg(test)] mod executor;`
8. `toast_verification.rs`——清 main.rs mod + 3 个 IPC 注册 + commands/mod.rs 三个包装
9. `memory_layers.rs`——常量 inline 到 `memory_consolidation/types.rs` 后删

**这一步预期收益**：~6,400 行减少，编译时间下降，CI 静态扫描更容易跑过。

### 第 2 步：低风险下 sprint 做（ARCHIVE 中跟主线无依赖的，约 4,000 行）

`archive/legacy_decision_layer/`、`archive/legacy_executor_layer/`、`archive/legacy_external_facts/`、`archive/legacy_ledger/` 四组。先在 `Cargo.toml` 加 `[features] legacy = []`，把模块物理移过去并加 `#[cfg(feature = "legacy")]` 文件级守卫，main.rs 的 mod 行也加守卫。

注意：归档 `executor_adapter.rs` 时同步处理 `commands/session_commands.rs::ExecutorSessionDetail`（让 `executor_session` / `executor_events` / `session_episode` 字段在 legacy 关闭时变 `None`），避免 UI 死链。

### 第 3 步：中风险，需要 memory_curator 先稳定（REWRITE memory_consolidation + ARCHIVE legacy_memory_v1，约 6,400 行重组）

1. 新建 `cozmio_db_facade.rs`，把 `open_memory_db` / `hot_context_path` / `get_hot_context` 搬过去
2. 全仓 grep `crate::memory_consolidation::open_memory_db` 改成 `crate::cozmio_db_facade::open_memory_db`，有 7 处
3. 把 `memory_consolidation/` 的剩余文件和 `memory_protocol.rs` / `memory_compaction.rs` / `daily_dream*.rs` 一起移到 `archive/legacy_memory_v1/`
4. `experience_recorder.rs` 拆分（保留 trace_ledger 调用，归档 cozmio.db 写入）

### 第 4 步：等条件满足才做（DELETE-AFTER-X，约 1,000 行）

| 模块 | 等什么 |
|---|---|
| `built_in_source_adapter.rs` | memory_curator 提供"导入文件/URL/命令输出"工具 |
| `session_episode.rs` | daily_dream + executor_adapter 完成 archive |
| `popup_tool.rs` | main_loop 的 popup 分支替换为 recall_agent |

### 第 5 步：暂不动（KEEP-AS-IS，~5,500 行）

`run_guide.rs` / `trace_ledger.rs` / `mini_window.rs` / `claude_code_observer/` / `evaluation/`。

---

## 处置后的 src/ 目录设想

完成第 1~3 步后，`cozmio/src-tauri/src/` 顶层应该是：

```
src/
├── main.rs / lib.rs                  ← 入口
├── config.rs                         ← 配置
├── app_running.rs                    ← 运行状态
├── runtime_state.rs                  ← runtime state JSON
├── ui_state.rs                       ← UI 状态
├── tray.rs                           ← 托盘
├── updater.rs                        ← 自更新
├── logging.rs                        ← 日志
├── types.rs                          ← 公共类型（瘦身：删 EvidenceCard / ContextAdmissionLineage）
├── mini_window.rs                    ← 浮窗 (40 行，留)
├── run_guide.rs                      ← 用户目标声明 (留)
│
├── ── 信息获取层 ──
├── fact_stream/                      ← 主线
├── screen_memory/                    ← 主线
├── agent_query_api/                  ← 主线
│
├── ── 推理记忆层（当前优先级）──
├── recall_agent/                     ← 主线
├── memory_curator/                   ← 主线
├── model_call_coordinator.rs         ← 主线
│
├── ── 决策触发层（保持现状到推理记忆层稳定）──
├── main_loop.rs                      ← popup 分支等待替换
├── window_monitor.rs
├── model_client.rs
├── notification_manager.rs           ← 实际生产 toast
├── protocol_handler.rs               ← deep link
├── relay_bridge.rs                   ← relay
│
├── ── 信息获取层（保留）──
├── trace_ledger.rs                   ← 事实日志层
├── claude_code_observer/             ← Claude Code hooks
│
├── ── 桥接 / 兼容层（瘦身后保留）──
├── cozmio_db_facade.rs               ← REWRITE 后的 200 行 DB facade（取代 memory_consolidation）
│
├── ── 评估 / IPC ──
├── evaluation/                       ← CI 闸
├── eval_commands.rs                  ← Tauri IPC
├── chat_commands.rs                  ← Tauri IPC
├── memory_commands.rs                ← Tauri IPC（含 screenpipe_adapter pub use 待清）
├── commands/                         ← 主 IPC 集合
│
└── ── archive（默认 feature off，cfg-guarded）──
    └── archive/
        ├── legacy_decision_layer/    ← autonomy / decision_queue / shadow_mode / self_iteration / recovery / task_context_protocol / task_proposal_commands
        ├── legacy_executor_layer/    ← executor_adapter / executor_suggestion_commands
        ├── legacy_memory_v1/         ← memory_consolidation （除 facade）/ memory_protocol / memory_compaction / daily_dream*
        ├── legacy_prompt_context/    ← context_compiler / prompt_context/
        ├── legacy_external_facts/    ← screenpipe_adapter
        └── legacy_ledger/            ← ledger.rs
```

顶层 `.rs` 文件从 50 个降到 17 个，目录结构清楚映射四层栈：信息获取 / 推理记忆（主线）/ 决策触发（待替换）/ 入口（commands+UI）。

---

## 总改动量预估

| 动作 | 模块数 | 行数变动 |
|---|---|---|
| **删除（DELETE-NOW）** | 9 | -6,372 行 |
| **删除（DELETE-AFTER-X 三个模块陆续做）** | 3 | -1,065 行 |
| **归档（ARCHIVE，物理保留 + cfg 守卫）** | 14 | -9,950 行 离开主构建（feature=legacy 时仍可编译） |
| **REWRITE（memory_consolidation 瘦身）** | 1 | 2,831 → 200，净 -2,631 行（其中 1,800 行进 archive，约 800 行直接删） |
| **MERGE-INTO（核心逻辑分散到主线）** | 3 | experience_recorder 拆 200/590；memory_layers 27 行 inline；session_episode 380 行 DELETE-AFTER |
| **保留** | 6 | ~5,500 行 不变 |

### 主线净增长
约 **+250 行**（cozmio_db_facade.rs 200 行 + 散在主线模块的 trace_ledger 调用约 50 行）

### 默认构建（feature=legacy off）的瘦身
从 ~36,500 行 降到 ~14,800 行 ≈ **-59% 代码量**。

### 项目实际死代码清除（DELETE 系列）
**约 8,500 行直接删除**，相比原审计的"N=224 行删除"提升 38 倍——这就是审计错判修正的价值。

---

## NEEDS-DISCUSSION（< 3 个，留待二次会议确认）

无。所有 36 模块都给了具体动作；每个动作都有可验证依据。
