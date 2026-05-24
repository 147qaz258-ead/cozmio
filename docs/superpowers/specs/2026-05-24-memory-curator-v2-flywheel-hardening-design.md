# Memory Curator v2 — Flywheel Hardening Design

Date: 2026-05-24
Status: Design (incremental — extends `2026-05-21-memory-curator-design.md`)
Type: Agent system hardening
Scope: 桌面端 `cozmio/src-tauri/src/memory_curator/` + `recall_agent/` system prompt + `agent_query_api/` 工具响应字段；前端不改

---

## 0. 这个文档是什么

把 Memory Curator 的飞轮从"理论上能跑"打到"长期使用 1-2 年不会坏"。

不是替换 [2026-05-21 Curator spec](../specs/2026-05-21-memory-curator-design.md)。是在它基础上做 4 处增量改动。原 spec 的 §0 不可妥协原则、§2 总体架构、§4 工具集、§5 md 文件目录结构、§9 Consumption Ledger 全部保留生效。

**为什么写这一份**：业界对照（Claude Code 6 levels / Codex two-phase / Hermes / Letta sleep-time / mem0 2026）发现原设计有 4 处真实风险，已有论文证据：

- Trigger 设计反了：业界全部用 idle-based，原设计用 active-based —— 用户问完立刻抢 ollama
- 缺 freshness verify reminder：A-MEM 论文 + 2510.02373 都明确警告 self-reinforcing error cycle，Claude Code 的标杆解法是每次读 body 都附 age + verify 提示
- 缺 signal gate：Codex Phase 1 用 570 行 prompt 教模型"默认返回空"——原设计是正面引导（鼓励写），不是负面引导（默认不写）
- 缺 always-loaded INDEX：Recall agent 不知道 memory 目录里有什么文件存在，全靠 grep 撞，碰不到关键字就找不到记忆

**为什么是现在写**：实机闭环 RP-1/2/3 还没跑完，但本 spec 改动**纯设计层**（system prompt 调整 + trigger 阈值 + handler 响应字段 + 一个新 INDEX 文件），不依赖 baseline 数据。RP-3 baseline 出来后可以反向校准本 spec 的具体阈值（例如 idle 30min vs 60min），但**结构性改动不需要等**。

---

## 1. 不可妥协原则（继承）

> **写入时只存事实；语义判断只在 agent 调用工具回答时由模型完成。**

本 spec 的 4 处增量改动严格遵守：

- **Trigger 改动（§3.1）**：纯事实数字（idle 时间、累积 token、md 文件大小）—— 不打 "user is idle / busy / focused" 任何语义标签
- **Freshness reminder（§3.2）**：handler 响应里加的是**机械事实**（mtime → age_days、文件路径、ULID），不打"这条记忆重要 / 过期 / 可疑"
- **Signal gate（§3.3）**：纯 prompt 改动，所有判断"值不值得记"都在 Curator 模型 ReAct 内做，代码不参与
- **INDEX 重建（§3.4）**：纯机械化（path + 文件首行 description + mtime），代码不读 md 内容做总结

CI `FORBIDDEN_FIELDS` 扫描覆盖本 spec 新增字段：`freshness_reminder` / `age_days` / `idle_secs` / `staleness_index` 仅作为**事实数字字段**出现；任何把它们加 "_score" / "_priority" / "_importance" 后缀的尝试都违规。

---

## 2. Current Truth（基于真实代码 + 业界对照）

### 2.1 原设计的 trigger 实现（已落盘代码）

来自 `cozmio/src-tauri/src/memory_curator/trigger_monitor.rs`：

```rust
// 当前优先级顺序：feedback > trace tokens > md size
1. UserFeedback (thumbs_down / follow_up) → fire
2. pending_trace_tokens > 5000        → fire (TRIGGER_TRACE_TOKEN_THRESHOLD)
3. any md file > 8000 tokens          → fire (TRIGGER_MEMORY_FILE_TOKEN_THRESHOLD)

debounce: 距离 last_run_ts_ms < 300s → 跳过
tick: 每 60s 一次
```

**问题**：跑这一轮 trigger 检查时**完全不看用户当前在不在用 Recall**。用户问完一个问题、trace 累积刚过 5000 tokens 的瞬间，Curator 立刻抢 ollama —— 但用户最可能就在这一刻问下一个相关问题。

虽然 model_call_coordinator 已经把 Curator 设成 `Low + allow_wait=false`（被 Critical 抢占就立刻跳过），但跳过本身也是 **wasted work**：Curator 已经准备好了 ReAct 提示、读了 trace，结果 acquire 失败什么都没干，下一次 60s tick 又要重做。这不是 priority 队列能解决的，是 **trigger 时机本身错了**。

业界对照：

- **Codex Phase 1**：sessions 进入 idle ≥ 6 小时之后才启动 extraction。`min_rollout_idle_hours = 6` 是配置常量
- **Letta sleep-time agent**：明确叫 "sleep-time"——agent 不工作时才跑（async background task，主 agent 共享 memory block）
- **Claude Code**：用户在场就**同步**写（live agent 自己写），用户不在场不跑后台合并
- **Hermes**：snapshot 在 session start 冻结，**整个 session 不重新合并**

四家都用 idle 触发或 session-end 触发，**没有一家用"trace 累积量"作为主触发**。

### 2.2 原设计的 read_memory / grep_memory 响应（已落盘代码）

来自 `cozmio/src-tauri/src/memory_curator/http_handlers.rs::read_memory_handler`：

```rust
match storage::read_md(&paths, &q.path) {
    Ok(content) => Json(ReadMemoryResponse {
        path: q.path,
        content,    // ← 只返回 path + 文件内容
    }),
}
```

**问题**：响应里只有 `path` + `content` 两个字段。Recall agent 读到一份 6 个月前写的"用户偏好 Rust"，没有任何信号告诉它这条记忆**已经 178 天没动过**了。

A-MEM 论文（[arXiv:2502.12110](https://arxiv.org/abs/2502.12110v4)）+ A-MemGuard（[arXiv:2510.02373](https://arxiv.org/html/2510.02373)）都明确指出 self-reinforcing error cycle 是 agent memory 系统**最严重**的失效模式：错记忆被反复引用反而权重越积越高。

业界对照：

- **Claude Code**：每次 Read tool 读 memory body 时，自动附加 `<system-reminder>` 块，文本含 "This memory is N days old. Memories are point in time observations, not live state. Verify before asserting."（age in days **每次读时动态计算**）
- **Codex**：通过 usage_count + last_usage 在 SQLite 跟踪，30 天没用就从 Phase 2 selection 掉出
- **Hermes**：无 freshness 防御 —— 在小用户量场景下能撑，长期会坏

Cozmio 当前 0 防御。这是 1-2 年后产品坏掉的根因。

### 2.3 原设计的 Curator system prompt（已落盘）

来自 `cozmio/src-tauri/src/memory_curator/prompts/system.md`：

```
【飞轮 5 步——你应在 ReAct 中自然涌现】
1. 写入新记忆：发现一个值得记的事实/决定/教训 -> 调 write_memory
2. 发现新证据更新：grep_memory 看到旧 md 与本次 trace 有相关内容 -> 在原 md 上 write_memory（同路径，operation=update）添加新证据
3. 发现冲突标记过期：trace 显示用户改主意了 -> 调 supersede_memory，把旧 md 标 superseded_by:<新路径>，写新 md
4. 反复使用升级 skill：grep 时发现某条 facts/ 已被 Recall 引用过多次 -> 写一份对应的 procedures/ 提炼出 "下次怎么做"
5. 自纠错：trace 中 user_feedback=thumbs_down 与某条 md 相关 -> supersede 那条 md，留下 reason
```

**问题**：这是**正面引导**（鼓励写），缺乏**负面引导**（默认不写）。

业界对照：

- **Codex Phase 1 prompt**：开头 NO-OP / MINIMUM SIGNAL GATE 写满**570 行**，核心是 "Will a future agent plausibly act better because of what I write here? If NO, return all-empty fields exactly: `{rollout_summary:'', rollout_slug:'', raw_memory:''}`"
- **Hermes**：通过 char cap 强制 trim（满了写不下逼模型自行 consolidate）
- **Claude Code**：prompt 里明确列 "Do NOT save: trivial corrections that apply to one task only / facts already obvious from the codebase / user statements likely to flip in the next session / duplicates"

Cozmio 当前没有 NO-OP gate。后果是 md 目录被噪音淹没（用户随便聊一句也写、临时事实也写、显然 / 常识也写）。

### 2.4 原设计的 Recall system prompt 不知道 memory 有什么

来自 `cozmio/src-tauri/src/recall_agent/prompts/system.md`：

```
【你能用的工具】
- search_ocr, list_segments, read_segment, get_screenshot, get_neighbors
- read_memory(path)
- grep_memory(query, type_filter?)
```

**问题**：Recall agent 不知道 `~/.cozmio/memory/` 目录下**有什么文件**。用户问 "我之前讨论过 Rust async 的什么决定"，agent 必须先 grep "Rust async" 才能找到——但如果 md 文件用的关键词是"tokio task"，grep 命中失败，记忆永远找不到。

业界对照（这是三家最一致的设计）：

- **Claude Code**：`MEMORY.md` 索引**永远在 system prompt**，每条只有"文件名 + description 一行"，硬截断 200 行，body 通过 Read tool lazy load
- **Codex**：`memory_summary.md` 5K token 上限，永远在 developer prompt
- **Hermes**：`MEMORY.md` + `USER.md` 都 always-loaded（带 char% 进度条让模型自我意识到 budget）

三家**完全一致**：always-loaded index → lazy body load。Cozmio 当前 0 实现。

---

## 3. RP 列表（4 个增量改动）

| RP | 名称 | 文件触及 | 估时 | 依赖 |
|---|---|---|---|---|
| RP-V2-1 | Trigger 改 idle-based + 上限保护 | `memory_curator/trigger_monitor.rs` + `memory_curator/schema.rs` | 1d | 无 |
| RP-V2-2 | read_memory / grep_memory 响应加 freshness reminder | `memory_curator/http_handlers.rs` + `memory_curator/storage.rs` + `recall_agent/prompts/system.md` | 0.5d | 无 |
| RP-V2-3 | Curator system prompt 加 NO-OP GATE | `memory_curator/prompts/system.md` + `memory_curator/reactor.rs` 验证 | 0.5d | 无 |
| RP-V2-4 | INDEX.md 自动重建 + Recall always-load | `memory_curator/storage.rs` + `recall_agent/session.rs::build_system_prompt_for_send` + `recall_agent/prompts/system.md` | 1d | 无 |

4 个 RP **互不阻塞**，可全部并行。但建议落地顺序：RP-V2-1 → RP-V2-3 → RP-V2-2 → RP-V2-4（先治触发器和写入门槛，再治读取防御和索引）。

---

## RP-V2-1: Trigger 改 idle-based + 上限保护

### 目标

把 Curator 的触发时机从"trace 一累积就跑"改为"用户停下来才跑"。同时保留**上限保护**（trace 暴涨情况下不能让 Curator 永远等下去）。

### Current Truth

`memory_curator/trigger_monitor.rs::check_triggers` 当前 3 条触发器（feedback / trace tokens / md size）任一为真即 fire。debounce 仅看"距离上次 Curator 跑结束"，**不看用户当前是否在跑 Recall**。

### Implementation Shape

#### 决策（已锁）：双触发器模型 + idle 门控

新增 1 个**事实信号**：`idle_secs_since_last_recall`。

```rust
/// 距离最后一次 Recall SessionEnd 事件的秒数。
/// 实现：扫 recall_paths.traces_dir/<date>/*.jsonl，找最新的 SessionEnd 事件，
/// 取它的 ts_ms，跟当前时间作差。
/// 如果今天没有任何 SessionEnd（用户从未用过 Recall 或正在用），返回 None。
pub fn idle_secs_since_last_recall(recall_paths: &RecallAgentPaths) -> Option<u64>;
```

**新触发条件**（三档）：

```rust
const IDLE_THRESHOLD_SECS: u64 = 1800;        // 30 分钟
const TRIGGER_TRACE_TOKEN_THRESHOLD: u64 = 5_000;   // 不变
const HARD_LIMIT_TRACE_TOKEN: u64 = 50_000;         // 上限保护
const TRIGGER_MEMORY_FILE_TOKEN_THRESHOLD: u64 = 8_000;  // 不变
const TRIGGER_DEBOUNCE_SECS: u64 = 300;       // 不变（debounce 仍然是"上次跑完到现在"）

pub fn check_triggers_v2(ctx: &TriggerContext, recall_paths: &RecallAgentPaths)
    -> Option<TriggerReason>
{
    // 1. 上限保护：trace 累积超 50k tokens，不管用户在不在用，强制跑
    let pending = pending_trace_tokens(ctx).unwrap_or(0);
    if pending > HARD_LIMIT_TRACE_TOKEN {
        return Some(TriggerReason::TraceHardLimit { tokens: pending });
    }

    // 2. 严重问题立刻处理：thumbs_down 触发不等 idle
    //    （理由：用户明确反对的记忆越早纠正越好；这是 self-correct 路径）
    if has_pending_critical_feedback(ctx) {
        return Some(TriggerReason::CriticalFeedback);
    }

    // 3. 普通触发：必须 idle ≥ 30 分钟
    let idle = match idle_secs_since_last_recall(recall_paths) {
        Some(s) => s,
        None => 0,  // 没有 SessionEnd 等于"正在用" or "从未用"，不算 idle
    };
    if idle < IDLE_THRESHOLD_SECS {
        return None;  // 用户最近在用，等
    }

    // 4. idle ≥ 30 分钟且有累积 trace
    if pending > TRIGGER_TRACE_TOKEN_THRESHOLD {
        return Some(TriggerReason::TraceAccumulatedAfterIdle {
            tokens: pending,
            idle_secs: idle,
        });
    }

    // 5. idle ≥ 30 分钟且有过大 md 文件
    if let Some((path, tokens)) = oversized_memory_file(ctx).ok().flatten() {
        return Some(TriggerReason::MemoryFileOversized { path, tokens });
    }

    None
}
```

`TriggerReason` 新增两个 variant（schema.rs）：

```rust
pub enum TriggerReason {
    // 已有
    UserFeedback { kind: String },
    TraceAccumulated { tokens: u64 },         // ← 标记为 deprecated，新代码不再生成
    MemoryFileOversized { path: String, tokens: u64 },

    // 新增
    TraceAccumulatedAfterIdle { tokens: u64, idle_secs: u64 },
    TraceHardLimit { tokens: u64 },
    CriticalFeedback,                          // 取代部分 UserFeedback 路径
}
```

`UserFeedback` variant 保留兼容性，但 `check_triggers_v2` 只生成 `CriticalFeedback`。Ledger 反序列化两种都能读。

#### 边界情况

- **用户从未用过 Recall**：`idle_secs_since_last_recall` 返回 None；Curator 一开始也没什么 trace 可消费，自然不跑。等用户第一次用完 + 30 分钟，再开始
- **用户白天连续用 8 小时不停**：Curator 永远等不到 idle window；trace 涨到 50k tokens 时 HARD_LIMIT 兜底
- **用户晚上睡了 8 小时**：第一次 60s tick 检测到 idle = 28800s，触发；之后 debounce 300s 防止连跑

### 测试要求

`trigger_monitor.rs` 加单测：

```rust
#[test]
fn idle_below_threshold_does_not_fire_trace() { /* ... */ }

#[test]
fn idle_above_threshold_fires_trace_accumulated() { /* ... */ }

#[test]
fn hard_limit_fires_regardless_of_idle() { /* ... */ }

#[test]
fn critical_feedback_fires_regardless_of_idle() { /* ... */ }

#[test]
fn idle_secs_since_last_recall_returns_none_when_no_sessionend() { /* ... */ }
```

### Key Path Tracing

```
trigger_monitor 60s tick
  → check_triggers_v2
    ├─ pending_trace_tokens (扫 trace dir)
    ├─ has_pending_critical_feedback (扫 trace 找 thumbs_down)
    ├─ idle_secs_since_last_recall (扫 recall traces_dir 找最新 SessionEnd)
    └─ oversized_memory_file (扫 memory dir 文件大小)
  ↓
返回 Option<TriggerReason>
  ↓
debounce_ok (300s 不变)
  ↓
spawn Curator agent
```

### 完成标志

- `cargo test -p cozmio memory_curator::trigger_monitor` 全过（含 5 个新测试）
- `verification/last_result.json` 含一段 `idle_trigger_validation` 描述实测：让一台机器跑 Recall 一段时间→等 35 分钟→看 cozmio.log 有 `[memory_curator] trigger fired: TraceAccumulatedAfterIdle { idle_secs: 21NN }`

### 自我审查（A-F）

- A. 改动数量：2 个文件（trigger_monitor.rs + schema.rs）
- B. 决策已锁：30min idle 阈值 + 50k hard limit + thumbs_down 立刻触发
- C. 不破坏现有：debounce 不变；UserFeedback variant 保留兼容
- D. 不引入语义字段：idle_secs / TraceHardLimit / CriticalFeedback 都是事实
- E. 测试覆盖：5 个新单测 + 实机验证
- F. 用户体验：用户问下一个问题时 Curator 不再抢 ollama；用户睡觉时 Curator 自然合并

---

## RP-V2-2: read_memory / grep_memory 响应加 freshness reminder

### 目标

任何 agent（Recall 或未来其他 agent）通过 read_memory / grep_memory 拿到 md 内容时，**响应里自动包含**这条记忆的 age + verify 提醒。这是结构性防御 self-reinforcing error cycle。

### Current Truth

`memory_curator/http_handlers.rs::read_memory_handler` 当前响应只有 `path` + `content`。`grep_memory_handler` 响应只有 `hits` + `count`，hits 元素只有 `path` / `matched_lines` / `evidence_refs_count` / `status` / `modified_at`。

### Implementation Shape

#### 决策（已锁）：freshness_reminder 是机械化字符串字段

`memory_curator/storage.rs` 加：

```rust
/// 计算一份 md 文件的 freshness reminder 字符串（机械化）。
/// 完全不读 md 内容，只看 mtime + path。
pub fn build_freshness_reminder(rel_path: &str, age_days: u64, kind: ReminderKind) -> String {
    let kind_hint = match kind {
        ReminderKind::Behavioral => {
            "Behavioral rules (preferences/lessons) apply directly without verification."
        }
        ReminderKind::Factual => {
            "Factual claims (file paths, function names, system state, user circumstances) \
             may be stale. Verify against current state before asserting."
        }
        ReminderKind::Decision => {
            "Decisions reflect what was decided at write time. \
             User may have changed their mind. Confirm if recent answer must follow this."
        }
    };
    format!(
        "This memory ({}) is {} days old. {}",
        rel_path, age_days, kind_hint
    )
}

/// 按 6 类目录前缀机械分类（不打语义标签——这是路径事实）。
pub enum ReminderKind {
    Behavioral,  // preferences/, lessons/
    Factual,     // facts/, procedures/
    Decision,    // decisions/, open_questions/
}

pub fn classify_path(rel_path: &str) -> ReminderKind {
    if rel_path.starts_with("preferences/") || rel_path.starts_with("lessons/") {
        ReminderKind::Behavioral
    } else if rel_path.starts_with("decisions/") || rel_path.starts_with("open_questions/") {
        ReminderKind::Decision
    } else {
        ReminderKind::Factual
    }
}
```

`http_handlers.rs::ReadMemoryResponse` 加字段：

```rust
#[derive(Serialize)]
pub struct ReadMemoryResponse {
    pub path: String,
    pub content: String,
    pub age_days: u64,
    pub freshness_reminder: String,
}
```

`GrepMemoryResponse.hits` 每条加 `age_days` + `freshness_reminder`。Hits 已经有 `modified_at` 字段，age 直接 `(now - modified_at).days()`。

#### Recall system prompt 增加一句

`recall_agent/prompts/system.md` 末尾追加：

```
【处理 read_memory / grep_memory 响应的 freshness_reminder】
当你收到 read_memory 或 grep_memory 的响应时，注意每条记忆都附带 age_days 和
freshness_reminder 字段：
- Behavioral 类（preferences / lessons）：可以直接套用，无需额外验证
- Factual 类（facts / procedures）：如果记忆中含具体路径、函数名、外部资源，
  在以此为依据回答之前，先用 search_ocr 或 read_segment 等工具查最新事实校对
- Decision 类（decisions / open_questions）：如果距今超过 30 天且要把它当成
  "用户当前立场"使用，告诉用户记忆来自 N 天前并请用户确认仍然有效

freshness_reminder 是事实提示，不是命令。怎么用由你判断。
```

### 测试要求

```rust
#[test]
fn read_memory_response_includes_age_and_reminder() { /* ... */ }

#[test]
fn classify_path_behavioral() { /* ... */ }

#[test]
fn classify_path_decision() { /* ... */ }

#[test]
fn classify_path_factual_default() { /* ... */ }

#[test]
fn freshness_reminder_text_includes_age_days_and_path() { /* ... */ }

#[test]
fn grep_memory_hits_include_age_days_per_hit() { /* ... */ }
```

### Key Path Tracing

```
Recall agent calls read_memory(path)
  → http GET /tools/read_memory?path=...
    → read_memory_handler
      ├─ storage::read_md (拿 content)
      ├─ fs::metadata (拿 mtime)
      ├─ classify_path (按 6 类前缀)
      └─ build_freshness_reminder
    ← Json(path, content, age_days, freshness_reminder)
  ← parsed body
↓
Recall agent system prompt 已经告知"处理 freshness_reminder"
↓
模型自己决定是直接用还是先 verify
```

### 完成标志

- 单测全过（6 个）
- 手动 curl `/tools/read_memory?path=preferences/...` 看响应含 `age_days` + `freshness_reminder` 字段
- bench 跑分增加一个 `freshness_handling` case（用一份 90 天前的 facts/ 类 md，问 agent 一个跟它矛盾的现状问题，看 agent 是否先 verify）

### 自我审查（A-F）

- A. 改动数量：3 个文件（storage.rs + http_handlers.rs + recall_agent/prompts/system.md）
- B. 决策已锁：3 类 ReminderKind 严格按目录前缀机械分类
- C. 不破坏现有：所有现有响应字段保留，只是 add 字段
- D. 不引入语义字段：`age_days` 是事实数字；`freshness_reminder` 是基于路径事实生成的固定模板字符串
- E. 测试覆盖：单测 + bench case
- F. 用户体验：agent 引用 6 个月前的"用户偏好"记忆时会自动告诉用户"这是 178 天前的记录，确认还有效吗"

---

## RP-V2-3: Curator system prompt 加 NO-OP GATE

### 目标

把 Curator 的 system prompt 从"鼓励写"改为"默认不写"。让模型在 ReAct 第一步就问自己"未来 agent 会因为这条记忆而表现更好吗"，不会就 abstain，不写 md。

### Current Truth

`memory_curator/prompts/system.md` 当前结构：
- 【你的工作】（描述任务）
- 【飞轮 5 步】（鼓励写 / 改 / 废 / 升级 / 自纠错）
- 【硬规则】（evidence_ref / 路径白名单 / 不打主观标签）
- 【6 类记忆的判断标准】
- 【md 文件的内部约定】
- 【supersede 半失败恢复】
- 【步数预算】
- 【你不允许做的】
- 【输出】

**缺**：第一步的 NO-OP gate。

### Implementation Shape

在【你的工作】之后、【飞轮 5 步】之前，**强行**插入【NO-OP GATE】段：

```markdown
【NO-OP GATE — 写入前必答】

ReAct 第一步前必须先答：未来 agent 会因为我这次写入而表现更好吗？

如果以下任一为真，**直接 abstain**，不要进入飞轮 5 步：
- 用户一次性的随机问题，没有持久 insight
  例：用户问"现在几点了"——这不是记忆素材
- 状态更新没有 takeaway
  例："跑了 eval"、"看了 log"——除非有具体结论
- 临时事实（live count / ephemeral output / 当下读数）
  例：当前内存占用、当前 commit hash——下次会变
- 显然 / 常识 / 跟项目 spec 已经说过的重复
- 没有新 artifact / 新 procedure / 新 postmortem 信号
- 没有用户偏好 / constraint 信号

如果以下任一为真，**值得记**：
- 稳定的用户操作偏好（"用户偏好 X 而不是 Y"）
- 高杠杆的 procedural 知识（流程、决定触发器、组织习惯）
- 用户环境的持久事实（团队成员、关键工具、长期项目代号）
- 用户明确的 thumbs_down + 你的纠错总结

**为未来用户时间优化**，不是为未来 agent 时间优化。

abstain 时，你的最后一轮输出格式：
```
ABSTAIN: <一句话原因，引用最相关的 trace 片段>
```
不要写 md，不要 supersede 任何东西。
```

### Reactor 验证（防止模型忽略 gate）

`memory_curator/reactor.rs` 在 ReAct 完成后，做一次 **post-hoc check**：

```rust
// 如果本轮 ReAct 没产生任何 write_memory / supersede_memory 调用，
// 但产生了 ≥ 5 步的工具调用（说明模型真的探索了 trace），
// 应该把这次记为 "abstain (no-op gate)"，写入 ledger 而不是写入 memory。
//
// 注意：这不是惩罚，是把 abstain 也当作正面结果记录下来。
// Codex 把 succeeded_no_output 当作正常的 outcome（不是失败）。
if actions.is_empty() && total_steps >= 1 {
    let entry = ConsumptionLedgerEntry {
        outcome: Outcome::AbstainNoOp,
        ...
    };
    ledger::append(paths, &entry)?;
}
```

`Outcome` enum 加新 variant `AbstainNoOp`（schema.rs）。Ledger 后续可以统计 `abstain_rate = AbstainNoOp / total_runs`，业界 Codex 把这个比例当作系统健康度指标（rate 太低说明 prompt 太鼓励写）。

### 测试要求

```rust
#[test]
fn system_prompt_contains_no_op_gate_section() {
    let p = build_curator_system_prompt();
    assert!(p.contains("NO-OP GATE"));
    assert!(p.contains("默认不写"));
    assert!(p.contains("ABSTAIN:"));
}

#[test]
fn system_prompt_no_op_gate_appears_before_flywheel() {
    let p = build_curator_system_prompt();
    let gate_pos = p.find("NO-OP GATE").unwrap();
    let flywheel_pos = p.find("飞轮 5 步").unwrap();
    assert!(gate_pos < flywheel_pos);
}

#[test]
fn outcome_abstain_no_op_serializes_distinctly() { /* ... */ }
```

### 完成标志

- 3 个新测试通过
- 手动 review system.md 含 NO-OP GATE 段
- 跑一次 Curator（实机或 fixture），看 ledger 是否能正确记录 AbstainNoOp（拿一份"用户问了一个一次性问题"的 fake trace 喂进去，期望 ledger 末尾是 AbstainNoOp）

### 自我审查（A-F）

- A. 改动数量：3 个文件（prompts/system.md + reactor.rs + schema.rs）
- B. 决策已锁：NO-OP gate 在第一步、ReAct 完成后做一次 post-hoc check
- C. 不破坏现有：现有飞轮 5 步段保留；ledger schema 仅 add variant，旧 entries 仍能反序列化
- D. 不引入语义字段：abstain_rate 是计数事实，不是质量评分
- E. 测试覆盖：单测 + 手动 fixture 验证
- F. 用户体验：md 目录不再被噪音淹没；agent 调 grep_memory 命中率随时间反而上升（信噪比改善）

---

## RP-V2-4: INDEX.md 自动重建 + Recall always-load

### 目标

让 Recall agent **不调 grep 就知道** memory 目录里有什么文件。Claude Code / Codex / Hermes 三家共识方案。

### Current Truth

`~/.cozmio/memory/` 目录结构（已落盘）：

```
memory/
├── decisions/
├── lessons/
├── preferences/
├── procedures/
├── facts/
└── open_questions/
```

每个目录下散落 md 文件。当前没有任何 index 文件。Recall agent 只知道 6 类目录的存在（system prompt 写死），不知道目录下有什么具体文件。

### Implementation Shape

#### 决策（已锁）：INDEX.md 由 Curator 在每次 write/supersede 后自动重建

##### INDEX.md 格式（机械化生成，**不读 md 内容做总结**）

```markdown
# Memory Index (auto-generated, do not edit)
Generated: <ISO 8601 timestamp>
Total files: <N>

## decisions/
- [decisions/2026-05-21-screen-memory.md] — <md 第一行去掉 "# "，截断到 80 字符> · 5d
- [decisions/2026-05-15-architecture.md] — ... · 14d (superseded_by:decisions/2026-05-22-...)

## lessons/
- ...

## preferences/
- ...

## procedures/
- ...

## facts/
- ...

## open_questions/
- ...
```

每行格式严格：`- [<path>] — <description> · <age>d` 或附 ` (superseded_by:<new-path>)`。

description 来源：md 文件**第一行**（如果以 `# ` 开头则去掉 `# `；否则取第一行原文截断到 80 字符）。这是机械化提取，不调模型。

##### 实现

`memory_curator/storage.rs` 加：

```rust
/// 扫所有 6 类目录下的 md 文件，按目录分组，每条提取首行 description + age_days。
/// 严格按目录前缀分组——不读文件内容做语义总结。
/// 写到 <memory_root>/INDEX.md。
pub fn rebuild_index(paths: &CuratorPaths) -> Result<(), StorageError>;
```

`memory_curator/reactor.rs` 在 ReAct 结束、有 write/supersede 动作发生时，调一次 `rebuild_index`。如果只是 abstain 或纯读，不调（INDEX 不变）。

如果 INDEX.md 生成后**超过 200 行**（业界共识硬上限），rebuild_index 返回 `Err(StorageError::IndexTooLarge { line_count })`，Curator 把这件事记到 ledger 让下一轮看到——下一轮 Curator system prompt 自动追加一段提示"INDEX 已超过 200 行，请优先 supersede 旧记忆"。

##### Recall agent 加载 INDEX

`recall_agent/session.rs::build_system_prompt_for_send` 增加：

```rust
pub fn build_system_prompt_for_send(curator_memory_root: &Path) -> String {
    // ... 原有逻辑 ...
    let index_path = curator_memory_root.join("INDEX.md");
    let index_content = std::fs::read_to_string(&index_path)
        .unwrap_or_else(|_| "(no memory index yet — use grep_memory to discover)".to_string());

    let truncated = if index_content.lines().count() > 200 {
        // 跟 Claude Code 同款 truncation
        let head: String = index_content.lines().take(200).collect::<Vec<_>>().join("\n");
        format!("{}\n... (truncated at 200 lines; use grep_memory for full search)", head)
    } else {
        index_content
    };

    template
        .replace("{{MAX_STEPS}}", &MAX_STEPS.to_string())
        .replace("{{NOW_RFC3339}}", &rfc3339)
        .replace("{{NOW_UNIX_MS}}", &unix_ms)
        .replace("{{NOW_TZ_OFFSET}}", &tz_offset)
        .replace("{{MEMORY_INDEX}}", &truncated)
}
```

`recall_agent/prompts/system.md` 加占位符 + 提示：

```markdown
【已存在的长期记忆（INDEX）】

下面是 Curator 维护的记忆索引，告诉你目录下有哪些 md 文件。
读 body 用 read_memory(path)，搜内容用 grep_memory(query)。
如果用户问的事跟下面任何一条 description 相关，先读 body 再答。

{{MEMORY_INDEX}}
```

### 测试要求

```rust
#[test]
fn rebuild_index_groups_by_top_level_dir() { /* ... */ }

#[test]
fn rebuild_index_extracts_first_line_as_description() { /* ... */ }

#[test]
fn rebuild_index_strips_leading_hash() { /* ... */ }

#[test]
fn rebuild_index_truncates_description_to_80_chars() { /* ... */ }

#[test]
fn rebuild_index_marks_superseded_files() { /* ... */ }

#[test]
fn rebuild_index_returns_err_when_over_200_lines() { /* ... */ }

#[test]
fn build_system_prompt_substitutes_memory_index() { /* ... */ }

#[test]
fn build_system_prompt_truncates_oversized_index() { /* ... */ }
```

### Key Path Tracing

```
Curator ReAct 完成
  ├─ 没有 write/supersede 调用 → INDEX 不变
  └─ 有调用
     → storage::rebuild_index
       ├─ 扫 6 类目录的 *.md
       ├─ 每个文件读 fs::metadata + 读首行
       ├─ classify_path 决定分组
       └─ 写 INDEX.md（atomic .tmp + rename）
     → 如果 line_count > 200 → ledger 记 IndexOverflow

下一次 Recall send()
  → build_system_prompt_for_send
    └─ 读 INDEX.md → 替换 {{MEMORY_INDEX}}
  → 模型 system prompt 含 always-loaded index
  → 用户问问题
  → 模型直接看 index 知道有哪些 md，不需要先 grep
  → 如果 description 命中相关性，直接 read_memory(path)
```

### 完成标志

- 8 个新单测全过
- 实机：
  1. Curator 跑一次（fixture 或真），看 `memory/INDEX.md` 生成且格式合法
  2. Recall agent 启动，看 cozmio.log 含 `[recall_agent] system prompt loaded with N-line memory index`
  3. trace 文件里 `system` 消息含 INDEX 内容

### 自我审查（A-F）

- A. 改动数量：4 个文件（storage.rs + reactor.rs + recall_agent/session.rs + recall_agent/prompts/system.md）
- B. 决策已锁：INDEX 路径 / 200 行 cap / 80 字符 description 上限 / 6 类硬分组
- C. 不破坏现有：6 类目录结构不变；read_memory / grep_memory 协议不变
- D. 不引入语义字段：description 是文件首行原文截断；age_days 是 mtime 计算；不打"重要 / 主题"标签
- E. 测试覆盖：8 个单测 + 实机 trace 验证
- F. 用户体验：Recall agent 命中长期记忆的概率显著提升；md 文件多了之后用户也能 cat INDEX.md 看自己的"记忆全景"

---

## 4. 落地顺序

```
RP-V2-1 ─┐
RP-V2-2 ─┤── 4 个 RP 全部并行（互不冲突）
RP-V2-3 ─┤
RP-V2-4 ─┘

但建议串行 review：
   先 RP-V2-1 (治病：触发器反了)
   再 RP-V2-3 (治病：写入门槛)
   再 RP-V2-2 (加防御：读取 freshness)
   再 RP-V2-4 (加能力：always-load INDEX)
```

每个 RP 完工时用 `verification-before-completion` skill 跑各自的"完成标志"。

---

## 5. Risk → Detection 映射

| 风险 | 何时暴露 | Detection |
|---|---|---|
| RP-V2-1 idle 阈值太长，Curator 几天不跑 | feature_list.json `last_curator_run` 超过 7 天 | 加监控 metric `seconds_since_last_curator_run`，超过 86400 报 warn |
| RP-V2-1 idle 阈值太短，仍抢 Recall | bench 跑分 evidence_grounding 不升反降 | RP-3 baseline 跑后看 ollama 抢占冲突日志 |
| RP-V2-2 freshness 文案被模型当成"必须 verify"，每次都 search_ocr | bench latency p95 显著上升 | 监控 `tool_call_count_per_session` 是否暴涨 |
| RP-V2-2 ReminderKind 分类错（preferences 标 Factual） | 用户行为偏好被当事实查证，每次都浪费 ollama | 单测 + manual 6 类样本 |
| RP-V2-3 模型忽略 NO-OP gate，照写 | abstain_rate < 5% | ledger 监控；rate 太低就强化 prompt |
| RP-V2-3 模型 over-abstain，什么都不写 | abstain_rate > 80% | 同上反向 |
| RP-V2-4 INDEX 超 200 行 | rebuild_index 返回 Err | ledger 记 IndexOverflow，Curator 下一轮自动 supersede |
| RP-V2-4 INDEX 注入太长拖累 prompt cache | Recall 调用成本上涨 | 监控 prompt_eval_count 增量；超过 500 token 算 INDEX 太大 |

---

## 6. 口子词扫描清单

执行者完成所有 RP 后跑：

```powershell
$forbidden = @('importance', 'is_oscillating', 'is_focused', 'just_arrived',
               'last_switch_direction', 'stuck', 'task_stage', 'user_intent',
               'workspace_hint', 'urgency', 'auto_remember_model_output',
               # 本 spec 新增的反禁词：上面的 RP 字段不能加 _score / _priority / _importance
               'idle_score', 'idle_priority',
               'staleness_score', 'staleness_priority',
               'reminder_importance', 'index_priority',
               'memory_value', 'memory_quality_score')
foreach ($w in $forbidden) {
    $hits = git diff --name-only HEAD~..HEAD | ForEach-Object {
        Select-String -Path $_ -Pattern $w -SimpleMatch -ErrorAction SilentlyContinue
    }
    if ($hits) { throw "FORBIDDEN WORD '$w' in your diff" }
}
```

---

## 7. 自我审查（spec 层面 A-F）

- A. **每个 RP 可独立交付**：✅ 4 个 RP 物理上不同函数 / 不同文件 / 不同协议字段
- B. **没给执行者留决策熵**：每个 RP 都给死阈值（30min / 50k / 200 行 / 80 字符）+ 文件:行 + expected outcome
- C. **可并行**：4 个 RP 完全互相独立，没有依赖箭头
- D. **不改 spec 既有概念**：原 Curator spec §0/§2/§4/§5/§9 全部生效；本 spec 是增量
- E. **挂得上 flywheel**：每 RP 完工都更新 verification/last_result.json + claude-progress.txt
- F. **整体闭环**：4 个 RP 落地后，跑一次 bench 应该看到 evidence_grounding 维度（"agent 引用的 evidence 是否还有效"）显著改善

---

## 8. 完成标准

- [ ] RP-V2-1: idle-based trigger 落地 + 5 个新单测 + 实机验证 30min idle 后真触发
- [ ] RP-V2-2: read_memory / grep_memory 响应含 age_days + freshness_reminder + 6 个新单测 + bench freshness_handling case
- [ ] RP-V2-3: NO-OP GATE 在 system prompt + 3 个新测试 + ledger 含 AbstainNoOp variant
- [ ] RP-V2-4: INDEX.md 自动重建 + always-loaded + 8 个新测试 + cozmio.log 含 index 加载证据
- [ ] §6 口子词扫描通过
- [ ] verification/last_result.json 含 `memory_curator_v2_hardening` 段
- [ ] feature_list.json 加 `MEMORY-CURATOR-V2-HARDENING` 条目
- [ ] claude-progress.txt 更新当前焦点
- [ ] git commit message 含 `[AGENTS.md]` 前缀（因为本 spec ≥ 2 个点）+ AGENTS.md 同步说明（如适用）

---

## 9. Out of Scope（明确不做的事）

- **不重写原 Curator spec** —— 本 spec 是增量
- **不改 Curator 的 5 个工具集合** —— read_trace / read_memory / grep_memory / write_memory / supersede_memory 不变
- **不改 6 类目录结构** —— decisions/lessons/preferences/procedures/facts/open_questions 不变
- **不改 evidence_ref 硬规则** —— `[frame_id:...]` / `[segment_id:...]` 仍然必填
- **不引入新 Tauri command** —— 全部走 agent_query_api HTTP
- **不引入新依赖** —— Cargo.toml 不动
- **不动 OCR / 实机闭环 RP-1/2/3** —— 那是另一份计划
- **不跑 baseline** —— RP-3 baseline 跑出来后可以反向校准本 spec 阈值，但本 spec 落地不依赖它

---

## 10. Glossary（本 spec 新词）

- **idle-based trigger**：基于"距离用户最后一次 Recall SessionEnd 的秒数"决定是否启动 Curator，对应 Codex `min_rollout_idle_hours` 模式
- **NO-OP gate**：Curator system prompt 第一步强制问"未来 agent 会因这条记忆变好吗"，不会就 abstain，对应 Codex Phase 1 prompt 的 minimum signal gate
- **freshness reminder**：read_memory / grep_memory 响应自动附带的 age_days + 按目录前缀生成的 verify 提示文本，对应 Claude Code `<system-reminder>` 包裹模式
- **INDEX.md**：Curator 在 memory_root 下机械化生成的"记忆全景"索引文件，每行 `[<path>] — <description 80 char> · <age>d`，最多 200 行，对应 Claude Code MEMORY.md / Codex memory_summary.md / Hermes 双文件 always-loaded 模式
- **abstain_rate**：Curator 跑 N 次中 outcome=AbstainNoOp 的比例，业界共识健康区间 30%-60%
- **self-reinforcing error cycle**：错记忆被反复引用反而权重越积越高（A-MEM / A-MemGuard 论文核心警告）
- **ReminderKind**：按目录前缀机械分类的 freshness 提示种类（Behavioral / Factual / Decision），不打语义标签

---

## 11. References（业界对照来源）

所有引用均改写归纳，未逐字引用，符合 30 字以下 verbatim 限制。

- [Nicolas Bustamante — Agent Memory Engineering (2026-05)](https://nicolasbustamante.com/blog/agent-memory-engineering) — Hermes / Codex / Claude Code 三家架构对照原文
- [Mem0 — State of AI Agent Memory 2026](https://mem0.ai/blog/state-of-ai-agent-memory-2026) — LoCoMo / LongMemEval / BEAM 评测体系
- [Augment Code — Agent Learning Flywheel](https://www.augmentcode.com/guides/agent-learning-flywheel) — execute → coach → distill → improve 四阶段
- [Claude Code Memory Systems: 6 Levels](https://www.mejba.me/blog/claude-code-memory-systems-six-levels) — Level 1-6 选型
- [A-MEM: Agentic Memory for LLM Agents](https://arxiv.org/abs/2502.12110v4) — Self-reinforcing error 研究
- [A-MemGuard: Proactive Defense Framework](https://arxiv.org/html/2510.02373) — 自纠错防御
- [Letta — Sleep-time Agents](https://docs.letta.com/guides/agents/architectures/sleeptime) — 双 agent / 共享 memory block 架构
- [EvoMemBench (2605.18421)](https://arxiv.org/abs/2605.18421) — 已存于 `docs/论文研究/`
- [ProAgentBench (2602.04482)](https://arxiv.org/abs/2602.04482) — 已存于 `docs/论文研究/`

---

## 12. Tier 锁定

本 spec 是 **Tier 2（锁定计划）**。

理由：
- 多 agent 协作（Curator + Recall 共享 INDEX.md / freshness reminder）
- 跨进程时序（trigger 改 idle-based 涉及 Curator 与 Recall 进程交互）
- schema/protocol 改动（ReadMemoryResponse / GrepMemoryResponse 加字段、TriggerReason / Outcome 加 variant）
- Curator system prompt 关键改动（NO-OP gate 影响每一次 Curator 运行）
- 执行 trace 闭环：必填，每个 RP 都有 ledger + verification 输出

不允许跳过任何 RP。任何 RP 不通过完成标志，整体 spec 不算落地。
