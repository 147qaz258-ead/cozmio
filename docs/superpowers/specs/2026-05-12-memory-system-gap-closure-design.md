# Memory System Gap Closure — Development Plan

> Date: 2026-05-12
> Source: `docs/debug/2026-05-12-design-implementation-gaps.md`
> Type: Agent system type — memory pipeline, context construction, model call, prompt design
> Goal: Close all design-vs-implementation gaps identified across 10 design spec documents

---

## 0. Scope and Phasing

17 gaps across 4 severity levels. Split into 5 phases by dependency order. Each phase is independently verifiable.

| Phase | Name | Gaps Covered | Dependency |
|-------|------|-------------|------------|
| 1 | 通路修复 | #1 #3 #4 #5 #6 #7(partial) | None |
| 2 | 记忆闭环验证 | #7(partial) RP-LIVE1 #14(partial) | Phase 1 |
| 3 | 记忆生命周期 | #10 #11 #15 | Phase 2 |
| 4 | 多源召回统一与系统韧性 | #9 #12 #13 | Phase 3 |
| 5 | 自治能力 | #8(partial) #14(partial) #16 #17 | Phase 4 |

---

## Phase 1: 通路修复

让已有功能真正生效。不新增功能，只修复断路。

### 1.1 human_context.md 路径统一

**Problem**: 3 处代码读 `%LOCALAPPDATA%\cozmio\human_context.md`，文件实际在 `%LOCALAPPDATA%\cozmio\docs\context\human_context.md`。

**Fix**: 统一所有路径到 `%LOCALAPPDATA%\cozmio\human_context.md`，移动文件。

| 文件 | 函数 | 行号 | 修改 |
|------|------|------|------|
| `prompt_context.rs` | `load_hot_stable_context()` | 624-629 | 路径不变（已经是目标路径） |
| `memory_consolidation.rs` | `default_hot_context_path()` | 774-776 | 路径不变 |
| `memory_compaction.rs` | `human_context_path()` | 1340-1342 | 路径不变 |

实际操作：将 `%LOCALAPPDATA%\cozmio\docs\context\human_context.md` 移动/复制到 `%LOCALAPPDATA%\cozmio\human_context.md`。代码路径已经指向正确位置，只需要移动文件。

**Verification**: 重启后 `load_hot_stable_context()` 返回非空字符串。

### 1.2 Prompt 来源标签

**Problem**: prompt 中所有信息混合，模型无法区分当前屏幕 vs 历史记忆。

**Fix**: 在 `prompt_context.rs:build_popup_context()` 中给不同来源加标签。

修改位置：`prompt_context.rs` 中 `build_popup_context()` 的 context 拼接逻辑。

```
当前（无标签）:
local_context:
  process_context_facts: ...
  current_window: ...
  hot_stable_context: ...
  compact_run_guide: ...
  run_guide: ...
  recall_admission: ...
  action_log_tail: ...

修改后:
【当前屏幕】
窗口标题: {title}
进程名: {process}
当前停留: {stay_duration}s
切换频率: {switches}/min

【长期记忆】
{hot_stable_context}
{compact_run_guide}
{run_guide}

【记忆召回】
{recall_admission}

【系统日志】
{action_log_tail}
```

**Verification**: 模型输出中不再出现将记忆内容当作当前屏幕的错误。

### 1.3 去掉四字段强制渲染

**Problem**: 四字段（看到什么/可能能帮什么/为什么现在不行动/如果要行动需要用户确认什么）在三层独立存在。

**Fix**: 三层同步修改。

| 层 | 文件 | 修改 |
|---|---|---|
| Prompt | `model_client.rs:229-234` | 删除四字段输出指令，改为"用自然语言描述你观察到的内容和建议" |
| 后端 fallback | `main_loop.rs:917-931` | 删除 `model_output_for_workbench()` 中的四字段补全逻辑 |
| 前端解析 | `StatusPanel.js:536-593` | `parseObservationSections()` 改为直接渲染原始文本，不强制解析为四字段 |
| 前端渲染 | `StatusPanel.js:469-477` | `renderLastJudgment()` 改为渲染原始文本块 |

**Verification**: 模型输出任意格式的自然语言，前端正确显示。

### 1.4 Notification 默认改 Toast

**Problem**: `config.rs` 中 `request_use_native_dialog` 默认 `true`，导致居中模态对话框。

**Fix**: `config.rs` 中 `request_use_native_dialog` 默认值改为 `false`。

**Verification**: 弹窗出现在右下角，不阻塞交互。

### 1.5 内部错误泄漏过滤

**Problem**: Ollama HTTP 错误可能进入 action_log_tail，被拼入下一次模型 prompt。

**Fix**: 在 `prompt_context.rs` 的 `format_action_log_tail()` 中过滤掉 `status_label=DIAG_ERROR` 的记录。

需要先确认：读取 action_log 时是否有 `status_label` 字段可用。如果有，过滤；如果没有，需要在写入时添加标记。

**Verification**: 模型 prompt 中不包含 "HTTP request failed" 等内部错误信息。

### 1.6 记忆召回失败日志

**Problem**: `prompt_context.rs:100-102` 用 `.ok()` 静默吞掉 DB 和 embedding provider 错误。

**Fix**:

```rust
// Before
let db = crate::memory_consolidation::open_memory_db().ok();
let embedding_provider = create_provider(ProviderType::FastEmbed).ok();

// After
let db = match crate::memory_consolidation::open_memory_db() {
    Ok(db) => Some(db),
    Err(e) => {
        log::warn!("[recall] failed to open memory DB: {}", e);
        None
    }
};
let embedding_provider = match create_provider(ProviderType::FastEmbed) {
    Ok(p) => Some(p),
    Err(e) => {
        log::warn!("[recall] failed to create embedding provider: {}", e);
        None
    }
};
```

**Verification**: DB 或 embedding provider 失败时，日志中有 `[recall]` 前缀的 warn 级别记录。

---

## Phase 2: 记忆闭环验证

证明记忆系统端到端工作：写入 → embedding → 召回 → 影响模型行为。

### 2.1 修复运行时 embedding 零条问题（RP-LIVE1）

**Problem**: 运行时 `cozmio.db` 中零条 agent memory 被 embedding。配置的 embedding 模型返回空输出。

**Diagnosis needed**:
1. 确认 embedding provider 配置（`ProviderType::FastEmbed` 使用什么模型）
2. 确认 `embed_pending_agent_memories_impl` 是否被定期调用
3. 确认 embedding 写入是否成功（查 `agent_memories.embedding` 列是否非空）

**Fix path**:
- 如果 FastEmbed 模型不可用 → 配置可用的 embedding 模型
- 如果 embed 函数未被调用 → 在 main_loop 中添加定期 embedding 回填
- 如果写入失败 → 修复 embedding 存储逻辑

**Verification**: `cozmio.db` 中 `agent_memories` 表有非空 `embedding` 列的记录。`prompt_context.rs` 的 `admitted_memories()` 返回非空结果。

### 2.2 聊天页面

**Problem**: 用户无法验证"长期记忆功能是否真的在工作"。

**Design**:

在左侧导航栏新增"聊天"页面，与工作台、会话、记忆、设置并列。

**UI 结构**:
```
┌─────────────────────────────┐
│  聊天记录区域（上方）          │
│  用户: 你现在记得关于我项目的什么 │
│  Cozmio: 你正在开发 Cozmio...  │
│  ...                         │
├─────────────────────────────┤
│  输入框（底部）               │
│  [输入问题...] [发送]         │
└─────────────────────────────┘
```

**后端**: 新增 Tauri command `chat_with_memory`:
- 输入：用户问题（String）
- 构建 prompt：当前完整记忆上下文 + 最近 action_log + session episodes + 用户问题
- 调用本地模型
- 返回自然语言回答

**Prompt 结构**:
```
你是 Cozmio，一个观察用户屏幕的 AI 助手。以下是你的记忆上下文：

【长期记忆】
{hot_stable_context + run_guide + compact_run_guide}

【最近记忆召回】
{admitted_memories}

【最近系统日志】
{action_log_tail}

用户问：{user_question}

请用自然语言回答。如果记忆中没有相关信息，如实说明。
```

**文件**:
- `src-tauri/src/components/Chat.js` — 新前端组件
- `src-tauri/src/chat_commands.rs` — 新 Tauri command
- `main.rs` — 注册 command
- `App.js` — 添加路由

**Verification**: 用户输入问题，Cozmio 能用自然语言回答基于记忆的内容。如果记忆为空，如实说明。

### 2.3 Session Episode 反馈控件

**Problem**: Session episode 没有"有用/没用"按钮。

**Design**: 在 Sessions.js 的 episode 条目上添加反馈按钮。

```
[episode 内容]
[有用] [没用] [转为记忆候选]
```

- 有用/没用 → 记录到 experience_source，供 consolidation 使用
- 转为记忆候选 → 写入 agent_memories（lifecycle=active）

**Verification**: 点击反馈按钮后，experience_source 表中有对应记录。

---

## Phase 3: 记忆生命周期

解决记忆只增不减的问题。

### 3.1 记忆生命周期状态补全

**Current**: 只有 Active 和 Superseded。

**Add**:

| 状态 | 含义 | 触发条件 |
|------|------|---------|
| Draft | Agent 提出，未确认 | consolidation 产出，默认 Draft |
| Rejected | 用户/审核者标记错误 | 用户点击"拒绝" |
| Expired | 过期 | 自动：created_at + retention_days < now |
| Archived | 保留审计，不参与召回 | 手动或自动衰减 |

**Schema change**: `agent_memories` 表的 `lifecycle` 列扩展枚举值。

**Code changes**:
- `memory_consolidation.rs` — 新增 `expire_stale_memories()` 函数
- `memory_commands.rs` — 新增 `reject_memory` IPC command
- `MemoryInspector.js` — 添加"拒绝"和"归档"按钮

### 3.2 遗忘/衰减/去重

**Retention policies** (per layer):

| Layer | Retention | Rationale |
|-------|-----------|-----------|
| episode | 30 days | 短期事件记忆 |
| reflection | 90 days | 中期教训 |
| procedure | 365 days or while used | 长期技能 |
| hot_context | manual only | 用户控制 |

**Decay mechanism**:
- 每次 consolidation 运行时，检查过期记忆
- `expire_stale_memories()` 将过期记忆标记为 Expired
- Expired 记忆不参与召回，但保留在 DB 中供审计

**Deduplication**:
- consolidation prompt 中增加指令："检查是否有近似重复的记忆，如果有，用 `remove_or_supersede` 合并"
- 不做程序化去重（语义边界原则：去重判断属于 Agent）

**Verification**: 运行 consolidation 后，过期记忆被标记为 Expired，召回结果中不包含 Expired 记忆。

### 3.3 三个热上下文文件统一

**Current**: `human_context.md`、`run_guide.json`、`compact_run_guide.md` 职责重叠。

**Design**: 合并为单一热上下文管道。

```
human_context.md    → 用户长期偏好（手动确认）
run_guide.json      → 当前目标/中断偏好（结构化）
compact_run_guide.md → 压缩后的 run_guide（自动）
```

统一方案：
1. `run_guide.json` 保持结构化（goal, interruption_preference）
2. `compact_run_guide.md` 是 run_guide 的压缩版本（由 memory_compaction 生成）
3. `human_context.md` 是用户确认的长期偏好（由 consolidation 提案 → 用户确认）
4. 在 `prompt_context.rs` 中，三者合并为 `【长期记忆】` 区块，各带子标签

```
【长期记忆】
用户偏好: {human_context}
当前目标: {run_guide.goal}
操作指南: {compact_run_guide}
```

**Verification**: prompt 中三个文件各司其职，不再重复。

---

## Phase 4: 多源召回统一与系统韧性

从碎片化召回 → 统一多源收集，增强系统容错能力。

### 4.1 多源召回统一（替代碎片化 recall）

**Design**: 替代当前碎片化的 recall 机制，但**不做语义分类**。

代码只做一件事：从多个 DB 表/文件中收集候选记忆，合并为一个列表，附带事实性元数据（来源表、时间戳、source_refs），打包交给模型。

```rust
pub struct RecallCandidate {
    pub id: String,
    pub body: String,                    // 记忆原文
    pub source_table: String,            // 事实：来自哪个表（agent_memories / experience_sources / ...）
    pub source_refs: Vec<String>,        // 事实：来源引用
    pub embedding: Option<Vec<f32>>,     // 事实：向量
    pub created_at: i64,                 // 事实：创建时间
    pub last_used_at: Option<i64>,       // 事实：上次使用
    pub use_count: i64,                  // 事实：使用次数
    pub lifecycle: String,               // 事实：生命周期状态
}
```

**语义边界**：`source_table` 是事实（"这条记录来自 agent_memories 表"），不是语义分类（不是"这是程序记忆"）。代码不判断记忆的"类型"，只报告它的"来源"。

**不做 Intent Competition**：原设计文档中的 Intent Competition（多个目标候选竞争）被移除。用户意图是模型的语义判断，不是代码的机械排序。run_guide 的 `current_goal` 由用户手动设置或 consolidation agent 通过 `update_hot_context` 推断，代码只存储和传递。

**Migration**: 不删除现有代码，在 `prompt_context.rs` 中将现有各来源统一收集为 `RecallCandidate` 列表。

### 4.2 多源收集与预算打包

**Design**: 在 `build_popup_context()` 中替换现有的 `build_recall_admission()`。

代码只收集和打包，**不做排序和选择**：

```rust
fn collect_recall_candidates(query: &str, budget: usize) -> Vec<RecallCandidate> {
    // 1. 从各来源收集候选（事实性收集，不做语义判断）
    let mut candidates = Vec::new();
    candidates.extend(collect_from_agent_memories(query));
    candidates.extend(collect_from_experience_sources(query));
    candidates.extend(collect_from_recovery_records(query));

    // 2. Embed 未 embedding 的候选（机械操作）
    embed_pending(&mut candidates);

    // 3. 预算裁剪：按时间排序，保留最新的 budget 条
    //    （时间排序是机械操作，不是语义判断）
    candidates.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    candidates.truncate(budget);

    candidates
}
```

**语义边界**：预算裁剪用时间排序（机械），不用 embedding score 排序（语义）。embedding score 是召回的辅助信号，传给模型供其参考，不是代码的裁剪依据。

**Verification**: 召回结果来自多个来源表，模型在 prompt 中看到所有候选及其来源事实。

### 4.3 自适应感知频率

**Design**: 根据窗口切换频率调整轮询间隔。

```rust
fn adaptive_poll_interval(switches_last_minute: u32) -> Duration {
    match switches_last_minute {
        0..=1 => Duration::from_secs(10),   // 静止
        2..=5 => Duration::from_secs(3),    // 正常
        6..=15 => Duration::from_secs(1),   // 活跃
        _ => Duration::from_millis(500),    // 高频切换
    }
}
```

在 `main_loop.rs` 中替换固定 `poll_interval`。

**Verification**: 用户静止时轮询间隔变长，频繁切换时变短。

### 4.4 模型连续失败降级

**Design**: 连续 N 次 MODEL_ERROR → 自动降级。

```rust
struct ModelHealth {
    consecutive_errors: u32,
    last_success: Instant,
    degraded: bool,
    original_model: String,
}

// 连续 3 次错误 → 切换轻量模型
// 成功后 → 切回原模型
```

**Verification**: 模型连续失败后自动切换，恢复后自动切回。

---

## Phase 5: 自治能力

系统自我改进能力。

### 5.1 Post-Executor Consolidation

**Design**: 任务完成后自动触发 consolidation agent。

在 `executor_adapter.rs` 的 `session_ended` 事件处理中，添加 consolidation 触发：

```rust
// session_ended 后 — 触发条件是纯机械的
fn should_trigger_post_executor_consolidation(
    ended_sessions_since_last_consolidation: u32,
) -> bool {
    // 机械条件：累积 N 个 session 结束后触发
    // 不判断 session 内容、不判断成功/失败、不做语义判断
    ended_sessions_since_last_consolidation >= 3
}
```

**语义边界**：触发条件是"累积 session 数量达到阈值"（机械事实），不是"这个 session 有值得记住的内容"（语义判断）。Consolidation agent 自己判断哪些经验值得整理。

**Constraint**: 只在 idle 时运行，不阻塞 popup 管道。

**Verification**: executor 任务结束后，consolidation 自动运行，产生新的记忆操作。

### 5.2 Self-Iteration 自动触发

**Design**: 证据达到阈值时自动触发。

```rust
struct SelfIterationTrigger {
    failed_evals: u32,        // threshold: 3
    repeated_recoveries: u32,  // threshold: 5
    negative_feedback: u32,    // threshold: 3
}

// 达到任一阈值 → 创建 SelfIterationProposal
// 用户确认 → 执行 self-iteration session
```

**Verification**: 连续失败评估后，系统自动提出 self-iteration 提案。

### 5.3 评估回放

**Design**: 回放历史事件窗口，有记忆 vs 无记忆对比。

```rust
pub struct EvalReplayResult {
    pub case_id: String,
    pub with_memory_popup: String,
    pub without_memory_popup: String,
    pub quality_delta: f64,  // 人工评分或自动指标
}
```

在 `eval_commands.rs` 中新增 `replay_eval_case` command。

**Verification**: 能够回放同一场景，对比有记忆和无记忆的 popup 输出。

### 5.4 Display-Layer Protection

**Design**: 所有模型输出进入队列，不只显示最新。

```rust
struct OutputInbox {
    pending: VecDeque<PopupOutput>,
    displayed: Option<PopupOutput>,
}
```

在 `main_loop.rs` 中，模型输出先进入 inbox，用户确认后才从队列移除。

**Verification**: 快速连续产生多个 popup 时，不会丢失。

---

## Verification Strategy

每个 Phase 完成后运行验证：

| Phase | 验证方式 |
|-------|---------|
| 1 | 手动检查：prompt 来源标签可见、四字段消失、toast 通知、错误日志 |
| 2 | 聊天页面可用、embedding 非零、Session 反馈按钮可用 |
| 3 | 过期记忆被标记、召回结果不含过期记忆、三个文件各司其职 |
| 4 | 召回来自多源表（不只有 agent_memories）、自适应轮询可观察、模型降级可触发 |
| 5 | post-executor consolidation 自动运行、self-iteration 提案出现 |

---

## Implementation Order

Phase 内部顺序：

**Phase 1**（无依赖，可并行）:
1. 1.1 human_context.md 路径
2. 1.2 prompt 来源标签
3. 1.3 去掉四字段
4. 1.4 notification toast
5. 1.5 错误泄漏过滤
6. 1.6 召回失败日志

**Phase 2**（依赖 Phase 1）:
1. 2.1 embedding 修复（阻塞其他）
2. 2.2 聊天页面
3. 2.3 Session 反馈

**Phase 3**（依赖 Phase 2）:
1. 3.1 生命周期状态
2. 3.2 遗忘/衰减
3. 3.3 热上下文统一

**Phase 4**（依赖 Phase 3）:
1. 4.1 RecallCandidate 统一结构
2. 4.2 多源收集与预算打包
3. 4.3 自适应频率
4. 4.4 模型降级

**Phase 5**（依赖 Phase 4）:
1. 5.1 Post-executor consolidation
2. 5.2 Self-iteration
3. 5.3 评估回放
4. 5.4 Display-layer protection

---

## Design Documents Referenced

| Document | Gaps Covered |
|----------|-------------|
| `2026-05-07-agent-self-maintained-memory-flywheel-design.md` | #1 #9 #10 #11 #15 #16 |
| `2026-05-11-vector-cognition-loop-design.md` | #9 |
| `2026-05-11-feature-closed-loop-fix-design.md` | #12 #13 |
| `2026-05-11-product-gap-verification-and-design.md` | #8 #14 #17 |
| `2026-05-11-daily-dream-memory-loop-design.md` | Phase 3 |
| `2026-05-11-executor-memory-suggestion-channel.md` | Already implemented |
| `2026-05-11-intent-resonance-layer-design.md` | #9 |
| `2026-04-29-practice-loop-v1-design.md` | #16 |
| `2026-04-26-suggestion-memory-core-h1-design.md` | #9 |
| `2026-05-11-cloud-first-integration-design.md` | Not applicable (web feature) |
