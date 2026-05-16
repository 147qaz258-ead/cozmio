# Design Implementation Gaps Audit

日期：2026-05-16
基线文档：`docs/debug/2026-05-12-design-implementation-gaps.md`
方法：纯代码层审计（grep + read，不跑测试，不动代码，不改飞轮文档）
执行规格：`docs/superpowers/specs/2026-05-16-design-implementation-gaps-audit-design.md`

## 审计总览

18 条（17 偏差 + 1 产品需求）的判定分布：

| 标签 | 数量 | 条目 |
|---|---|---|
| `FIXED-UNLOGGED` | 7 | #1, #2, #3, #4, #6, #12, #14, #16, #18 (实为 9 条偏差对应飞轮记录不充分) |
| `FIXED-LOGGED` | 1 | #5（被 RP-6 / 功能 5 显式记录） |
| `PARTIAL` | 5 | #7, #8, #10, #15, #17 |
| `UNFIXED` | 3 | #9, #11, #13 |
| `RUNTIME-ONLY` | 1 | #9 的运行时 embedding 状态 |

**最重要的飞轮漂移（drift）**：
- `LIVE-PRODUCT-PROOF` 仍标 `blocked` 并归因 "qwen3-vl 模型问题"，但 `pi_vision_recovery.md` 反证 5-12 时段空输出根因是树莓派欠压降频 + 软件超时——**归因可疑**，不是模型问题本身。
- 多数 Phase 1 / Phase 2 偏差在代码层已修，但 `feature_list.json` 未新增 PASS 条目反映；后续接手者会按 `claude-progress.txt` 的 "remaining risks" 重做工作。

---

## 逐条审计

### 问题 1：human_context.md 路径错位

- **判定**：`FIXED-UNLOGGED`
- **代码证据**：
  - `memory_consolidation.rs:779-781` — `pub(crate) fn hot_context_path()` 返回 `base.join("cozmio").join("human_context.md")`（即偏差文档 §1 要求的统一路径）
  - `memory_compaction.rs:302` `human_context_path: crate::memory_consolidation::hot_context_path()` — 复用同一路径
  - `prompt_context.rs:849-851` `load_hot_stable_context()` 同上调用
  - `memory_protocol.rs:185-186` `human_context_path()` 提供 `data_root_dir().join(HUMAN_CONTEXT_FILE_NAME)`（独立但同语义）
  - `memory_protocol.rs:469` "human_context.md has no parent directory" — 写入路径已收口在协议层
  - 偏差文档原说的 `prompt_context.rs:624-629` 行号已漂移；当前 grep 不再有 `docs/context` 子目录的旧路径
- **飞轮文档记录情况**：`claude-progress.txt` 记 "RP-6: human_context.md confirmed as canonical long-term stable guide with provenance sidecar metadata"，是断言而非修复说明；`feature_list.json` 无对应 ID
- **下一步建议**：补记录

### 问题 2：记忆召回是纯机械管道（含 .ok() 静默吞错）

- **判定**：`PARTIAL`（错误日志已修，自适应/质量评估未做）
- **代码证据**：
  - `prompt_context.rs:121-127` `match crate::memory_consolidation::open_memory_db()` — 失败有 `log::warn!("[recall] failed to open memory DB: {}", e)`
  - `prompt_context.rs:129-135` `match create_provider(ProviderType::FastEmbed)` — 失败有 `log::warn!("[recall] failed to create embedding provider: {}", e)`
  - 但 `build_recall_admission` 仍是固定上限 `recent_feedback_facts(4)` / `admitted_memories(4)`（管道形状未变）
  - 无召回质量评估、无场景自适应跳过（偏差文档列的能力清单基本仍未实现）
- **飞轮记录情况**：未记录
- **下一步建议**：补记录已修部分；剩余的"召回质量评估 / 自适应策略"立项设计

### 问题 3：prompt 没有信息来源标签

- **判定**：`FIXED-UNLOGGED`
- **代码证据**：
  - `prompt_context.rs:231-233` `protected_lines.push("【当前屏幕】")` + `channels.push(("current_screen", ...))`
  - `prompt_context.rs:235-238` `【长期记忆】` + `("long_term_memory", ...)`
  - `prompt_context.rs:241-244` `【记忆召回】` + `("recall_memory", ...)`
  - `prompt_context.rs:252-255` `【系统日志】` + `("system_log", ...)`
- **飞轮记录情况**：`2026-05-13-functional-redesign-execution-plan.md` 功能 2 列出此项，progress.txt 写 "PROMPT-DEBUG-OBSERVABILITY Phase 1 slice + provenance-channel upgrade" 已实现，但 feature_list 未具体落 ID
- **下一步建议**：补记录

### 问题 4：四个固定字段强制渲染（prompt + backend + frontend 三层）

- **判定**：`FIXED-UNLOGGED`
- **代码证据**：
  - 前端：`grep "看到什么|可能能帮|MODE:|REASON:" StatusPanel.js` → **No matches found**；该文件 `:530-549` 现在只渲染 `channel/content` 通道字段 + 折叠的"原始模型输出"
  - prompt：`model_client.rs:712-714` 的 `MODE/REASON/USER_HOW` 正则只在 `#[cfg(test)] fn parse_response` 里（`:708`），**不再用于运行时**
  - backend fallback：`main_loop.rs` 全文搜 `看到什么/可能能帮/MODE:/REASON:` → **No matches found**
- **飞轮记录情况**：progress.txt 提到 "test-only parse_response 放宽" 但没说前后端三层都拆了
- **下一步建议**：补记录（这条是最被低估的修复）

### 问题 5：human_context.md 重定义为热稳定运行指南

- **判定**：`FIXED-LOGGED`
- **代码证据**：
  - `run_guide.rs:5-6` `// Coexists with human_context.md: ... while human_context.md remains the free-form stable preference / guide channel`
  - `memory_consolidation.rs:902-928` consolidation prompt 显式说明 `update_hot_context = draft rewrite candidate for the stable guide file, not an append and not an auto-apply`
  - `memory_consolidation.rs:909` `Do not append tiny fragments. ... write a clean replacement-style guide fragment`
- **飞轮记录情况**：`feature_list.json` `RP-CL3` PASS、`functional-redesign-execution-plan.md` 功能 5 完成、progress.txt 多次记录 stable-guide 重定义
- **下一步建议**：暂不动

### 问题 6：内部错误可能泄漏到模型上下文

- **判定**：`FIXED-UNLOGGED`
- **代码证据**：
  - `prompt_context.rs:315-317` `if record.status_label == "DIAG_ERROR" { continue; }` —— `format_action_log_tail` 显式过滤 DIAG_ERROR
- **飞轮记录情况**：feature_list 无对应 ID；progress.txt 未提
- **下一步建议**：补记录

### 问题 7：四字段强制渲染（与问题 4 重复，原文档自身）

> 偏差文档将"四字段"列在问题 4，"四字段三层"在问题 4 也提到。本审计将其归为 #4 同条；不再重复编号。

### 问题 7（新映射）：统一模型配置 / 禁止偷偷 fallback（对应偏差 §问题七 + 飞轮"功能 7"）

- **判定**：`PARTIAL`
- **代码证据**：
  - `model_client.rs:701` `send_text_request_timed_from(prompt, self.consolidation_model_name(), request_source)` — 文本/consolidation 路径默认走 `consolidation_model_name`
  - `config.rs:28` `pub consolidation_model_name: Option<String>`，`:75` 默认 `None`（默认与主模型统一）
  - `model_client.rs:314-317` `consolidation_model_name(&self) -> &str` 在 `None` 时回退到主模型（行为正确）
  - 但偏差文档要求"删除单独 knob"——`consolidation_model_name` 字段仍存在；progress.txt 自己也承认 "still exists as an optional override"
  - 主路径无 404 fallback 列表（旧 fallback 机制被删除是 progress.txt 提的）
- **飞轮记录情况**：progress.txt 已写 `PHASE2-UNIFIED-MODEL-CONFIG` 完成，但同时声明字段未删——飞轮记录与代码一致
- **下一步建议**：暂不动（飞轮已诚实记录剩余项）

### 问题 8：Executor 侧 Consolidation 实现不完整（Stage 4）

- **判定**：`PARTIAL`
- **代码证据**：
  - `commands.rs:109-119` 注释 `Call this after an executor session ends. Triggers consolidation after N sessions.` 调 `schedule_consolidation_after_event("post_executor_sessions")`
  - `claude_code_observer.rs:169` 注释 `Count session_ended events for post-executor consolidation trigger`
  - `cozmio_memory/src/executor_memory_suggestion.rs` 存在（suggestion channel 已完成）
  - Stage 7 cloud/executor consolidation 仍未实现（grep 无对应符号）
- **飞轮记录情况**：suggestion channel 在 feature_list 中 PASS；post-executor consolidation 触发器已加但未单独入档
- **下一步建议**：补记录（Stage 4 已部分实现）

### 问题 9：向量认知循环（Cognition Loop）

- **判定**：`UNFIXED`（代码层）+ `RUNTIME-ONLY`（运行时 embedding 状态）
- **代码证据**：
  - `grep "CognitionCandidate|CognitionQuery|run_cognition_competition" src-tauri/` → **代码内零匹配**，仅出现在 `docs/superpowers/specs/2026-05-11-vector-cognition-loop-design.md`
  - 仅有零散的 FastEmbed 创建：`prompt_context.rs:129`、`memory_commands.rs:138/151/198`、`competition_commands.rs:126`、`chat_commands.rs:71`、`distill_commands.rs:576`、`executor_suggestion_commands.rs:84`、`daily_dream_commands.rs:148` — 没有统一的候选竞争层
  - 运行时 embedding 真实状态需查 `cozmio.db agent_memories` 表，本审计不查
- **飞轮记录情况**：`feature_list.json` `VECTOR-COGNITION-LOOP` 标 `in_progress / code_complete`，但 code_complete 描述是 "RP-VEC3 minimal loop"，不是统一 CognitionCandidate 层
- **下一步建议**：立项设计（用 agent-design 而不是直接写代码——因为这是 model_output_validated 类型）

### 问题 10：记忆生命周期不完整

- **判定**：`PARTIAL`
- **代码证据**：
  - `cozmio_memory/src/agent_memory.rs:23,88` 字段含 `expires_at: Option<String>`
  - `:241,258,844,893` SQL 多处 `WHERE ... AND (expires_at IS NULL OR expires_at > datetime('now'))` —— Expired 状态实际生效
  - `:249-250` 注释 `List memories that are active or draft (not rejected, archived, or expired)` —— 五状态都被引用
  - `daily_dream.rs:54` `Rejected` enum 项；`daily_dream_commands.rs:169` 用于 DailyDream
  - 但缺：明确的 `Draft` 显式入口、`Archived` 显式 archive 命令（仅 `archive_memory` IPC 注册在 `main.rs:201`）、统一的状态机转换函数
- **飞轮记录情况**：未记录该章节，feature_list 无对应 ID
- **下一步建议**：补记录已实现部分；剩余"完整状态机"立项设计

### 问题 11：遗忘/衰减/去重机制

- **判定**：`UNFIXED`
- **代码证据**：
  - `cozmio_memory` 全 crate `grep "decay|retention|expire|dedup|merge_duplicate|near_duplicate"` 仅命中 `expires_at` 字段相关 SQL（被动过期，非主动衰减）
  - 无被动观察短保留策略、无分层保留、无近似重复合并
  - `MAX_HOT_CONTEXT_CHARS` 偏差文档说 360，未在 grep 中找到此常量（可能在别处或重命名）
- **飞轮记录情况**：未记录
- **下一步建议**：立项设计

### 问题 12：自适应感知频率

- **判定**：`FIXED-UNLOGGED`
- **代码证据**：
  - `main_loop.rs:160-168` 注释 `// Sensing Gain: adaptive poll interval based on previous iteration's window activity`，使用 `compute_effective_poll_interval`
  - `window_monitor.rs:185-215` `SensingGainConfig` + `compute_effective_poll_interval` 函数
  - `window_monitor.rs:502-560` 至少 4 个测试覆盖不同场景
- **飞轮记录情况**：未在 feature_list 单独记录
- **下一步建议**：补记录

### 问题 13：模型连续失败无降级策略

- **判定**：`UNFIXED`
- **代码证据**：
  - `grep "consecutive.*MODEL_ERROR|degrade|fallback_model|model_error_count|consecutive_failures" src-tauri/` → 无主路径匹配；`degraded` 仅是 UI tone（`MiniDot.js` / `PresenceModel.js` / `StatusPanel.js`）
  - `main_loop.rs:155-157` 仅有"用户改了模型 → 重置 ModelHealth"，没有 N 次错误后切轻量模型
- **飞轮记录情况**：progress.txt 写 "no silent model degradation"——意思是删了 fallback，**不是**实现了系统性降级
- **下一步建议**：立项设计

### 问题 14：Session 反馈机制不完整

- **判定**：`FIXED-UNLOGGED`
- **代码证据**：
  - `Sessions.js:422-446` 有 episode-feedback 全套：`有用 / 没用 / 转为记忆候选`；session-feedback 全套：`有用 / 没用 / 修正 / 转为记忆候选 / 转为评估样本`
  - `:592` `invoke('create_eval_case', ...)` 实际接通转评估样本
- **飞轮记录情况**：feature_list `EXECUTOR-SESSION-EXPERIENCE` 标 `code_complete / partial_pass`、`RP-CL4` 标 `pass`；但偏差文档原说"只有 executor suggestion 的接受/忽略"现在已不成立
- **下一步建议**：补记录

### 问题 15：三个热上下文文件职责重叠

- **判定**：`PARTIAL`
- **代码证据**：
  - 三文件均存在：
    - `human_context.md`（自由文本，consolidation 提案应用）
    - `run_guide.json`（结构化 goal/interruption — `run_guide.rs:47`）
    - `compact_run_guide.md`（压缩输出 — `memory_compaction.rs:276`）
  - `memory_compaction.rs:1036-1046` 注释 `// Unified guide source: prefer compact_run_guide (compressed + current), fall back to human_context.md` —— 消费侧已统一
  - 但**写入侧**仍是三条独立路径（无强制坍缩）
- **飞轮记录情况**：progress.txt 明确承认 "run_guide.json, human_context.md, compact run_guide.md still coexist; compaction now avoids duplicate consumption, but the final storage/lifecycle collapse is not designed yet"——飞轮诚实
- **下一步建议**：立项设计（最终存储坍缩）

### 问题 16：评估回放机制

- **判定**：`FIXED-UNLOGGED`
- **代码证据**：
  - `memory_consolidation.rs:1713 pub fn replay_traces(...)`、`:1750 build_replay_comparison_report(...)`
  - `main.rs:202,210,313,314` IPC 注册：`replay_traces`、`build_replay_comparison_report`、`run_suggestion_replay`
  - `MemoryInspector.js:14,26,109,114` UI 接通"对比选中来源"按钮 → `invoke('build_replay_comparison_report')`
- **飞轮记录情况**：未在 feature_list 单独记录；偏差文档原说"没有回放对比机制"已不成立
- **下一步建议**：补记录

### 问题 17：Self-Iteration 只有手动触发

- **判定**：`PARTIAL`
- **代码证据**：
  - 自动触发计数器接通：`commands.rs:2121` (unfavorable feedback)、`eval_commands.rs:284,675` (failed eval)、`recovery.rs:264` (recovery) 都调 `record_*`
  - `main_loop.rs:230-233` 空闲 tick 检查 `should_propose()` —— 阈值到位时 `log::info!` 后 `reset()`
  - 但 `:230-233` **只是 log + reset**，没有调用 `create_self_iteration_session` 或写 durable artifact
  - `self_iteration.rs:574-593` `check_self_iteration_proposal()` 也是返回 String + reset，**不持久化**
- **飞轮记录情况**：progress.txt 明确写 `self_iteration_trigger() now fires on idle ticks, but it only logs and resets; it does not yet create a durable self-iteration proposal/session.`——飞轮诚实
- **下一步建议**：立即修（补 durable artifact 写入即可，逻辑很短）

### 问题 18（产品需求）：聊天页面验证记忆

- **判定**：`存在`
- **代码证据**：
  - `components/Chat.js` 整个文件存在
  - `App.js:24,78` `import { createChat } from './Chat.js'` + 导航栏 `<span class="nav-text">聊天</span>`
  - `chat_commands.rs` 后端 IPC 完整，含 `consolidation_model_name()` 调用 + FastEmbed
- **飞轮记录情况**：未在 feature_list 单独记录
- **下一步建议**：补记录

---

## 汇总优先级表

### A. 严重未修（UNFIXED + 高影响）

| # | 标题 | 下一步标签 |
|---|---|---|
| 11 | 遗忘/衰减/去重 | 立项设计 |
| 13 | 模型连续失败降级 | 立项设计 |
| 9 | 向量认知循环（统一 CognitionCandidate 层） | 立项设计 |

### B. 已修待补记录（FIXED-UNLOGGED）

| # | 标题 | 下一步标签 |
|---|---|---|
| 1 | human_context.md 路径错位 | 补记录 |
| 3 | prompt 来源标签 | 补记录 |
| 4 | 四字段三层强制渲染 | 补记录 |
| 6 | 内部错误泄漏过滤 | 补记录 |
| 12 | 自适应感知频率 | 补记录 |
| 14 | Session 反馈机制完整 | 补记录 |
| 16 | 评估回放对比 | 补记录 |
| 18 | 聊天页面 | 补记录 |

### C. 部分修（PARTIAL）

| # | 标题 | 下一步标签 |
|---|---|---|
| 2 | 召回管道（错误日志已加，自适应未做） | 补记录 + 立项设计 |
| 7 | 统一模型配置（knob 仍存在） | 暂不动 |
| 8 | post-executor consolidation | 补记录 |
| 10 | 记忆生命周期 | 补记录 + 立项设计 |
| 15 | 三热上下文文件职责 | 立项设计 |
| 17 | Self-Iteration durable artifact | **立即修** |

### D. 需运行时验证（RUNTIME-ONLY）

| # | 标题 | 下一步标签 |
|---|---|---|
| 9 (运行时部分) | cozmio.db agent_memories embedding 实际状态 | 写运行时探针 |

---

## 飞轮文档漂移（drift）清单

仅列代码事实与飞轮文档不一致的条目：

1. **#1 路径**：代码已修但 feature_list 无对应 PASS 条目；下一 session 接手者会以为还要改路径
2. **#3 来源标签**：代码已实现 `【当前屏幕】/【长期记忆】/【记忆召回】/【系统日志】`，但偏差文档原描述还在 `docs/debug/`，新接手者读旧文档会重复工作
3. **#4 四字段**：偏差文档说 "三层独立存在"，代码现状是三层都拆了；progress.txt 只提 test-only parser
4. **#6 错误泄漏**：偏差文档说"需要确认"，代码已加 `DIAG_ERROR` 过滤
5. **#12 自适应频率**：偏差文档说"使用固定 poll_interval"，代码已实现 `SensingGainConfig + compute_effective_poll_interval`
6. **#14 Session 反馈**：偏差文档说"只有 executor suggestion 的接受/忽略"，代码 Sessions.js 全套按钮都齐了
7. **#16 评估回放**：偏差文档说"没有回放对比机制"，代码 `replay_traces / build_replay_comparison_report / 对比选中来源` 全链路都通
8. **#18 聊天页面**：偏差文档把它列为"新需求"，代码已实现 Chat.js + chat_commands.rs

**归因可疑**：
- `LIVE-PRODUCT-PROOF` (feature_list:891) 和 progress.txt 末尾的 "BLOCKED on model quality (qwen3-vl:4b issues from 2026-05-12)"，被 `docs/debug/pi_vision_recovery.md` 反证：5-12 时段的"空输出"和"image generate 崩溃"实际是 Pi 欠压降频导致 826 秒编码 + 软件超时，**不是 qwen3-vl 模型问题**。该结论沿用 4 天未复测。

---

## 审计未覆盖的部分

- 未跑 `cargo test`、未启动桌面端、未查 `cozmio.db` 实际数据
- 未对偏差文档原结论做重新论证（以偏差文档为基线）
- `RUNTIME-ONLY` 标签的条目（运行时 embedding 表实际行数）需要单独的运行时探针 session 才能闭合
- 未审计偏差文档之外的问题（BOX-DISPLAY 系列、AUTO-UPDATE、RELAY 系列等）
