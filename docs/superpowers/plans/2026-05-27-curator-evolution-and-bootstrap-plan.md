# Curator 飞轮启动 + A-Mem 演化 + Dreaming 周期化 实施计划

Date: 2026-05-27
Type: 实施计划 (Tier 2 锁定)
Status: Drafted, awaiting user accept
Anchors:
- `docs/superpowers/specs/2026-05-27-world-anchor.md`（世界初衷）
- `docs/superpowers/specs/2026-05-25-bronze-silver-gold-anchor.md`（数据元设计）
- `docs/superpowers/specs/2026-05-26-mainline-wiring-anchor.md`（M1/M2/M3 三层证据）
- `docs/superpowers/specs/2026-05-27-amem-and-dreaming-engineering-mapping.md`（业界 + 学术对照）
- `docs/superpowers/specs/2026-05-21-memory-curator-design.md`（Curator v1 设计）

## Flywheel Bootstrap

读取并基于以下 flywheel 三件套：
- `claude-progress.txt`：Mainline Wiring Fixes PASS_STATIC_RUNTIME_PENDING (commit `c4424d6f`，6 of 7 in-scope WIREs landed)
- `feature_list.json`：current_task_id = `MAINLINE-WIRING-FIXES-2026-05-26`，状态 pass_static_runtime_pending
- `verification/last_result.json`：M3 runtime pending，等用户跑 cozmio.exe ≥10min

---

## 0. 这份计划是什么

把 reading note `2026-05-27-amem-and-dreaming-engineering-mapping.md` §5 提的 **4 条建议** 落成代码。

**当前真相**（从仓库实地核实）：

| 维度 | 现状 | 期望 |
|---|---|---|
| `~/.cozmio/memory/{decisions,facts,lessons,open_questions,preferences,procedures}/` | **6 个目录全 0 文件**（5/19 18:16 后 271 个 recall_traces 不算，那是只读 trace 备份） | 至少 1 份 bootstrap.md |
| Curator trigger（`schema.rs::TriggerReason`） | 5 个 variant：`TraceAccumulated` / `HighPriorityFeedback` / `MemoryFileOversized` / `TraceAccumulatedAfterIdle` / `TraceHardLimit` / `Manual` | 新增 2 个：`Bootstrap`（首次启动且 6 类目录全空）+ `NightlySchedule`（每日固定时段无条件醒来） |
| Curator 写 md（`storage.rs::write_md`） | 只接受 markdown content，无 frontmatter；无 link 字段；无 evolution_history | 写入时强制带 frontmatter（id / created / links / evolution_history） |
| 反向改写老 md | `supersede` 协议存在但只能"整篇换"，不能"改 metadata" | 新增 `update_neighbor_metadata` 路径，物理改老 md 的 frontmatter |
| Curator system prompt（`prompts/system.md`） | 只描述飞轮 5 步 + NO-OP gate；没有 A-Mem 风格的 evolution 决策 | 加 evolution 决策段：返回 `should_evolve` / `actions` / `suggested_links` / `neighbor_metadata_updates` |

**目标可观测产物**：

跑 cozmio.exe 30 分钟之内：
1. `~/.cozmio/memory/lessons/2026-05-27-cozmio-bootstrap.md` 出现（≥ 1 文件）
2. cozmio.log 出现 `[memory_curator] trigger fired: Bootstrap` 至少一次
3. Curator 第二次跑（idle 30 min 后再次 trigger），bootstrap.md 的 frontmatter 出现 `evolution_history` 一条新记录

---

## 1. 范围

### 1.1 在范围内（4 个 RP）

| RP | 对应 reading note 建议 | 解决的真问题 |
|---|---|---|
| RP-1 | §5.4 第一份 bootstrap.md | 6 个目录从 0 文件变成至少 1 文件，**打破 cold start 死锁** |
| RP-2 | §5.1 Curator 触发加 idle + nightly | 让 Curator 自主醒来，不靠 trace 阈值（DMN spontaneous + Anthropic Dreaming "scheduled"） |
| RP-3 | §5.2 + §5.3 frontmatter + 反向改老 md | 让 6 类 md 之间有真正的 link 网络（A-Mem Zettelkasten） |
| RP-4 | flywheel 三件套同步 + commit + verification 文档 | 闭合 mainline-wiring-anchor §4 的 M1+M2+M3 acceptance |

### 1.2 不在范围内

- 改 Recall Agent 行为（已被 `recall-agent-loop-tool-fault-anchor.md` 锁住）
- 改数据元设计 Bronze/Silver/Gold（不动）
- 改 fact_stream / screen_memory 采集层（不动）
- A-Mem 论文里的 vector retrieval（A-Mem 用 sentence-transformers + BM25；Cozmio 当前 Curator 不做向量检索，只做 grep_memory，**v1 不引入向量**）
- A-Mem 的 `consolidate_memories` lazy index rebuild（v1 不做，等真有 100+ md 再说）
- Anthropic Dreaming 的 "review vs autopilot" 用户审核机制（v1 默认 autopilot，不做用户 review）

---

## 2. 约束（不得违反）

### 2.1 元设计约束（项目铁律）

- **代码不允许过滤事实**（Bronze §2）
- **代码不允许造世界**（world-anchor §6.1）
- **代码不允许代替模型在场**（world-anchor §6.2）
- **失败比 fake-success 值钱**（recall-agent-loop-tool-fault-anchor §5.2）
- **不依赖用户使用负担**（用户 5/27 原话）

### 2.2 接线约束（mainline-wiring-anchor §4）

每个 RP 必须可观测验证：
- M1：master 有 commit
- M2：main.rs 真 spawn / Curator trigger 真触发
- M3：cozmio.log + 数据库 + md 文件有 fresh 时间戳产物

### 2.3 RP-1 bootstrap.md 的 frontmatter 必须是事实

bootstrap.md 的 content 部分**不能让代码合成"用户在做什么"**。content 只能含：
- 当前 timestamp（OS clock，事实）
- fact_stream 累计行数（DB COUNT，事实）
- screen_memory 累计帧/段数（DB COUNT，事实）
- 6 类 md 当前状态（filesystem stat，事实）
- 一句话静态文本（"我刚启动，还没有积累过经验"——这是模型也会同意的客观描述，不是代码合成的语义）

**禁止**：
- 不允许代码写 "用户当前在 X 应用做 Y"（语义合成）
- 不允许代码写 "用户最近主要使用 X 进程"（top-N 排序也是判断）
- 不允许代码写 "今日活跃时长 N 分钟"（"活跃"是判断）

---

## 3. RP-1：写第一份 bootstrap.md（cold start 死锁打破）

### 3.1 真问题

当前 `memory_curator/trigger_monitor.rs::check_triggers()` 5 个分支：

```
1. pending > 50_000 → TraceHardLimit
2. high_priority_feedback > 0 → HighPriorityFeedback
3. 以下需要 idle ≥ 30 min:
   3a. pending > 5_000 → TraceAccumulatedAfterIdle
   3b. md > 8_000 tokens → MemoryFileOversized
```

**6 类 md 全空 + Recall 几乎没人用 → 永远没 trace > 5_000 → 永远不触发**。

A-Mem `add_note` + Anthropic initializer agent 都解决同一个问题：**第一条节点必须显式构造**。

### 3.2 设计

新增 `TriggerReason::Bootstrap`，触发条件**纯机械**：

```rust
// schema.rs (新增 variant)
pub enum TriggerReason {
    // ... 已有 5 个 ...
    /// First-run bootstrap: all 6 memory dirs empty AND no curator run in ledger.
    /// Fires once per app lifetime (per data_dir). Idempotent via ledger check.
    Bootstrap,
}
```

```rust
// trigger_monitor.rs::check_triggers (在 check 1 之前插入 priority 0)

pub fn check_triggers(ctx: &TriggerContext) -> Option<TriggerReason> {
    // Priority 0: Bootstrap (highest priority, fires only once per lifetime).
    if all_memory_dirs_empty(ctx.paths) && ledger_is_empty(ctx.paths) {
        return Some(TriggerReason::Bootstrap);
    }

    // Priority 1-5: 已有逻辑不变 ...
}

fn all_memory_dirs_empty(paths: &CuratorPaths) -> bool {
    use crate::memory_curator::schema::MEMORY_DIR_NAMES;
    for dir_name in MEMORY_DIR_NAMES {
        let dir = paths.memory_root.join(dir_name);
        if !dir.exists() {
            continue;  // 目录不存在，视为空
        }
        // 任何 .md 文件存在 → 不空
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                if entry.path().extension().and_then(|e| e.to_str()) == Some("md") {
                    return false;
                }
            }
        }
    }
    true
}

fn ledger_is_empty(paths: &CuratorPaths) -> bool {
    crate::memory_curator::ledger::last_run_ts_ms(paths)
        .ok()
        .flatten()
        .is_none()
}
```

### 3.3 Bootstrap 触发后 reactor 怎么做

`reactor.rs::run_curator_once` 收到 `TriggerReason::Bootstrap` 时**走特殊路径**：

```rust
// reactor.rs

pub async fn run_curator_once(reason: TriggerReason, ...) -> Result<()> {
    if matches!(reason, TriggerReason::Bootstrap) {
        return run_bootstrap(paths, recall_paths, cozmio_version).await;
    }
    // 已有 ReAct 逻辑不变 ...
}

async fn run_bootstrap(
    paths: &CuratorPaths,
    recall_paths: &RecallAgentPaths,
    cozmio_version: &str,
) -> Result<()> {
    // 1. 收集纯机械事实（不调模型）
    let facts = collect_bootstrap_facts(paths, recall_paths)?;

    // 2. 写 bootstrap.md（lessons/ 目录，因为它是"我自己学到的第一件事"）
    let path = format!(
        "lessons/{}-cozmio-bootstrap.md",
        chrono::Local::now().format("%Y-%m-%d")
    );
    let content = render_bootstrap_md(&facts, cozmio_version);

    // 3. 直接走 storage::write_md (不经 ReAct)
    crate::memory_curator::storage::write_md(
        paths,
        &path,
        &content,
        crate::memory_curator::storage::WriteOp::Create,
    )?;

    // 4. 写 ledger 一行 BootstrapRun (新 RunRecord 类型)
    crate::memory_curator::ledger::append_run_record(paths, &RunRecord::Bootstrap {
        timestamp_ms: chrono::Utc::now().timestamp_millis(),
        bootstrap_md_path: path.clone(),
    })?;

    log::info!("[memory_curator] bootstrap completed, wrote {}", path);
    Ok(())
}
```

### 3.4 bootstrap.md 的内容（写死，不让代码自由发挥）

```markdown
---
id: <ulid>
created: 2026-05-27T...
type: bootstrap
links: []
evolution_history: []
---

# 我刚启动

我是 Cozmio Memory Curator。这是我第一次醒来。

我能看到的事实（Cozmio 启动时的客观状态）：

- 启动时间戳：<RFC3339 from OS>
- fact_stream 累计行数：<COUNT(*) from snapshots.jsonl>
- screen_memory.frames 累计：<COUNT(*) from screen_memory.db>
- screen_memory.segments 累计：<COUNT(*)>
- screen_memory.window_events 累计：<COUNT(*)>
- recall_traces 累计文件数：<dir count>
- 6 类 md 目录文件数：decisions=0 facts=0 lessons=0 open_questions=0 preferences=0 procedures=0
- Cozmio 版本：<from cozmio_version>

我目前不知道：
- 用户是谁
- 用户想做什么
- 哪些事情值得长期记忆

下一次我醒来时（idle ≥ 30 分钟），我会读 trace + 决定该不该 supersede 这份 bootstrap，或者添加 link 指向我学到的第一条 lesson。

**证据**：[frame_id:00000000000000000000000000]

**置信度**：1.0（这份 md 是机械生成的客观状态，不含语义判断）

**状态**：accepted
```

注意 evidence_ref 用 placeholder ULID 全 0。理由：bootstrap.md **没有真实 frame 引用**，但 storage.rs `write_md` 强制要求 ≥1 个 evidence_ref（`evidence_ref.rs` 验证）。修改方案二选一：

**方案 A**（推荐）：扩展 evidence_ref.rs 允许 placeholder ULID `00000000000000000000000000` 作为"bootstrap"标记

**方案 B**（次推荐）：bootstrap.md 走特殊 write 路径绕过 evidence_ref 验证

我推荐 **A** — placeholder ULID 仍然是机械事实（不是语义判断），且未来其他系统级 md（migration / consolidation marker）也能复用。

### 3.5 Implementation Shape

**改动文件清单**：

```
cozmio/src-tauri/src/memory_curator/
├── schema.rs                  +1 enum variant + 1 RunRecord variant
├── trigger_monitor.rs         +2 helper fn + 1 priority 0 check
├── reactor.rs                 +1 run_bootstrap fn + 1 collect_bootstrap_facts fn
├── storage.rs                 +1 render_bootstrap_md fn (or in reactor.rs)
├── evidence_ref.rs            +1 placeholder allow path
└── ledger.rs                  +1 BootstrapRun RunRecord variant
```

**新增测试**（cargo test --no-run 必须 pass）：

1. `bootstrap_trigger_fires_when_all_memory_dirs_empty_and_ledger_empty`
2. `bootstrap_trigger_does_not_fire_when_any_memory_dir_has_md`
3. `bootstrap_trigger_does_not_fire_when_ledger_has_runs`
4. `bootstrap_writes_md_to_lessons_dir_with_correct_filename`
5. `bootstrap_md_content_contains_all_required_facts`
6. `bootstrap_md_passes_evidence_ref_validation_via_placeholder`
7. `bootstrap_run_writes_ledger_entry`
8. `bootstrap_idempotent_does_not_run_twice` (run once, then check_triggers returns None)

### 3.6 RP-1 Acceptance（M1 + M2 + M3）

**M1（代码进 master）**：
- `git log master --since=2026-05-27 -- cozmio/src-tauri/src/memory_curator/` 输出包含 commit message 含 "bootstrap"
- `git status --short` 不含 dirty memory_curator 文件

**M2（运行时真被 spawn）**：
- `grep -n "Bootstrap" cozmio/src-tauri/src/memory_curator/trigger_monitor.rs` 命中 priority 0 检查
- 不在任何 `#[cfg(feature = "...")]` 块里

**M3（真有 fresh 产物）**：
- 跑 cozmio.exe 5 分钟内：
  - `cozmio.log` 出现 `[memory_curator] trigger fired: Bootstrap`
  - `cozmio.log` 出现 `[memory_curator] bootstrap completed, wrote lessons/2026-05-27-cozmio-bootstrap.md`
  - `~/.cozmio/memory/lessons/2026-05-27-cozmio-bootstrap.md` 文件存在且 size > 200 bytes
  - `~/.cozmio/memory_curator/ledger.jsonl` (or equivalent) 有一行 RunRecord::Bootstrap

### 3.7 Risk → Detection 映射

| 风险 | 检测 |
|---|---|
| `all_memory_dirs_empty` 误判（用户曾经手写过 md） | unit test `bootstrap_trigger_does_not_fire_when_any_memory_dir_has_md` 覆盖 |
| `ledger_is_empty` 误判（旧版 ledger 格式） | unit test 用真实 fixture ledger 测试，包括空、有 1 行、有多行 3 个 case |
| placeholder ULID `0000...` 被误认为 frame_id 后续被 grep 命中 | evidence_ref.rs 加 const `PLACEHOLDER_FRAME_ID` 用于明确标记+反向 grep_memory 时跳过 |
| Bootstrap 在 cargo test 环境意外触发 | tests 用 tempdir + isolated paths，与 prod data dir 不冲突 |
| Bootstrap 写 md 失败导致整个 Curator loop 崩溃 | run_bootstrap return Err 时 trigger_monitor 写 ledger fail entry，下次 tick 重试，不 panic |

### 3.8 口子词扫描（不允许命中）

执行者写代码时检查以下 0 命中：

- [ ] `bootstrap_md_content` 含 "用户在 X" / "用户做了 Y"（语义合成）
- [ ] `bootstrap_md_content` 含 "活跃 / 重要 / 最近主要"（评价词）
- [ ] `collect_bootstrap_facts` 调用 `model_client` / `recall_agent::provider`（绝不调模型）
- [ ] `run_bootstrap` 在任何路径上 `unwrap()`（panic-free）

---

（RP-2 / RP-3 / RP-4 在后续批次写入）


---

## 4. RP-2：Idle + Nightly Schedule Trigger（让 Curator 自主醒来）

### 4.1 真问题

当前 `trigger_monitor.rs::check_triggers()` **所有非紧急 trigger** 都依赖 `pending_trace_tokens > 5_000`。

实地测量（2026-05-27 fact_stream + screen_memory 真实状态）：
- recall_traces 271 个文件全部是 5/19 一次性集中跑出来
- 5/19 之后 5 天里 trace 增长几乎为零（用户没在 chat 面板用 Recall）
- consumption.jsonl 实时在写（cozmio.log 5/26 14:31-14:41 每 5 分钟 trigger fired），**但每次都是 ollama HTTP fail 而 abstain**
- 即使 WIRE-02 修了 ChatProvider trait（commit `08ada7e8`），用户没用 Recall = 没新 trace = 永远不超过 5_000 阈值

**根因**：trigger 设计**只考虑"用户用 Recall 后有 trace 要整理"**，没有 **"用户没用 Recall，但用户在用电脑"** 的场景。

按 reading note §5.1（Anthropic Dreaming "scheduled" + Nature 自由飞行 replay "idle 时无任务自发 replay"）：

> **agent 的整理工作不应该依赖 user input 量。**

### 4.2 设计

新增 2 个 TriggerReason variant：

```rust
// schema.rs

pub enum TriggerReason {
    // ... 已有 6 个（含 RP-1 新增的 Bootstrap）...

    /// User has been idle ≥ IDLE_DEEP_SECS (default 60min) AND there exists
    /// any unconsumed fact_stream / screen_memory activity worth reflecting.
    /// Fires regardless of trace token count.
    /// (DMN spontaneous thought + Nature 2025 自由飞行 replay)
    IdleReflection {
        idle_secs: u64,
        fact_stream_pending_rows: u64,
        screen_memory_pending_frames: u64,
    },

    /// Periodic schedule (nightly default 03:00 local time).
    /// Fires once per scheduled window regardless of activity.
    /// (Anthropic Dreaming "scheduled process")
    NightlySchedule {
        schedule_hour: u32,
        scheduled_at_ms: i64,
    },
}
```

新增 schema 常量：

```rust
// schema.rs

/// Deep idle threshold: trigger IdleReflection regardless of trace tokens.
/// Default 60 min — longer than IDLE_THRESHOLD_SECS (30 min) so we don't
/// double-trigger normal idle path.
pub const IDLE_DEEP_SECS: u64 = 3600;

/// Local hour at which nightly schedule fires (24h, 0-23). Default 03:00.
/// Configurable via config.json field `curator_nightly_hour` (Option<u32>).
pub const DEFAULT_NIGHTLY_HOUR: u32 = 3;

/// Window during which nightly trigger is eligible to fire (after schedule_hour).
/// Once fired, ledger.last_nightly_run_ts_ms tracks; won't re-fire same day.
pub const NIGHTLY_WINDOW_MINUTES: u32 = 60;
```

### 4.3 触发顺序（覆盖到 check_triggers）

```rust
pub fn check_triggers(ctx: &TriggerContext) -> Option<TriggerReason> {
    // Priority 0: Bootstrap (RP-1)
    if all_memory_dirs_empty(ctx.paths) && ledger_is_empty(ctx.paths) {
        return Some(TriggerReason::Bootstrap);
    }

    // Priority 1: TraceHardLimit (existing) — emergency
    let pending = pending_trace_tokens(ctx).unwrap_or(0);
    if pending > TRIGGER_TRACE_HARD_LIMIT {
        return Some(TriggerReason::TraceHardLimit { tokens: pending });
    }

    // Priority 2: HighPriorityFeedback (existing) — emergency
    if let Some(count) = pending_high_priority_feedback_count(ctx).ok().filter(|c| *c > 0) {
        return Some(TriggerReason::HighPriorityFeedback { count });
    }

    // Priority 3: NightlySchedule (NEW) — fires once per day at scheduled hour
    if let Some(scheduled_at_ms) = nightly_schedule_due(ctx.paths) {
        return Some(TriggerReason::NightlySchedule {
            schedule_hour: nightly_hour_from_config(),
            scheduled_at_ms,
        });
    }

    // Priority 4: IdleReflection (NEW) — deep idle + any activity exists
    let idle = idle_secs_since_last_recall(ctx.recall_paths).unwrap_or(0);
    if idle >= IDLE_DEEP_SECS {
        let fs_pending = fact_stream_pending_rows(ctx).unwrap_or(0);
        let sm_pending = screen_memory_pending_frames(ctx).unwrap_or(0);
        if fs_pending + sm_pending > 0 {
            return Some(TriggerReason::IdleReflection {
                idle_secs: idle,
                fact_stream_pending_rows: fs_pending,
                screen_memory_pending_frames: sm_pending,
            });
        }
    }

    // Priority 5-6: 已有逻辑不变
    if idle < IDLE_THRESHOLD_SECS {
        return None;
    }
    if pending > TRIGGER_TRACE_TOKEN_THRESHOLD {
        return Some(TriggerReason::TraceAccumulatedAfterIdle { tokens: pending, idle_secs: idle });
    }
    if let Some((path, tokens)) = oversized_memory_file(ctx).ok().flatten() {
        return Some(TriggerReason::MemoryFileOversized { path, tokens });
    }

    None
}
```

### 4.4 nightly_schedule_due 实现

```rust
// trigger_monitor.rs

fn nightly_schedule_due(paths: &CuratorPaths) -> Option<i64> {
    let now = chrono::Local::now();
    let target_hour = nightly_hour_from_config();

    // 1. 当前 hour 必须在 [target_hour, target_hour + 1)
    if now.hour() != target_hour {
        return None;
    }

    // 2. 今天还没跑过 nightly
    let last_nightly_ms = crate::memory_curator::ledger::last_nightly_run_ts_ms(paths)
        .ok()
        .flatten();
    let today_target = now
        .with_hour(target_hour)?
        .with_minute(0)?
        .with_second(0)?
        .with_nanosecond(0)?;
    let today_target_ms = today_target.timestamp_millis();

    match last_nightly_ms {
        Some(last) if last >= today_target_ms => None,  // 今天已跑过
        _ => Some(today_target_ms),
    }
}

fn nightly_hour_from_config() -> u32 {
    // 读 config.json: curator_nightly_hour (Option<u32>, default 3)
    // 范围限制: 0..=23, 越界则用 DEFAULT_NIGHTLY_HOUR
    crate::config::Config::load()
        .ok()
        .and_then(|c| c.curator_nightly_hour)
        .filter(|h| *h <= 23)
        .unwrap_or(DEFAULT_NIGHTLY_HOUR)
}
```

`config.rs` 新增字段：

```rust
// config.rs

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    // ... 已有字段 ...

    /// Local hour (0-23) at which Curator nightly schedule fires.
    /// None = use DEFAULT_NIGHTLY_HOUR (3 = 03:00 local).
    #[serde(default)]
    pub curator_nightly_hour: Option<u32>,
}
```

### 4.5 fact_stream / screen_memory pending 计数

**纯 SQL COUNT，不调模型，不打标签**：

```rust
// trigger_monitor.rs

fn fact_stream_pending_rows(ctx: &TriggerContext) -> std::io::Result<u64> {
    // 当前 last_curator_run_ms 之后写入的 snapshots.jsonl 行数
    let last_ms = crate::memory_curator::ledger::last_run_ts_ms(ctx.paths)
        .ok()
        .flatten()
        .unwrap_or(0);

    let mut count: u64 = 0;
    let fs_dir = ctx.recall_paths.data_dir.join("fact_stream");
    if !fs_dir.exists() {
        return Ok(0);
    }
    for day_entry in walkdir::WalkDir::new(&fs_dir).max_depth(2).into_iter().filter_map(|e| e.ok()) {
        let p = day_entry.path();
        if p.file_name().and_then(|s| s.to_str()) != Some("snapshots.jsonl") {
            continue;
        }
        let f = match std::fs::File::open(p) {
            Ok(f) => f,
            Err(_) => continue,
        };
        use std::io::BufRead;
        let reader = std::io::BufReader::new(f);
        for line in reader.lines().flatten() {
            // 解析 "timestamp_ms":N，跳过 last_ms 之前的
            if let Some(ts) = parse_timestamp_ms_from_jsonl_line(&line) {
                if ts > last_ms {
                    count += 1;
                }
            }
        }
    }
    Ok(count)
}

fn screen_memory_pending_frames(ctx: &TriggerContext) -> std::io::Result<u64> {
    // SQL: SELECT COUNT(*) FROM frames WHERE timestamp_ms > ?
    let last_ms = crate::memory_curator::ledger::last_run_ts_ms(ctx.paths)
        .ok()
        .flatten()
        .unwrap_or(0);
    let db_path = ctx.recall_paths.data_dir.join("screen_memory").join("screen_memory.db");
    if !db_path.exists() {
        return Ok(0);
    }
    let uri = format!("file:{}?mode=ro", db_path.display());
    let conn = match rusqlite::Connection::open_with_flags(
        &uri,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI,
    ) {
        Ok(c) => c,
        Err(_) => return Ok(0),
    };
    let count: u64 = conn
        .query_row(
            "SELECT COUNT(*) FROM frames WHERE timestamp_ms > ?1",
            [last_ms],
            |row| row.get(0),
        )
        .unwrap_or(0);
    Ok(count)
}
```

### 4.6 reactor 怎么处理 IdleReflection / NightlySchedule

**两种新 trigger 共享一个新 reactor 路径** `run_idle_reflection`：

```rust
// reactor.rs

pub async fn run_curator_once(reason: TriggerReason, ...) -> Result<()> {
    if matches!(reason, TriggerReason::Bootstrap) {
        return run_bootstrap(paths, recall_paths, cozmio_version).await;
    }

    if matches!(
        reason,
        TriggerReason::IdleReflection { .. } | TriggerReason::NightlySchedule { .. }
    ) {
        return run_idle_reflection(reason, paths, recall_paths, provider, model, cozmio_version).await;
    }

    // 已有逻辑（trace-driven ReAct）不变 ...
}
```

**`run_idle_reflection` 与现有 ReAct 路径区别**：

| 维度 | 现有 trace-driven | 新 idle / nightly |
|---|---|---|
| 输入 | recall_traces 累积 | recall_traces + fact_stream JSONL + screen_memory 最新 segment |
| system prompt | 现有 prompts/system.md | 同 system.md，但**额外注入** "你刚醒来，没有 user query" 段 |
| 工具 | 4 个不变 | 4 个不变 |
| Abstain 行为 | NO-OP gate 不变 | 同样允许 abstain；abstain 后写 ledger，不写 md |

**关键**：reactor 不替模型决定要写什么。模型自己看完 trace + fact_stream + segment 之后决定。代码只**喂事实**。

### 4.7 Implementation Shape（RP-2）

**改动文件清单**：

```
cozmio/src-tauri/src/memory_curator/
├── schema.rs                  +2 enum variant + 3 const
├── trigger_monitor.rs         +nightly_schedule_due fn + nightly_hour_from_config fn
│                               + fact_stream_pending_rows fn + screen_memory_pending_frames fn
│                               + 2 priority 检查 (3, 4)
├── ledger.rs                  +last_nightly_run_ts_ms fn + NightlyRun RunRecord variant
└── reactor.rs                 +run_idle_reflection fn

cozmio/src-tauri/src/config.rs +1 字段 curator_nightly_hour: Option<u32>

cozmio/src-tauri/src/memory_curator/prompts/
└── system.md                  +追加 "你被 idle / nightly 唤醒" 一段（不改主体）
```

**新增测试**：

1. `idle_reflection_fires_when_idle_60min_and_activity_pending`
2. `idle_reflection_does_not_fire_when_no_activity`
3. `idle_reflection_does_not_fire_when_idle_lt_60min`
4. `nightly_schedule_fires_once_at_target_hour`
5. `nightly_schedule_does_not_fire_outside_target_hour`
6. `nightly_schedule_does_not_fire_twice_same_day`
7. `nightly_hour_from_config_uses_default_when_missing`
8. `nightly_hour_from_config_clamps_invalid_24_to_default`
9. `fact_stream_pending_rows_counts_only_after_last_run_ms`
10. `screen_memory_pending_frames_uses_sql_count`
11. `run_idle_reflection_writes_md_or_abstains`（fixture trace + fact_stream rows）

### 4.8 RP-2 Acceptance（M1 + M2 + M3）

**M1**：
- master commit message 含 "idle reflection" 或 "nightly schedule"
- `git diff master` 在 schema.rs / trigger_monitor.rs / config.rs / reactor.rs 都有 diff

**M2**：
- `grep -n "IdleReflection\|NightlySchedule" cozmio/src-tauri/src/memory_curator/` 至少 6 处命中
- `grep -n "curator_nightly_hour" cozmio/src-tauri/src/config.rs` 命中
- 不在 feature flag 块里

**M3**（实际跑后两条路径都能验证）：

**Idle 路径**（用户实测）：
- 跑 cozmio.exe 后**离开电脑** 60 min（不 chat、不动键鼠）
- cozmio.log 出现 `[memory_curator] trigger fired: IdleReflection { idle_secs: ..., fact_stream_pending_rows: N, screen_memory_pending_frames: M }`
- 紧接着 cozmio.log 出现 reactor 决定（写 md 或 abstain）

**Nightly 路径**（脚本验证）：
- 跑 cozmio.exe 时把系统时钟临时调到 03:00（或 config.json 设 `curator_nightly_hour: <当前小时+1>`）
- cozmio.log 出现 `[memory_curator] trigger fired: NightlySchedule { schedule_hour: ..., scheduled_at_ms: ... }`
- ledger 出现 NightlyRun RunRecord
- 24 小时内不再二次 fire（验证 idempotent）

### 4.9 Risk → Detection 映射

| 风险 | 检测 |
|---|---|
| `nightly_schedule_due` 在跨日边界（23:59 → 00:00）双触发 | unit test 覆盖；用 `last_nightly_run_ts_ms >= today_target_ms` 判定 |
| `IdleReflection` 在 Bootstrap 后立即触发（idle 还没攒够） | priority 0 已优先 Bootstrap；BootstrapRun 后 idle reset |
| `fact_stream_pending_rows` 解析 jsonl 失败 | `parse_timestamp_ms_from_jsonl_line` 容错 None 跳过 |
| `screen_memory_pending_frames` SQLite WAL 与 Curator 并发读 | 用 `mode=ro&immutable=0`（默认），WAL 读者无冲突 |
| 用户系统时区奇怪导致 nightly 错过 | 用 `chrono::Local::now()`，读用户系统设置；config 显式 hour 是 local time |
| 模型在 idle reflection 时 hallucinate 事实 | NO-OP gate 已存在，本 RP 不动；abstain 仍是合法终态 |

### 4.10 口子词扫描（不允许命中）

- [ ] `nightly_schedule_due` 内调用 `model_client` 或 `recall_agent::provider`
- [ ] `IdleReflection` variant 含 "user_intent" / "task_stage" / "is_active" 字段
- [ ] `run_idle_reflection` 在 system prompt 注入位置塞 "用户在做 X" 等合成语义
- [ ] 任何路径 `unwrap()` 在 trigger / reactor 关键路径

---

（RP-3 / RP-4 接下来写）


---

## 5. RP-3：A-Mem Frontmatter + 反向改老 md（Zettelkasten 网络）

### 5.1 真问题

当前 `memory_curator/storage.rs::write_md`：
- 接受任何 markdown content，**只验证 evidence_ref ≥ 1 个**
- **没有 frontmatter schema** — md 文件之间无 link、无 created/updated 元数据、无 evolution_history
- `supersede` 协议**只能整篇换**：旧 md 末尾打 `superseded_by:<新路径>` 标记，新 md 全文写入。**不能"只改旧 md 的 metadata"**

按 reading note §5.2 + §5.3（A-Mem `process_memory.update_neighbor` action + Anthropic Dreaming "extracts patterns + curates memories"）：

> A-Mem 的核心创新：写入新 md 时，**新 md 的 evolve 决策同时改写最近邻 5 条老 md 的 frontmatter**（context / tags），而非只 supersede。

Cozmio 当前缺这一层 — 写 md 后 6 类目录里的 md 仍是孤岛，**没有 cross-md link 网络**。

### 5.2 设计：md 文件 frontmatter schema

每份 md 顶部强制带 YAML frontmatter（已是 markdown 通用约定，pandoc / obsidian / hugo 全支持）：

```yaml
---
id: 01HX7Z3K9P6V8N2Q4R5T6Y7U8X
created: 2026-05-27T14:23:00+08:00
updated: 2026-05-27T14:23:00+08:00
links:
  - id: 01HX7Z3K9P6V8N2Q4R5T6Y7U8W
    type: derived_from
    note: 这条 lessons 是从 procedures/install-paddleocr.md 里发现的反例
  - id: 01HX7Z3K9P6V8N2Q4R5T6Y7U8V
    type: contradicts
    note: 跟 preferences/use-tesseract.md 矛盾
evolution_history:
  - timestamp: 2026-05-27T14:23:00+08:00
    by: curator-run-01HX...
    action: created
  - timestamp: 2026-05-27T15:43:00+08:00
    by: curator-run-01HY...
    action: tags_updated
    from_tags: [硬件, 性能]
    to_tags: [硬件, 性能, OCR]
---

# md 正文标题

正文 ...

**证据**：
- [frame_id:01HX...] @ <ts>
- [segment_id:01HX...] @ <ts>

**置信度**：0.XX
**状态**：accepted
```

**约束**：
- `id` 是 ULID，写入时一次生成，**永不修改**（A-Mem MemoryNote.id）
- `created` 永不修改
- `updated` 每次 metadata 改动时刷新
- `links[].type` 限定 4 个值：`derived_from` / `strengthens` / `contradicts` / `refines`（避免代码看到无穷类型；模型选其一）
- `evolution_history` append-only，每次写入或 metadata 修改 append 一条

### 5.3 link.type 4 个值的语义（给模型看的，不是代码判定）

| type | 意思 | 对应 A-Mem |
|---|---|---|
| `derived_from` | 这条 md 的 insight 来自另一条 md | A-Mem `strengthen` action |
| `strengthens` | 这条 md 跟另一条 md 互相印证（双向） | A-Mem `strengthen` 双向 |
| `contradicts` | 这条 md 跟另一条 md 矛盾 — 用户改主意了 / 新事实推翻旧结论 | A-Mem 没显式覆盖，本设计扩展 |
| `refines` | 这条 md 把另一条 md 的内容细化（不是矛盾） | A-Mem 没显式覆盖，本设计扩展 |

代码**不替模型判断**该选哪个 type。模型在 evolution prompt 里看到 link 候选 + 4 个 type 的描述，自己选。

### 5.4 设计：`update_neighbor_metadata` 新 storage API

```rust
// storage.rs 新增

pub struct NeighborMetadataUpdate {
    pub target_path: String,
    pub by_run_id: String,
    pub action: NeighborAction,
}

pub enum NeighborAction {
    AddLink {
        to_id: String,
        link_type: String,       // 4 个值之一
        note: String,
    },
    UpdateTags {
        from_tags: Vec<String>,
        to_tags: Vec<String>,
    },
    UpdateContext {
        from_context: String,
        to_context: String,
    },
}

/// Update an existing md file's frontmatter only. Body content unchanged.
/// All updates append a new evolution_history entry.
/// Returns Err if file missing, frontmatter malformed, or update conflicts.
pub fn update_neighbor_metadata(
    paths: &CuratorPaths,
    update: &NeighborMetadataUpdate,
) -> Result<(), StorageError> {
    // 1. read_md(target_path)
    // 2. parse frontmatter (YAML)
    // 3. mutate frontmatter per NeighborAction
    // 4. updated = now
    // 5. evolution_history.push(new entry)
    // 6. atomic write back (temp + rename)
}
```

**关键约束**：
- `update_neighbor_metadata` **只允许改 frontmatter**，body 字节级不变
- body 改写仍走 `write_md` (operation=update) 或 `supersede`
- 这个边界从 storage 层强制：函数内部 split frontmatter + body，重新拼接时 body 部分用原字节

### 5.5 设计：write_md 强制带 frontmatter

```rust
// storage.rs::write_md 改造

pub fn write_md(
    paths: &CuratorPaths,
    rel_path: &str,
    body: &str,                  // 用户传入的 body（不含 frontmatter）
    op: WriteOp,
    metadata: WriteMetadata,     // 新增
) -> Result<(), StorageError> {
    // op == Create:
    //   1. 生成 ULID id
    //   2. 构造 frontmatter (id, created=now, updated=now, links=metadata.links, evolution_history=[created])
    //   3. 拼 frontmatter + body 写入
    //
    // op == Update:
    //   1. read_md，parse 现有 frontmatter
    //   2. 保留 id / created
    //   3. updated=now
    //   4. evolution_history.push({action: body_updated, by: metadata.by_run_id})
    //   5. links 合并 metadata.links（新加的不重复）
    //   6. 拼 frontmatter + body 写入
}

pub struct WriteMetadata {
    pub by_run_id: String,
    pub links: Vec<MdLink>,        // 新增的 link（合并到 frontmatter）
}

pub struct MdLink {
    pub to_id: String,
    pub link_type: String,         // 4 个值之一
    pub note: String,
}
```

**evidence_ref 规则**（不改）：
- write_md 仍要求 body ≥ 1 个 [frame_id:...] 或 [segment_id:...]
- frontmatter 不能用 evidence_ref 替代 body 内的 ref

### 5.6 设计：reactor 的 evolution decision prompt

新增 reactor 子流程 `process_memory_evolution`，**在 ReAct 循环结束、模型已经决定 write_memory 之后**触发：

```
ReAct 末态:
  模型说: "write_memory(path=lessons/foo.md, content=<body>)"
       ↓
  reactor 拦截 (不直接写)，先做 evolution decision:
    a. grep_memory(query=keywords from body, k=5) 找 5 个候选 neighbor
    b. 把 candidate body + 5 neighbors 完整内容 + 4 link types 描述 喂给模型
    c. 模型返回 JSON:
       {
         "should_evolve": bool,
         "links": [{to_id, type, note}, ...],            ← 新 md 应该 link 哪些 neighbor
         "neighbor_updates": [                           ← 老 neighbor 的 metadata 该改什么
           {target_path, action: AddLink|UpdateTags|UpdateContext, ...},
           ...
         ]
       }
    d. reactor 按返回值:
       - storage::write_md(...) 写新 md（带 links）
       - 对每个 neighbor_updates 调 storage::update_neighbor_metadata(...)
```

模型看到的 evolution prompt（**不能让代码替模型决定 should_evolve**）：

```
你刚决定写一份新 md：
  路径：{path}
  正文：{body}
  关键词：{keywords}

我从你已有的记忆库里 grep 到了 5 个最相关的 md：
  [
    {id, path, body 摘要前 200 字, current_tags, current_links},
    ...
  ]

请你判断：
1. 这份新 md 应该 link 到哪些 neighbor？(0 个也合法 — 如果新 md 是孤立的新主题)
2. 这些 neighbor 的 metadata 是否需要因为这份新 md 而调整？
   - AddLink: neighbor 应该反向 link 到新 md
   - UpdateTags: neighbor 的 tags 应该补充新概念
   - UpdateContext: neighbor 的 context 描述需要更精确
   - 不改: 大部分情况下默认是不改

返回 JSON:
{
  "should_evolve": true/false,
  "links": [{to_id, type, note}, ...],
  "neighbor_updates": [{target_path, action, ...}, ...]
}

link type 4 个值:
- derived_from: 新 md 的 insight 来自该 neighbor
- strengthens: 互相印证
- contradicts: 矛盾 (用户改主意 / 新事实推翻旧结论)
- refines: 新 md 把 neighbor 内容细化

注意：
- 如果你不确定，should_evolve=false，不强行 link
- neighbor_updates 默认空列表 — 只有真有必要才改 neighbor
- 不要改 neighbor 的 body 内容（你也没这个权限），只能改 frontmatter
```

### 5.7 与 supersede 的边界

**3 种 md 操作的清晰分工**：

| 操作 | 何时用 | 改 body | 改 frontmatter | 例 |
|---|---|---|---|---|
| `write_md(create)` | 新主题 | new | new | 第一次发现"用户偏好 Tesseract" → 写 preferences/use-tesseract.md |
| `write_md(update)` | 同主题补充新事实 | append/edit | append evolution_history | 同一份 lessons 里加新证据 |
| `update_neighbor_metadata` | 因为新 md 而触发的 metadata 调整 | **不改** | 改 links/tags/context | 写新 lessons 时给老 procedures 加 reverse link |
| `supersede` | 整体废弃 + 新版替代 | 废弃旧、写新 | 旧标 superseded_by | 用户从根本上改主意了 |

**约束**：
- evolution decision 不可以触发 supersede（supersede 是模型在 ReAct 主循环里显式调，不被 evolution 自动触发）
- evolution 失败不阻塞主 write_md（half-success 容忍：新 md 已写、neighbor metadata 部分 update 失败 → log warn 继续）

### 5.8 Implementation Shape（RP-3）

**改动文件清单**：

```
cozmio/src-tauri/src/memory_curator/
├── storage.rs                 +WriteMetadata struct + MdLink struct
│                               +update_neighbor_metadata fn
│                               +parse_frontmatter / serialize_frontmatter pure fns
│                               +write_md 签名变化（向后兼容: WriteMetadata::default()）
├── schema.rs                  +MdFrontmatter struct (serde YAML)
│                               +NeighborMetadataUpdate / NeighborAction enum
├── reactor.rs                 +process_memory_evolution fn
│                               +evolution prompt 模板（中文，存在式）
├── tools.rs                   +update_neighbor_metadata tool? 不加（不是模型直接调，是 reactor 内部协议）
└── prompts/system.md          不动主体，evolution prompt 是 reactor 子提示词
```

**新依赖**：
- `serde_yaml` (Cargo.toml dep) — 解析 YAML frontmatter
- 已有 `chrono` / `ulid` 不改

### 5.9 RP-3 测试

```
# storage.rs 新单测 (15 个左右)
1. parse_frontmatter_extracts_id_created_links
2. parse_frontmatter_handles_missing_optional_fields
3. parse_frontmatter_rejects_malformed_yaml
4. serialize_frontmatter_round_trip
5. write_md_create_generates_frontmatter_with_id
6. write_md_create_evidence_ref_check_unchanged
7. write_md_update_preserves_id_and_created
8. write_md_update_appends_evolution_history
9. write_md_update_merges_links_no_duplicates
10. update_neighbor_metadata_add_link
11. update_neighbor_metadata_update_tags
12. update_neighbor_metadata_update_context
13. update_neighbor_metadata_appends_evolution_history
14. update_neighbor_metadata_body_byte_unchanged
15. update_neighbor_metadata_fails_when_target_missing

# reactor.rs 新单测 (5 个)
16. process_memory_evolution_calls_grep_for_5_neighbors
17. process_memory_evolution_handles_should_evolve_false
18. process_memory_evolution_writes_new_md_with_links
19. process_memory_evolution_calls_update_neighbor_for_each_update
20. process_memory_evolution_partial_failure_logs_warn_does_not_panic
```

### 5.10 RP-3 Acceptance（M1 + M2 + M3）

**M1**：
- master commit message 含 "frontmatter" 或 "evolution"
- `git diff master -- cozmio/src-tauri/src/memory_curator/storage.rs` 含 +WriteMetadata + +update_neighbor_metadata

**M2**：
- `grep -n "update_neighbor_metadata\|process_memory_evolution" cozmio/src-tauri/src/memory_curator/` 至少 5 处命中
- `grep -n "frontmatter\|MdFrontmatter" cozmio/src-tauri/src/memory_curator/` 命中

**M3**（依赖 RP-1 + RP-2 先通）：
- 跑 cozmio.exe 累积一段时间（至少 2 次 Curator run，用户可以 chat 一两轮 + idle 等 1 小时）
- `~/.cozmio/memory/lessons/2026-05-27-cozmio-bootstrap.md` 顶部含 frontmatter (id / created / links / evolution_history)
- 第二次 Curator run 后该文件 frontmatter 至少出现 1 条新 evolution_history entry **或者** 1 条新 link
- 任何新 md 写入后，至少 1 个 neighbor md 出现 frontmatter 改动（可通过 git diff `~/.cozmio/memory/.git/` 看到 — memory dir 已是 git repo）

### 5.11 Risk → Detection 映射

| 风险 | 检测 |
|---|---|
| YAML frontmatter 解析失败 panic | `parse_frontmatter` 返回 Result，失败时 log warn + 视为无 frontmatter（向后兼容旧 md） |
| `update_neighbor_metadata` 改坏旧 md（body 字节变） | unit test 14 (`update_neighbor_metadata_body_byte_unchanged`) 严格比对 |
| evolution 决策模型 hallucinate to_id（指向不存在的 md） | reactor 拿到 neighbor_updates 后逐个验证 target_path 存在，不存在则 skip + log warn |
| evolution 部分失败导致网络不一致（A 改了 B 没改） | 容忍 — 下次 evolution 会重新计算 neighbor，半失败不传染 |
| 旧 md（无 frontmatter）兼容 | `write_md(update)` 在 read 时解析失败时**视为无 frontmatter**，update 时补全 frontmatter（id 用文件 hash 派生 + created 用文件 mtime） |
| evolution 触发把简单 write_md 拖慢 5x（多 1 次 LLM call） | reactor 加 timeout（30s），超时跳过 evolution 直接 write_md，不阻塞 |

### 5.12 口子词扫描（不允许命中）

- [ ] frontmatter 含 "importance" / "user_intent" / "topic_label" / "is_active" 等语义字段
- [ ] `process_memory_evolution` 在代码里替模型决定 link type（必须模型返回）
- [ ] `update_neighbor_metadata` 改了 body bytes
- [ ] `link_type` 出现 4 值之外的字符串（用 enum / 验证函数兜住）

---

## 6. RP-4：Flywheel 同步 + Verification 文档 + Commit

### 6.1 目标

完成 mainline-wiring-anchor §4 的 5 步 acceptance check：M1 + M2 + M3 + M-CI + M-Anchor。

### 6.2 改动文件清单

```
verification/last_result.json       重写 — 本次新 RP 的 status / commits / m3_runtime_pending
feature_list.json                   新增 1 entry: CURATOR-EVOLUTION-AND-BOOTSTRAP-2026-05-27
claude-progress.txt                 prepend 新 Current focus 段
docs/superpowers/specs/
└── 2026-05-27-amem-and-dreaming-engineering-mapping.md  追加 §11 实施进度（如果 RP-3 完成）

verification/                       新增 2 个 PowerShell 静态扫描:
├── scan_curator_bootstrap.ps1                            (RP-1: TriggerReason::Bootstrap 存在 + all_memory_dirs_empty fn)
├── scan_curator_idle_and_nightly.ps1                     (RP-2: IdleReflection / NightlySchedule / nightly_schedule_due)
└── scan_curator_frontmatter.ps1                          (RP-3: WriteMetadata / MdLink / update_neighbor_metadata)
```

### 6.3 RP-4 Acceptance

**M1（commit）**：
- 4 个独立 commit（RP-1 / RP-2 / RP-3 各一个，RP-4 flywheel 一个）
- 或者合并成 3 个 commit（RP-3 + RP-4 合一）
- commit message 第一行符合 Anthropic 风格 conventional commit
- 第一行不超过 70 字符
- 引用对应 anchor: `Anchor: docs/superpowers/specs/2026-05-27-amem-and-dreaming-engineering-mapping.md`

**M2（spawn）**：
- 跑过 `cargo check -p cozmio --lib` + `cargo check -p cozmio --bin cozmio` 0 errors
- 跑过 `cargo test -p cozmio --lib --no-run` pass

**M3（产物，等用户实跑）**：
- 在 `verification/last_result.json` 的 `m3_runtime_pending` 段列出期望产物（参考 RP-1 / RP-2 / RP-3 各 acceptance 段）

**M-CI（静态扫描）**：
- 3 个新增 ps1 全 PASS

**M-Anchor**：
- `docs/superpowers/specs/2026-05-27-amem-and-dreaming-engineering-mapping.md` 状态字段从 "Reading note" 升级为 "Active design reference"
- AGENTS.md 不需要改（改动局限在推理记忆层 memory_curator 内，不跨模块）

---

## 7. 实施顺序

依赖顺序（**严格**，前一步未完成不进下一步）：

1. **RP-1 first**（独立 commit `feat(memory_curator): bootstrap trigger writes first md`）
   - 单独可验证：用户跑 cozmio.exe 5 分钟看 lessons/ 出现 bootstrap.md
   - 不依赖 RP-2 / RP-3
2. **RP-2 next**（独立 commit `feat(memory_curator): idle reflection + nightly schedule triggers`）
   - 依赖 RP-1（priority 0 已经占了 Bootstrap）
   - 单独可验证：用户离开电脑 60 min 看 cozmio.log 出现 IdleReflection trigger
3. **RP-3 last**（独立 commit `feat(memory_curator): frontmatter schema + neighbor metadata evolution (A-Mem)`）
   - 依赖 RP-1（bootstrap.md 已经是 frontmatter 格式）
   - 部分依赖 RP-2（idle/nightly run 才有充足触发场景能验证 evolution）
4. **RP-4 finally**（独立 commit `chore(flywheel): curator evolution + bootstrap flywheel sync`）

每一步完成后单独跑 cargo check + cargo test --no-run + 静态扫描，0 errors / 0 violation 才 commit。

---

## 8. 不在范围内（Out of Scope）

- 引入 vector retrieval / embedding（A-Mem 用了，Cozmio 当前 grep_memory 是 substring + FTS5；v1 不引入向量）
- 引入 sentence-transformers / Hugging Face 模型（Cozmio 是单卡 6 GiB GPU，不能再加模型）
- 实现 A-Mem 的 `consolidate_memories` lazy index rebuild（v1 没这个量）
- 实现 Anthropic Dreaming 的 user review 机制（v1 默认 autopilot，不做 diff review UI）
- Curator 主动触发 Recall（生成"我应该问用户什么"）（远期，需要单独 spec）
- frontmatter 加 `importance_score` / `retrieval_count`（A-Mem 有，Cozmio 不加 — 那是语义评分，违反 Bronze §2）
- 改 Recall Agent 怎么读 memory（recall 仍走 grep_memory + read_memory，本 plan 不动 recall）
- 改 system.md 的飞轮 5 步主体（只追加 idle / nightly 一段）

---

## 9. 自我审查清单（A-F 六项）

- **A. 是否给执行者留下决策**：否。
  - 4 link type 字面量已锁定；4 NeighborAction variant 已锁定；7 TriggerReason variant 已锁定；frontmatter schema 已锁定；bootstrap.md 模板字面量已锁定；nightly hour 默认 3 已锁定；idle deep secs 3600 已锁定。
- **B. 是否回到设计**：否。
  - 不动 Bronze/Silver/Gold anchor / world-anchor / mainline-wiring-anchor / recall-agent-loop-tool-fault-anchor。
  - 仅追加 amem-and-dreaming-engineering-mapping reading note 的实施进度脚注。
- **C. 是否真覆盖根因**：是。
  - 根因 1：6 类目录 0 文件 cold start 死锁 → RP-1 直接打破
  - 根因 2：trigger 依赖 user input → RP-2 加 idle / nightly 自循环
  - 根因 3：6 类 md 是孤岛 → RP-3 加 frontmatter link 网络
- **D. 是否挂得上 flywheel**：是。RP-4 三件套 + 3 ps1 静态扫描 + last_result.json m3_runtime_pending。
- **E. 验证是否真跑**：
  - RP-1 / RP-2 / RP-3 都列了 unit test 编号（共 ~30 个新单测）
  - RP-1 / RP-2 / RP-3 都列了 M3 用户实跑产物（cozmio.log 行 + md 文件 + ledger 行 + git diff）
  - cargo test 因 Windows STATUS_ENTRYPOINT_NOT_FOUND pre-existing 阻塞 → cargo check + cargo test --no-run 是契约（与 mainline-wiring-fixes plan 一致）
- **F. 失败时怎么回退**：每个 RP 独立 commit，可单独 revert。RP-3 frontmatter schema 即使回退，旧 md 仍能被 grep_memory / read_memory 读（向后兼容设计）。

---

## 10. 一句话标准

> 6 类目录从 0 文件变成 ≥ 1 文件，是飞轮从架构变成事实的那一刻。

第一份 bootstrap.md（RP-1）是网络的第一个节点。
Idle / Nightly trigger（RP-2）让 agent 不靠 user 自己醒。
Frontmatter + neighbor evolution（RP-3）让节点之间长出真正的关联。

三件事按顺序做完，Cozmio 就跟 NeurIPS 2025 A-Mem + Anthropic Dreaming 是同代项目。

---

## 11. 派发建议

执行者：1 个 spec-task-execution 子 agent，按 §7 顺序串行做 4 RP。

子 agent 必读：
- 本 plan 全文
- `docs/superpowers/specs/2026-05-27-amem-and-dreaming-engineering-mapping.md`（学术 + 业界对照）
- `docs/superpowers/specs/2026-05-25-bronze-silver-gold-anchor.md`（数据元设计）
- `docs/superpowers/specs/2026-05-26-mainline-wiring-anchor.md` §4（M1+M2+M3 acceptance）
- `.agents/skills/verification-before-completion/SKILL.md`（接线层校验段）

子 agent **不允许**：
- 不允许引入 sentence-transformers / embedding 依赖
- 不允许在 frontmatter 加 importance_score / retrieval_count / user_intent
- 不允许 reactor 替模型决定 should_evolve / link_type
- 不允许 bootstrap.md content 含语义合成（"用户在做 X"）
- 不允许 nightly_schedule_due 调模型
- 不允许任何 RP 单独 commit 但不跑静态扫描就声明完成

完成后必须给主 agent 提交：4 个 commit hash + cargo check + cargo test --no-run + 3 个静态扫描的 PASS 输出 + m3_runtime_pending 期望产物清单（写进 last_result.json）。
