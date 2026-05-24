# Memory Curator v2 Flywheel Hardening — 实施计划

Date: 2026-05-24
Status: Locked (Tier 2)
Type: Bugfix + Architecture hardening
Owner: 接手者（不是计划作者）
Time budget: 1.5 - 2 days wall clock

---

## 0. 必读文件（按顺序）

1. `AGENTS.md` — 项目铁律 + 语义边界 + 四层栈架构 + AGENTS.md 维护规则（≥2 点改动必须先更新本文件）
2. `docs/superpowers/specs/2026-05-24-memory-curator-v2-flywheel-hardening-design.md` — 本计划的上游设计（4 处增量改动 + 业界对照来源）
3. `docs/superpowers/specs/2026-05-21-memory-curator-design.md` — 原 Curator spec（§0 不可妥协 + §2 总体架构 + §4 工具集 + §5 6 类目录 + §9 Consumption Ledger，本计划全部继承）
4. `docs/superpowers/specs/2026-05-21-recall-agent-design.md` — Recall agent spec（§4.5 SYSTEM_PROMPT + §5 工具协议）
5. `cozmio/src-tauri/src/memory_curator/trigger_monitor.rs` — 现有 `check_triggers` + `debounce_ok` + `TriggerContext`（RP-1 改这里）
6. `cozmio/src-tauri/src/memory_curator/schema.rs` — `TriggerReason` enum（已有 3 variant，RP-1 加 2 个）+ `AbstainReason` struct（RP-3 用 reason 字段标记）
7. `cozmio/src-tauri/src/memory_curator/storage.rs` — `read_md` / `grep_md` / `GrepHit` / `StorageError`（RP-2 + RP-4 改这里）
8. `cozmio/src-tauri/src/memory_curator/http_handlers.rs` — `read_memory_handler` / `grep_memory_handler` / `ReadMemoryResponse` / `GrepMemoryResponse`（RP-2 加字段）
9. `cozmio/src-tauri/src/memory_curator/reactor.rs` — `LoopState` + `run_curator_once` + `CURATOR_MAX_STEPS`（RP-3 + RP-4 改这里）
10. `cozmio/src-tauri/src/memory_curator/prompts/system.md` — Curator system prompt（RP-3 改这里）
11. `cozmio/src-tauri/src/recall_agent/session.rs::build_system_prompt_for_send` — Recall prompt 构造（RP-4 加 INDEX 注入）
12. `cozmio/src-tauri/src/recall_agent/prompts/system.md` — Recall system prompt（RP-2 + RP-4 加段）
13. `cozmio/src-tauri/src/recall_agent/paths.rs::RecallAgentPaths` — RP-1 计算 idle_secs 需要 `traces_dir`

---

## 1. Flywheel Bootstrap

flywheel 完整，无需 bootstrap：
- `claude-progress.txt` 1562 行 ✓
- `feature_list.json` ✓
- `verification/last_result.json` ✓（上次为 deploy_downloads_api，本计划 RP-V2-X 完成时追加 memory_curator_v2_hardening 段）
- `AGENTS.md` 已含四层栈 + 当前优先级 + 维护规则 ✓
- 上游设计 `2026-05-24-memory-curator-v2-flywheel-hardening-design.md` ✓

---

## 2. Current Truth（基于真实代码 cargo check + 真实文件 grep）

### 2.1 `trigger_monitor.rs` 真相

`check_triggers` 当前 3 条触发器优先级：
```
1. HighPriorityFeedback (thumbs_down / follow_up) → fire 不看 idle
2. TraceAccumulated (pending_tokens > 5000)        → fire 不看 idle ← 主问题
3. MemoryFileOversized (任一 md > 8000 tokens)      → fire 不看 idle
```

`debounce_ok` 仅看"距离上次 Curator 跑结束 ≥ 300s"。**不看用户 Recall 是否在跑**。

`TriggerContext` 已经持 `recall_paths: &'a RecallAgentPaths` 字段。RP-1 不需要新增字段，**已经能拿到 trace dir**。

### 2.2 `schema.rs` 真相

```rust
#[derive(...)]
#[serde(tag = "kind")]
pub enum TriggerReason {
    TraceAccumulated { tokens: u64 },
    HighPriorityFeedback { count: u64 },     // ← 注意：不是 UserFeedback
    MemoryFileOversized { path: String, tokens: u64 },
}

pub struct AbstainReason {              // ← 是 struct 不是 enum
    pub reason: String,                  // ← RP-3 在这里填特定字符串即可
    pub detail: Option<String>,
}
```

**校准**：v2 spec 里写"`Outcome` enum 加 `AbstainNoOp` variant"——错。代码里没有 `Outcome` enum，只有 `AbstainReason.reason: String`。RP-3 的实际改动是约定一个 reason 字符串常量 `"no_op_gate"`（参考已有 `"already_running"` / `"max_steps_exceeded"` / `"model_self_abstain"`），**不需要改 schema**。这件事让 RP-3 简化了 60%。

### 2.3 `storage.rs` 真相

```rust
pub fn read_md(paths, rel_path) -> Result<String, StorageError>;
pub fn grep_md(paths, query, type_filter, limit) -> Result<Vec<GrepHit>, StorageError>;
pub fn write_md(paths, rel_path, content, operation) -> Result<...>;
pub fn supersede(paths, old_path, new_path, new_content, reason) -> Result<...>;

pub struct GrepHit {
    pub path: String,
    pub matched_lines: ...,
    pub evidence_refs_count: ...,
    pub status: ...,
    pub modified_at: ...,        // ← RP-2 已经有 mtime，age_days 直接 (now-modified_at).days()
}

pub enum StorageError {
    PathInvalid, FileNotFound, FileAlreadyExists,
    EvidenceRefMissing, GrepLimitInvalid, Io, ...
}
```

RP-4 加 `pub fn rebuild_index(paths) -> Result<(), StorageError>` + 一个 `IndexTooLarge { line_count: usize }` variant 给 StorageError。

### 2.4 `reactor.rs` 真相

`run_curator_once` → `run_loop_inner` → 用 `LoopState { actions, abstain, total_steps, ... }` 累积。最后构造 `ConsumptionLedgerEntry` 写 ledger。

**关键事实**：现有逻辑已经处理 4 种 abstain（`already_running / max_steps_exceeded / model_self_abstain / model_call_failed`）。RP-3 只需新加一种 `no_op_gate` 类型的 abstain 检测时机——`run_loop_inner` 末尾、模型给 final summary 时除了检测 `"abstain"` 关键字，再加一个检测：**当 `state.actions.is_empty()` AND `state.total_steps >= 1`** 时，就算 summary 没说 "abstain"，也判定为 no_op_gate（模型探索了 trace 但什么都没写）。

### 2.5 `http_handlers.rs` 真相

```rust
pub struct ReadMemoryResponse {
    pub path: String,
    pub content: String,
}
pub struct GrepMemoryResponse {
    pub hits: Vec<GrepHit>,
    pub count: usize,
}
```

RP-2 在两个 struct 加字段。`GrepHit` 也加（已有 `modified_at` 计算 age 一行就够）。

### 2.6 `recall_agent/session.rs` 真相

`build_system_prompt_for_send()` 当前签名：
```rust
pub fn build_system_prompt_for_send() -> String   // ← 不接参数
```

只读 `prompts/system.md` template，做 4 个 placeholder 替换（MAX_STEPS / NOW_RFC3339 / NOW_UNIX_MS / NOW_TZ_OFFSET）。**不知道 memory_root 在哪**。

RP-4 必须改签名为 `build_system_prompt_for_send(curator_memory_root: &Path) -> String`。所有调用点（`session.rs::send` 内部一处 + tests）需要同步改。

调用关系：`session.rs::send` 已经持 `self.paths: RecallAgentPaths`。需要 from `RecallAgentPaths` 推到 `CuratorPaths.memory_root`——两个 paths 都从 `data_dir` 派生。`session.rs::new` 已经有 `data_dir: &Path` 参数。**最干净改法**：`build_system_prompt_for_send` 接 `&Path`（curator memory_root），由 `send` 传入；`send` 现成 `self.paths.data_dir.join("cozmio/memory_curator/memory")` 即可。

---

## 3. Risk → Detection 映射

| 风险 | 何时暴露 | Detection |
|---|---|---|
| RP-1 idle 阈值算错（永远不触发或永远在触发） | feature_list.json `last_curator_run` 7 天没变 / cozmio.log 满屏 trigger fired | 监控 `seconds_since_last_curator_run` |
| RP-1 `idle_secs_since_last_recall` 扫 trace 太慢拖累 60s tick | tick 实测 > 5s | 单测加 fake 大目录基准 |
| RP-1 thumbs_down 仍跟 Recall 抢卡（user 还在用就 critical fire） | bench latency p95 跑分上升 | model_call_coordinator 日志看抢占率 |
| RP-2 `freshness_reminder` 文案被模型当强制指令，每次都 search_ocr | bench latency p95 上升 | 监控 `tool_call_count_per_session` |
| RP-2 ReminderKind 分类错（preferences 标 Factual） | 用户偏好被反复 verify | 单测 6 类样本 |
| RP-3 模型忽略 NO-OP gate，照写一堆 | abstain_rate < 5% | ledger 监控；rate 太低强化 prompt |
| RP-3 模型 over-abstain（什么都不写） | abstain_rate > 80% | 同上反向 |
| RP-3 reason 字符串约定不一致（`"no_op_gate"` vs `"no-op-gate"`） | ledger 统计错乱 | 在 schema.rs 加 `pub const ABSTAIN_NO_OP_GATE: &str` 常量 |
| RP-4 INDEX 超 200 行 | rebuild_index 返回 IndexTooLarge | ledger 记 `IndexOverflow`；下一轮 Curator prompt 自动追加 supersede 提示 |
| RP-4 INDEX 注入太长拖累 prompt cache | Recall prompt_eval_count 增量 > 500 token | 实机 trace 对比注入前后 prompt token 数 |
| RP-4 build_system_prompt_for_send 签名改动破坏现有测试 | `cargo test recall_agent::session` 红 | RP-4 必须把现有 tests 全部改 |

---

## 4. 落地顺序

```
RP-V2-1 ─┐
RP-V2-3 ─┤── 三个 RP 完全并行（不同文件、不同协议字段）
RP-V2-2 ─┘
            ↓
        RP-V2-4 串行（要等 RP-2 的 freshness reminder 落地后，
        INDEX 才能在 description 里也加 age 标记）
```

执行者用 `subagent-driven-development` skill：
- **三个并行子 agent**：RP-V2-1 / RP-V2-2 / RP-V2-3
- **一个串行子 agent**：RP-V2-4（等前三个完工）
- 每个 RP 完工时用 `verification-before-completion` 跑各自完成标志

---

## RP-V2-1: Trigger 改 idle-based + 上限保护

### 目标

在 `check_triggers` 加入 idle 门控：除了 `HighPriorityFeedback`（仍立即 fire）和"trace > 50k tokens 上限保护"之外，所有其他触发都必须**距离用户最后一次 Recall SessionEnd ≥ 30 分钟**才 fire。

### Current Truth

见 §2.1 + §2.2。现有 `TriggerContext` 已含 `recall_paths`，不需要新增字段。

### Implementation Shape

#### Step 1: `schema.rs` 加 2 个 TriggerReason variant + 1 个常量

```rust
#[derive(...)]
#[serde(tag = "kind")]
pub enum TriggerReason {
    TraceAccumulated { tokens: u64 },
    HighPriorityFeedback { count: u64 },
    MemoryFileOversized { path: String, tokens: u64 },
    // 新增：
    TraceAccumulatedAfterIdle { tokens: u64, idle_secs: u64 },
    TraceHardLimit { tokens: u64 },
}

// schema.rs 顶部加常量
pub const IDLE_THRESHOLD_SECS: u64 = 1800;          // 30 min
pub const TRIGGER_TRACE_HARD_LIMIT: u64 = 50_000;   // 上限保护
// 已有的 TRIGGER_TRACE_TOKEN_THRESHOLD (5000) / TRIGGER_DEBOUNCE_SECS (300) 不变
```

`TraceAccumulated` variant **保留兼容**——不删（旧 ledger 反序列化要用），但新触发器不再生成它。

#### Step 2: `trigger_monitor.rs` 加 `idle_secs_since_last_recall`

```rust
/// Scan the most recent N session trace files (capped to 50 files / today and
/// yesterday subdirs only) and find the latest SessionEnd event timestamp.
/// Returns:
///   - Some(secs)  距离最近一次 SessionEnd 的秒数
///   - None        没找到任何 SessionEnd（用户从未用过 Recall，或正在用）
///
/// Performance: opens at most 50 jsonl files, reads only last 4 KB of each
/// (SessionEnd is the last line by spec). Target < 100ms.
pub fn idle_secs_since_last_recall(recall_paths: &RecallAgentPaths) -> Option<u64> {
    let traces_dir = &recall_paths.traces_dir;
    if !traces_dir.exists() { return None; }

    // 1. 拿最近两天的 date 目录（today + yesterday，避开扫全 history）
    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
    let yesterday = (chrono::Utc::now() - chrono::Duration::days(1))
        .format("%Y-%m-%d").to_string();
    let candidate_dirs: Vec<_> = [today, yesterday].iter()
        .map(|d| traces_dir.join(d))
        .filter(|p| p.exists())
        .collect();

    // 2. 收所有 jsonl 文件 by mtime desc，cap 到 50 个
    let mut files: Vec<(std::path::PathBuf, std::time::SystemTime)> = Vec::new();
    for d in &candidate_dirs {
        if let Ok(rd) = std::fs::read_dir(d) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.extension().and_then(|s| s.to_str()) == Some("jsonl") {
                    if let Ok(meta) = ent.metadata() {
                        if let Ok(mt) = meta.modified() {
                            files.push((p, mt));
                        }
                    }
                }
            }
        }
    }
    files.sort_by(|a, b| b.1.cmp(&a.1));
    files.truncate(50);

    // 3. 读每个文件末尾 4KB，从最后一行开始反向找 "event":"SessionEnd"
    let mut latest_end_ms: Option<i64> = None;
    for (p, _) in &files {
        if let Ok(content) = read_tail_bytes(p, 4096) {
            for line in content.lines().rev() {
                if line.contains("\"event\":\"SessionEnd\"") {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(line) {
                        if let Some(ts) = v.get("ts_ms").and_then(|x| x.as_i64()) {
                            latest_end_ms = Some(latest_end_ms.map_or(ts, |cur| cur.max(ts)));
                            break;  // 只看本文件最后一个 SessionEnd
                        }
                    }
                }
            }
        }
    }

    let last_end = latest_end_ms?;
    let now = chrono::Utc::now().timestamp_millis();
    let secs = ((now - last_end).max(0) / 1000) as u64;
    Some(secs)
}

fn read_tail_bytes(p: &std::path::Path, n: usize) -> std::io::Result<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(p)?;
    let len = f.metadata()?.len();
    let start = len.saturating_sub(n as u64);
    f.seek(SeekFrom::Start(start))?;
    let mut buf = String::new();
    f.read_to_string(&mut buf)?;
    Ok(buf)
}
```

#### Step 3: 重写 `check_triggers`

```rust
pub fn check_triggers(ctx: &TriggerContext) -> Option<TriggerReason> {
    use crate::memory_curator::schema::{
        IDLE_THRESHOLD_SECS, TRIGGER_TRACE_HARD_LIMIT, TRIGGER_TRACE_TOKEN_THRESHOLD,
    };

    // 1. 上限保护：不管 idle，trace > 50k 强制跑
    let pending = pending_trace_tokens(ctx).unwrap_or(0);
    if pending > TRIGGER_TRACE_HARD_LIMIT {
        return Some(TriggerReason::TraceHardLimit { tokens: pending });
    }

    // 2. thumbs_down 不等 idle（用户明确反对越早改越好）
    if let Some(count) = pending_high_priority_feedback_count(ctx).ok().filter(|c| *c > 0) {
        return Some(TriggerReason::HighPriorityFeedback { count });
    }

    // 3. 普通触发：必须 idle ≥ 30 min
    let idle = idle_secs_since_last_recall(ctx.recall_paths).unwrap_or(0);
    if idle < IDLE_THRESHOLD_SECS {
        return None;
    }

    // 4. idle ≥ 30 min + trace 累积超阈值
    if pending > TRIGGER_TRACE_TOKEN_THRESHOLD {
        return Some(TriggerReason::TraceAccumulatedAfterIdle {
            tokens: pending,
            idle_secs: idle,
        });
    }

    // 5. idle ≥ 30 min + 有 oversized md
    if let Some((path, tokens)) = oversized_memory_file(ctx).ok().flatten() {
        return Some(TriggerReason::MemoryFileOversized { path, tokens });
    }

    None
}
```

### 测试要求

`trigger_monitor.rs` 加单测：

1. `idle_secs_returns_none_when_no_traces_dir`
2. `idle_secs_returns_none_when_only_session_starts_no_ends`
3. `idle_secs_picks_latest_session_end_across_files`
4. `check_triggers_returns_none_when_idle_zero_and_trace_below_hard_limit` —— pending=10000 (超 5000) + idle=0 → 应返回 None（因为不满足 idle 条件）
5. `check_triggers_returns_trace_hard_limit_when_pending_above_50k_regardless_of_idle` —— pending=51000 + idle=0 → TraceHardLimit
6. `check_triggers_returns_high_priority_feedback_regardless_of_idle` —— thumbs_down 存在 + idle=0 → HighPriorityFeedback
7. `check_triggers_returns_trace_accumulated_after_idle_when_idle_above_threshold` —— pending=10000 + idle=2000 → TraceAccumulatedAfterIdle
8. `read_tail_bytes_handles_file_smaller_than_n` —— 100 字节文件 + n=4096 → 返回全部

### Key Path Tracing

```
trigger_monitor 60s tick
  → debounce_ok (300s 不变)
  → check_triggers(ctx)
    ├─ pending_trace_tokens (扫 ctx.recall_paths.traces_dir)
    ├─ if pending > 50000 → TraceHardLimit  (skip idle check)
    ├─ pending_high_priority_feedback_count
    ├─ if count > 0 → HighPriorityFeedback  (skip idle check)
    ├─ idle_secs_since_last_recall(ctx.recall_paths)  ← NEW
    ├─ if idle < 1800 → return None
    ├─ if pending > 5000 → TraceAccumulatedAfterIdle
    └─ oversized_memory_file → MemoryFileOversized
  → spawn Curator agent if Some
```

### 完成标志

- `cargo test -p cozmio memory_curator::trigger_monitor` 全过（含 8 个新测试）
- `cargo test -p cozmio memory_curator::schema` 全过（验证新 variant 序列化）
- `cargo build -p cozmio --bin cozmio` 通过
- 实机：在用户机上启动桌面端，开 chat 一次（产生 SessionEnd）→ 在 cozmio.log 用 grep 确认 30 分钟内没看到 `[memory_curator] trigger fired: TraceAccumulatedAfterIdle`；超过 30 分钟后看到一次（如果 trace 累积 > 5k）

### 自我审查（A-F）

- A. 改动数量：3 个文件（schema.rs + trigger_monitor.rs + 单测）
- B. 决策已锁：阈值 `IDLE_THRESHOLD_SECS=1800` / `TRIGGER_TRACE_HARD_LIMIT=50000` 写死；扫 50 文件 / 4KB tail 性能上限
- C. 不破坏现有：debounce 逻辑不变；旧 `TraceAccumulated` variant 保留兼容；`HighPriorityFeedback` 行为不变
- D. 不引入语义字段：`idle_secs` 是事实数字；`TraceHardLimit` 是阈值名而非语义评价
- E. 测试覆盖：8 个新单测 + 实机验证
- F. 用户体验：用户连续用 Recall 时 Curator 不抢卡；用户离开 30 分钟后才合并

---

## RP-V2-2: read_memory / grep_memory 响应加 freshness reminder

### 目标

`read_memory_handler` / `grep_memory_handler` 响应里自动包含 `age_days` + `freshness_reminder` 文本。Recall agent system prompt 加一段说明怎么处理这两个字段。

### Current Truth

见 §2.3 + §2.5。`GrepHit` 已经有 `modified_at` 字段，复用即可。`ReadMemoryResponse` 没有 mtime，handler 里需要新读一次 fs::metadata。

### Implementation Shape

#### Step 1: `storage.rs` 加 `ReminderKind` + `build_freshness_reminder` + `classify_path`

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
        ReminderKind::Factual  // facts/, procedures/, 任何其他兜底
    }
}

pub fn build_freshness_reminder(rel_path: &str, age_days: u64, kind: ReminderKind) -> String {
    let kind_hint = match kind {
        ReminderKind::Behavioral =>
            "Behavioral rules (preferences/lessons) apply directly without verification.",
        ReminderKind::Factual =>
            "Factual claims (paths, function names, system state) may be stale. \
             Verify against current state before asserting.",
        ReminderKind::Decision =>
            "Decisions reflect what was decided at write time. \
             User may have changed their mind. Confirm if recent answer must follow.",
    };
    format!("This memory ({}) is {} days old. {}", rel_path, age_days, kind_hint)
}

pub fn age_days_from_mtime(mtime: std::time::SystemTime) -> u64 {
    use std::time::SystemTime;
    let now = SystemTime::now();
    let dur = now.duration_since(mtime).unwrap_or_default();
    dur.as_secs() / 86400
}
```

#### Step 2: `http_handlers.rs` 改 ReadMemoryResponse + GrepHit

```rust
#[derive(Serialize)]
pub struct ReadMemoryResponse {
    pub path: String,
    pub content: String,
    pub age_days: u64,                    // ← 新增
    pub freshness_reminder: String,        // ← 新增
}

pub async fn read_memory_handler(Query(q): Query<ReadMemoryQuery>) -> Response {
    let paths = CuratorPaths::default_paths();
    match storage::read_md(&paths, &q.path) {
        Ok(content) => {
            // 算 age_days
            let full_path = paths.memory_root.join(&q.path);
            let age_days = std::fs::metadata(&full_path)
                .ok()
                .and_then(|m| m.modified().ok())
                .map(storage::age_days_from_mtime)
                .unwrap_or(0);
            let kind = storage::classify_path(&q.path);
            let reminder = storage::build_freshness_reminder(&q.path, age_days, kind);
            (StatusCode::OK, Json(ReadMemoryResponse {
                path: q.path,
                content,
                age_days,
                freshness_reminder: reminder,
            })).into_response()
        }
        Err(e) => storage_error_response(e),
    }
}
```

`GrepHit` 已有 `modified_at`。在 `storage.rs::grep_md` 末尾、push 之前补两个字段：

```rust
// storage.rs - GrepHit struct 加：
pub struct GrepHit {
    // 已有字段保留
    pub age_days: u64,                  // ← 新增
    pub freshness_reminder: String,      // ← 新增
}

// grep_md 内部 push 处：
let kind = classify_path(&rel_str);
let age_days = age_days_from_mtime(modified_time);  // 已经在算 modified_at
let reminder = build_freshness_reminder(&rel_str, age_days, kind);
hits.push(GrepHit {
    path: rel_str,
    matched_lines,
    evidence_refs_count,
    status,
    modified_at,
    age_days,
    freshness_reminder: reminder,
});
```

#### Step 3: `recall_agent/prompts/system.md` 末尾追加

```markdown
【处理 read_memory / grep_memory 响应的 freshness 字段】

read_memory 和 grep_memory 的响应里每条都附带 age_days 和 freshness_reminder。

- Behavioral 类（preferences / lessons）：直接套用，不需要额外 verify
- Factual 类（facts / procedures）：如果记忆中含具体路径、函数名、外部资源数值，
  在以此为依据回答前，先用 search_ocr 或 read_segment 等工具核对最新事实
- Decision 类（decisions / open_questions）：如果距今超过 30 天且要把它当成
  "用户当前立场"用，告知用户记忆来自 N 天前并请用户确认是否仍有效

freshness_reminder 是事实提示，不是命令。怎么用由你判断。
```

### 测试要求

`storage.rs` 加：

1. `classify_path_behavioral_for_preferences`
2. `classify_path_behavioral_for_lessons`
3. `classify_path_decision_for_decisions`
4. `classify_path_decision_for_open_questions`
5. `classify_path_factual_for_facts`
6. `classify_path_factual_for_procedures`
7. `classify_path_factual_for_unknown_top_level`
8. `build_freshness_reminder_includes_path_and_age_and_kind_hint`
9. `age_days_from_mtime_handles_future_mtime_returns_zero`
10. `grep_md_response_hits_include_age_days_and_reminder`

`http_handlers.rs` 加：

11. `read_memory_handler_response_includes_age_and_reminder` —— 用 axum testclient 跑

### Key Path Tracing

```
Recall agent calls read_memory(path)
  → http GET /tools/read_memory?path=preferences/x.md
    → read_memory_handler
      ├─ storage::read_md (拿 content)
      ├─ fs::metadata(full_path).modified()
      ├─ storage::age_days_from_mtime
      ├─ storage::classify_path("preferences/x.md") → Behavioral
      └─ storage::build_freshness_reminder
    ← Json{path, content, age_days, freshness_reminder}
↓
Recall agent system prompt 已经告知"处理 freshness_reminder"
↓
模型决定是直接用还是先 verify
```

### 完成标志

- 11 个新测试全过
- 手动 curl `/tools/read_memory?path=<existing-md-file>` 看响应含 `age_days` + `freshness_reminder` 字段
- 手动 curl `/tools/grep_memory?query=...` 看每条 hit 含同两个字段
- bench 跑分（在 baseline 之后）能看到 `evidence_grounding` 维度的 freshness handling 行为

### 自我审查（A-F）

- A. 改动数量：3 个文件（storage.rs + http_handlers.rs + recall_agent/prompts/system.md）
- B. 决策已锁：3 类 ReminderKind 严格按目录前缀机械分类；兜底 Factual
- C. 不破坏现有：所有现有响应字段保留只 add 字段；GrepHit 加字段不破坏序列化（旧客户端忽略未知字段）
- D. 不引入语义字段：`age_days` 是 mtime 计算事实；`freshness_reminder` 是基于路径前缀生成的固定模板
- E. 测试覆盖：11 个单测 + 手动验证
- F. 用户体验：agent 引用 6 个月前记忆时自动告知用户 age + 触发 verify

---

## RP-V2-3: Curator system prompt 加 NO-OP GATE

### 目标

Curator system prompt 强制模型在飞轮 5 步前先答"未来 agent 会因这条而变好吗"。Reactor 同时加 post-hoc check：actions 为空但走完 ReAct 时，记 abstain.reason = `"no_op_gate"`。

### Current Truth

见 §2.4。`reactor.rs::run_loop_inner` 已经在 final summary 处检测 `summary.to_lowercase().contains("abstain")` → 标 `"model_self_abstain"`。RP-3 在这之前加一个 actions-empty 检测。

`schema.rs` `AbstainReason` 是 struct（不是 enum），reason 字段是 String。**不需要改 schema**。

`prompts/system.md` 当前段顺序：
1. 你的工作
2. 飞轮 5 步
3. 硬规则
4. 6 类记忆
5. md 文件约定
6. supersede 半失败恢复
7. 步数预算
8. 你不允许做的
9. 输出

NO-OP GATE 必须**插在飞轮 5 步之前**。

### Implementation Shape

#### Step 1: `prompts/system.md` 在【你的工作】后【飞轮 5 步】前插入新段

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

abstain 时，最后一轮输出格式严格为一行：
ABSTAIN: <一句话原因，引用最相关的 trace 片段>

不要写 md，不要 supersede 任何东西。
```

#### Step 2: `schema.rs` 加 reason 字符串常量（防止拼写漂移）

```rust
// schema.rs 加：
/// AbstainReason.reason 字段的标准值集合。约定字符串而非 enum 是为了向后兼容
/// 旧 ledger 反序列化（reason 是 String 不是 enum）。
pub const ABSTAIN_REASON_NO_OP_GATE: &str = "no_op_gate";
pub const ABSTAIN_REASON_MODEL_SELF: &str = "model_self_abstain";
pub const ABSTAIN_REASON_MAX_STEPS: &str = "max_steps_exceeded";
pub const ABSTAIN_REASON_ALREADY_RUNNING: &str = "already_running";
pub const ABSTAIN_REASON_MODEL_FAILED: &str = "model_call_failed";
```

#### Step 3: `reactor.rs::run_loop_inner` final summary 处加 actions-empty 检测

定位（reactor.rs ≈ line 366-380 的 final summary 处理）：

```rust
let summary = chat_result.content.clone();
state.total_steps = step;

let lower = summary.to_lowercase();

// NEW: actions empty + 走完 ReAct（说明探索了 trace 但什么都没写）
// 优先级高于 model_self_abstain（即使 summary 没说 abstain，也判定为 no_op）
if state.actions.is_empty() && step >= 1 && state.abstain.is_none() {
    state.abstain = Some(AbstainReason {
        reason: ABSTAIN_REASON_NO_OP_GATE.to_string(),
        detail: Some(truncate_for_log(&summary, 240)),
    });
} else if lower.contains("abstain") && state.abstain.is_none() {
    // 已有路径不变
    state.abstain = Some(AbstainReason {
        reason: ABSTAIN_REASON_MODEL_SELF.to_string(),
        detail: Some(truncate_for_log(&summary, 240)),
    });
}
```

注意：现有代码用字面量 `"max_steps_exceeded"` / `"model_self_abstain"` 等。RP-3 **顺带把现有字面量替换成常量**——4 处替换 + 单测同步。

#### Step 4: 加 abstain_rate ledger 统计辅助函数

```rust
// ledger.rs 加：
pub fn count_runs_by_abstain_reason(paths: &CuratorPaths, last_n: usize)
    -> std::io::Result<std::collections::HashMap<String, u32>>
{
    // 读 consumption.jsonl 末尾 last_n 行，按 abstain.reason 计数
    // None abstain → "completed"
    // Some(...) → reason 字符串
}
```

这个函数本期**不强制使用**，留给未来观测；RP-3 只要求实现 + 单测。

### 测试要求

`reactor.rs` 加：

1. `system_prompt_contains_no_op_gate_section` —— scan prompts/system.md
2. `system_prompt_no_op_gate_appears_before_flywheel_5_steps`
3. `system_prompt_no_op_gate_contains_abstain_format_directive`
4. `loop_records_no_op_gate_when_actions_empty_and_step_gt_zero` —— mock provider 返回纯 final summary（无 tool_calls），断言 ledger.abstain.reason == "no_op_gate"
5. `loop_records_model_self_abstain_when_actions_empty_but_summary_says_abstain` —— 注意：现在 actions-empty 优先级**高于** model_self_abstain；这个 test 验证之前的行为没坏（至少 reason 不是空）

`ledger.rs` 加：

6. `count_runs_by_abstain_reason_groups_correctly`
7. `count_runs_by_abstain_reason_handles_empty_ledger`

`schema.rs` 加：

8. `abstain_reason_constants_match_expected_strings`

### 完成标志

- 8 个新测试全过
- 手动 review `prompts/system.md` 含 NO-OP GATE 段且在飞轮 5 步之前
- 实机：跑一次 Curator（fixture 喂"用户问了一次性问题"trace），看 ledger 末尾 abstain.reason == "no_op_gate"
- bench 跑分时（baseline 之后）观察 abstain_rate 在健康区间 30-60%（如果偏离，下一轮 prompt 调整）

### 自我审查（A-F）

- A. 改动数量：4 个文件（prompts/system.md + reactor.rs + schema.rs + ledger.rs）
- B. 决策已锁：no_op_gate 判定条件 = `actions.is_empty() AND step >= 1 AND abstain.is_none()`；优先级高于 model_self_abstain
- C. 不破坏现有：现有 4 种 abstain reason 字符串值不变（替换为常量但值同字面量）；旧 ledger 反序列化不受影响
- D. 不引入语义字段：`abstain_rate` 是计数比例事实
- E. 测试覆盖：8 个新单测
- F. 用户体验：md 目录不再被噪音淹没；ledger 可统计健康度

---

## RP-V2-4: INDEX.md 自动重建 + Recall always-load

### 目标

Curator 在每次 write/supersede 后机械重建 `<memory_root>/INDEX.md`，按 6 类目录分组列出所有 md 文件 + 一行 description + age。Recall agent `build_system_prompt_for_send` 读 INDEX.md 注入到 system prompt。

### Current Truth

见 §2.3 + §2.6。`build_system_prompt_for_send` 当前不接参数。RP-4 必须改签名。

### Implementation Shape

#### Step 1: `storage.rs` 加 `rebuild_index` + IndexTooLarge

```rust
// storage.rs 顶部 const
const INDEX_FILENAME: &str = "INDEX.md";
const INDEX_LINE_HARD_LIMIT: usize = 200;
const INDEX_DESCRIPTION_MAX_CHARS: usize = 80;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageError {
    // 已有
    PathInvalid { reason: String },
    PathOutsideMemoryDirs { rel_path: String },
    FileNotFound { rel_path: String },
    FileAlreadyExists { rel_path: String },
    EvidenceRefMissing(String),
    GrepLimitInvalid,
    Io { reason: String },
    // 新增
    IndexTooLarge { line_count: usize },
}

/// 扫所有 6 类目录的 *.md（不递归 INDEX.md 自己），按目录分组，每条提取首行 +
/// age_days，机械化生成 INDEX.md。Atomic write (.tmp + rename)。
///
/// description 提取规则：
/// - 读首行
/// - 如果以 "# " 开头 → 去掉前缀
/// - 否则取原文
/// - 截断到 INDEX_DESCRIPTION_MAX_CHARS，添加 "..." 后缀
///
/// supersede 标记：如果 md 末尾匹配 "**状态**：superseded_by:<path>"，
/// description 行末追加 "(superseded_by:<path>)"
///
/// Returns:
/// - Ok(()) 写成功
/// - Err(IndexTooLarge { line_count }) 行数 > 200，已写入但调用方应触发清理
pub fn rebuild_index(paths: &CuratorPaths) -> Result<(), StorageError> {
    use std::fmt::Write;
    let mut buf = String::new();
    writeln!(buf, "# Memory Index (auto-generated, do not edit)").ok();
    writeln!(buf, "Generated: {}", chrono::Utc::now().to_rfc3339()).ok();

    let mut total = 0usize;
    let mut lines_after_header = 0usize;

    for dir_name in MEMORY_DIR_NAMES {  // 已有常量 ["decisions","lessons",...]
        let dir = paths.memory_root.join(dir_name);
        if !dir.exists() { continue; }

        let mut entries: Vec<(String, String, u64, Option<String>)> = Vec::new();
        // (rel_path, description, age_days, superseded_by)

        for ent in std::fs::read_dir(&dir).map_err(|e| StorageError::Io { reason: e.to_string() })? {
            let ent = ent.map_err(|e| StorageError::Io { reason: e.to_string() })?;
            let path = ent.path();
            if path.extension().and_then(|s| s.to_str()) != Some("md") { continue; }
            if path.file_name().map(|n| n == "INDEX.md").unwrap_or(false) { continue; }

            let rel = format!("{}/{}", dir_name, path.file_name().unwrap().to_string_lossy());
            let content = std::fs::read_to_string(&path).unwrap_or_default();
            let first_line = content.lines().next().unwrap_or("").trim_start_matches("# ").trim();
            let desc = clip(first_line, INDEX_DESCRIPTION_MAX_CHARS);
            let age = std::fs::metadata(&path).ok()
                .and_then(|m| m.modified().ok())
                .map(age_days_from_mtime)
                .unwrap_or(0);
            let superseded = extract_superseded_by(&content);
            entries.push((rel, desc, age, superseded));
        }
        if entries.is_empty() { continue; }

        entries.sort_by(|a, b| a.2.cmp(&b.2));  // age 升序（最新在前）

        writeln!(buf).ok();
        writeln!(buf, "## {}/", dir_name).ok();
        lines_after_header += 2;
        for (rel, desc, age, superseded) in entries {
            let suffix = match superseded {
                Some(s) => format!(" (superseded_by:{})", s),
                None => String::new(),
            };
            writeln!(buf, "- [{}] — {} · {}d{}", rel, desc, age, suffix).ok();
            lines_after_header += 1;
            total += 1;
        }
    }

    // 写入 INDEX.md (atomic .tmp + rename)
    let target = paths.memory_root.join(INDEX_FILENAME);
    let tmp = paths.memory_root.join(format!("{}.tmp", INDEX_FILENAME));
    std::fs::write(&tmp, &buf).map_err(|e| StorageError::Io { reason: e.to_string() })?;
    std::fs::rename(&tmp, &target).map_err(|e| StorageError::Io { reason: e.to_string() })?;

    if lines_after_header > INDEX_LINE_HARD_LIMIT {
        return Err(StorageError::IndexTooLarge { line_count: lines_after_header });
    }
    Ok(())
}

fn clip(s: &str, max: usize) -> String {
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i >= max { out.push_str("..."); break; }
        out.push(ch);
    }
    out
}

fn extract_superseded_by(content: &str) -> Option<String> {
    // 匹配 "**状态**：superseded_by:<path>" 格式（中文冒号）
    for line in content.lines().rev().take(10) {
        if let Some(rest) = line.strip_prefix("**状态**：superseded_by:") {
            return Some(rest.trim().to_string());
        }
    }
    None
}
```

#### Step 2: `reactor.rs` 在 ReAct 完成且有 actions 时调 rebuild_index

定位（`run_curator_once` 末尾、写 ledger 之后、git commit 之前）：

```rust
// 已有：
let entry = ConsumptionLedgerEntry { ... };
let _ = ledger::append(&paths, &entry);

// NEW: 有写动作就重建 INDEX
if !state.actions.is_empty() {
    match storage::rebuild_index(&paths) {
        Ok(_) => log::info!("[memory_curator] INDEX.md rebuilt ({} actions)", state.actions.len()),
        Err(StorageError::IndexTooLarge { line_count }) => {
            log::warn!("[memory_curator] INDEX.md is {} lines, > {} limit; \
                        next Curator run should supersede oldest", line_count, 200);
        }
        Err(e) => log::error!("[memory_curator] rebuild_index failed: {:?}", e),
    }
}
```

#### Step 3: 改 `recall_agent/session.rs::build_system_prompt_for_send` 签名

```rust
// 旧签名：
// pub fn build_system_prompt_for_send() -> String

// 新签名：
pub fn build_system_prompt_for_send(curator_memory_root: &Path) -> String {
    // ... 已有逻辑（NOW_RFC3339 / NOW_UNIX_MS / NOW_TZ_OFFSET / MAX_STEPS）...

    // 新增：读 INDEX.md
    let index_path = curator_memory_root.join("INDEX.md");
    let index_content = std::fs::read_to_string(&index_path)
        .unwrap_or_else(|_| "(no memory index yet — use grep_memory to discover)".to_string());

    // 200 行硬上限（防 prompt 过大）
    let truncated = if index_content.lines().count() > 200 {
        let head: String = index_content.lines().take(200).collect::<Vec<_>>().join("\n");
        format!("{}\n\n... (truncated at 200 lines; use grep_memory for full search)", head)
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

#### Step 4: 调用点更新

`session.rs::send` 内部一处。需要 from `RecallSession` 拿到 curator memory_root。最简单：

```rust
impl RecallSession {
    // self.paths 是 RecallAgentPaths，有 data_dir
    // 假设 RecallAgentPaths::data_dir 字段或方法存在
    fn curator_memory_root(&self) -> PathBuf {
        // 跟 CuratorPaths::default_paths() 同款推导
        // ~/.cozmio/memory_curator/memory/
        self.paths.data_dir.join("cozmio").join("memory_curator").join("memory")
    }
}

// send() 调用处：
let system_prompt = build_system_prompt_for_send(&self.curator_memory_root());
```

如果 `RecallAgentPaths` 没有 `data_dir` 公共字段，本 RP 加一个；不要重新计算。

#### Step 5: `recall_agent/prompts/system.md` 加占位符段

定位：在工具列表段之后、ReAct 模板之前，加：

```markdown
【已存在的长期记忆 INDEX】

下面是 Curator 自动维护的记忆索引，告诉你 memory 目录下有哪些 md 文件可读。
读全文用 read_memory(path)，搜内容用 grep_memory(query)。
如果用户问的事跟下面任何一条 description 相关，先 read_memory 再答。

{{MEMORY_INDEX}}
```

### 测试要求

`storage.rs` 加：

1. `rebuild_index_groups_by_top_level_dir`
2. `rebuild_index_skips_files_outside_six_dirs`
3. `rebuild_index_extracts_first_line_strips_hash`
4. `rebuild_index_truncates_description_to_80_chars`
5. `rebuild_index_marks_superseded_files`
6. `rebuild_index_writes_atomically_via_tmp_rename`
7. `rebuild_index_returns_err_when_over_200_lines_but_writes_anyway`
8. `clip_handles_unicode_safely`
9. `extract_superseded_by_finds_in_last_10_lines`
10. `extract_superseded_by_returns_none_when_absent`

`recall_agent/session.rs` 改现有测试 + 新加：

11. `build_system_prompt_for_send_substitutes_memory_index`
12. `build_system_prompt_for_send_truncates_oversized_index`
13. `build_system_prompt_for_send_handles_missing_index_gracefully`

`reactor.rs` 加：

14. `run_curator_once_calls_rebuild_index_after_actions` —— mock storage::rebuild_index spy
15. `run_curator_once_skips_rebuild_index_when_no_actions`

### 完成标志

- 15 个新单测全过
- `cargo build -p cozmio --bin cozmio` 通过
- 实机：
  1. Curator 跑一次（fixture 或真），看 `memory/INDEX.md` 生成且格式合法
  2. Recall agent 启动一次 session，trace 第一条 SessionStart 之后的 system message 含 `INDEX` 段
  3. `cozmio.log` 含 `INDEX.md rebuilt (N actions)` 或 `[recall_agent] system prompt loaded with N-line memory index`

### 自我审查（A-F）

- A. 改动数量：4 个文件（storage.rs + reactor.rs + recall_agent/session.rs + recall_agent/prompts/system.md）
- B. 决策已锁：INDEX 路径 `<memory_root>/INDEX.md` / 200 行 cap / 80 字符 description / 6 类硬分组 / atomic .tmp+rename / age 升序排序
- C. 不破坏现有：6 类目录结构不变；read_memory / grep_memory 协议不变；`build_system_prompt_for_send` 签名变了但只 1 个调用点
- D. 不引入语义字段：description 是首行原文截断；age_days 是 mtime 计算；按目录前缀分组不打"主题/重要"标签
- E. 测试覆盖：15 个新单测 + 实机 trace 验证
- F. 用户体验：Recall agent 命中长期记忆概率显著提升；用户 cat INDEX.md 看自己"记忆全景"

---

## 5. 落地顺序

```
   ┌─ RP-V2-1 (idle trigger)         ─┐
   ├─ RP-V2-2 (freshness reminder)   ─┼── 全部并行（不冲突）
   └─ RP-V2-3 (NO-OP gate)           ─┘
                                       ↓
                                    RP-V2-4 (INDEX.md + always-load)
                                    串行（依赖 RP-2 的 freshness 字段）
```

**子 agent 派发命令（subagent-driven-development skill）**：

1. 三个并行子 agent 启动 RP-V2-1 / RP-V2-2 / RP-V2-3
2. 等三个全部 verification-before-completion 通过
3. 一个串行子 agent 启动 RP-V2-4
4. RP-V2-4 verification 通过后，更新 `verification/last_result.json` + `feature_list.json` + `claude-progress.txt`
5. AGENTS.md 同步：模块职责段加 INDEX.md / freshness reminder 字段说明（≥2 点改动 → 必须）

---

## 6. 口子词扫描清单

执行者完成所有 RP 后跑：

```powershell
cd D:\C_Projects\Agent\cozmio
$forbidden = @(
    'importance', 'is_oscillating', 'is_focused', 'just_arrived',
    'last_switch_direction', 'stuck', 'task_stage', 'user_intent',
    'workspace_hint', 'urgency', 'auto_remember_model_output',
    # 本计划禁词：4 个 RP 字段不能加 _score / _priority / _importance
    'idle_score', 'idle_priority',
    'staleness_score', 'staleness_priority',
    'reminder_importance', 'index_priority',
    'memory_value', 'memory_quality_score',
    'no_op_score', 'abstain_quality'
)
$diffFiles = git diff --name-only HEAD~5..HEAD
foreach ($w in $forbidden) {
    foreach ($f in $diffFiles) {
        if (Test-Path $f) {
            $hits = Select-String -Path $f -Pattern $w -SimpleMatch -ErrorAction SilentlyContinue
            if ($hits) { Write-Error "FORBIDDEN WORD '$w' in $f"; exit 1 }
        }
    }
}

# Scope 出格保护
foreach ($f in $diffFiles) {
    $allowed = (
        $f -match '^(cozmio/src-tauri/src/(memory_curator|recall_agent)/' +
        '|verification/last_result\.json' +
        '|claude-progress\.txt' +
        '|feature_list\.json' +
        '|AGENTS\.md' +
        '|docs/superpowers/(plans|specs)/2026-05-24-)'
    )
    if (-not $allowed) {
        Write-Error "OUT OF SCOPE: $f"
        exit 1
    }
}

Write-Output "All scans passed"
```

---

## 7. 自我审查（计划层面 A-F）

- A. **每个 RP 可独立交付**：✅ RP-1/2/3 并行（不同文件、不同协议字段、不同 system prompt）；RP-4 串行（要 RP-2 的 freshness 字段写完才接得上 INDEX）
- B. **没给执行者留决策熵**：每个 RP 都给死阈值（30min / 50k / 200 行 / 80 字符）+ 文件:行 + expected outcome + reason 字符串常量
- C. **不强制并行**：RP-1/2/3 可并行也可串行；RP-4 必须最后
- D. **不改 spec 既有概念**：原 Curator spec §0/§2/§4/§5/§9 全部生效；本计划只增不删；schema 只 add variant；旧 ledger 反序列化兼容
- E. **挂得上 flywheel**：RP-4 完成后更新 `verification/last_result.json` + `claude-progress.txt` + `feature_list.json` + `AGENTS.md`
- F. **整体闭环**：4 个 RP 落地后跑一次 bench 应该看到（baseline 对照之后）：abstain_rate 进入 30-60%、INDEX always-loaded 提升 grep_memory 命中、freshness reminder 减少 6 个月前记忆乱用

---

## 8. Done Criteria（全部满足才算完）

- [ ] **RP-V2-1**：8 个新单测全过 + 实机验证 30min idle 后真触发 + cozmio.log 含 `TraceAccumulatedAfterIdle { idle_secs: 1NNN, tokens: NNNN }`
- [ ] **RP-V2-2**：11 个新单测全过 + curl 实测响应含 age_days + freshness_reminder
- [ ] **RP-V2-3**：8 个新单测全过 + prompts/system.md NO-OP GATE 在飞轮 5 步前 + 一次 fixture 跑出 ledger.abstain.reason == "no_op_gate"
- [ ] **RP-V2-4**：15 个新单测全过 + INDEX.md 实测生成 + Recall trace 含 INDEX 段
- [ ] §6 口子词扫描通过
- [ ] §6 scope 出格扫描通过
- [ ] `cargo build -p cozmio --bin cozmio` 通过
- [ ] `cargo test -p cozmio memory_curator` + `cargo test -p cozmio recall_agent::session` 全过
- [ ] `verification/last_result.json` 含 `memory_curator_v2_hardening` 段（4 RP outcome 摘要 + 实机证据路径）
- [ ] `feature_list.json` 加 `MEMORY-CURATOR-V2-HARDENING` 条目
- [ ] `claude-progress.txt` Current focus 加 `Memory Curator v2 Flywheel Hardening COMPLETE` 段
- [ ] `AGENTS.md` 模块职责段同步（推理记忆层加 INDEX.md / freshness reminder / NO-OP gate / idle trigger 字段说明）
- [ ] git commit message 第一行含 `[AGENTS.md]` 前缀（≥ 2 点改动）

---

## 9. Out of Scope（明确不做的事）

- **不重写原 Curator spec / Recall spec / Screen Memory spec / Fact Stream spec** —— 本计划是增量
- **不改 6 类目录结构** —— decisions / lessons / preferences / procedures / facts / open_questions 不变
- **不改 evidence_ref 硬规则** —— `[frame_id:...]` / `[segment_id:...]` 仍必填
- **不改 Curator 5 工具集** —— read_trace / read_memory / grep_memory / write_memory / supersede_memory 不变
- **不改 Recall 7 工具集** —— search_ocr / list_segments / read_segment / get_screenshot / get_neighbors / read_memory / grep_memory 不变
- **不引入新 Tauri command** —— 全部走 agent_query_api HTTP
- **不引入新依赖** —— Cargo.toml 不动
- **不改 OCR / 实机闭环 RP-1/2/3 / capture-probe** —— 那些是另一份计划
- **不部署到 cozmio.net** —— 纯本地
- **不动 web/ 前端** —— 跟主链路无关
- **不优化 bench 跑分本身** —— 本计划只要求 bench 能跑出新 baseline；改善是后续独立计划
- **不实现 abstain_rate 监控 UI** —— `count_runs_by_abstain_reason` 函数实现 + 单测，但不接前端面板
- **不做 INDEX.md 自动清理** —— `IndexTooLarge` 只 log warn，靠下一轮 Curator prompt 自己处理（不 enforce）

---

## 10. Glossary（本计划新词）

- **idle-based trigger**：基于"距离用户最后一次 Recall SessionEnd 的秒数"决定是否启动 Curator
- **TraceHardLimit**：trace 累积 > 50k tokens 强制启动 Curator，绕过 idle 检查
- **NO-OP GATE**：Curator system prompt 第一步强制问"未来 agent 会因这条变好吗"，不会就 abstain
- **abstain reason 常量**：`schema.rs` 里约定的 5 个字符串值（避免拼写漂移）
- **freshness reminder**：read_memory / grep_memory 响应自动附带的 age_days + verify 提示
- **ReminderKind**：按目录前缀机械分类的提示种类（Behavioral / Factual / Decision）
- **INDEX.md**：Curator 在 memory_root 下机械化生成的"记忆全景"索引，最多 200 行
- **always-loaded index**：Recall agent system prompt 永远含 INDEX 内容（不调 grep 就知道有什么记忆）
- **abstain_rate**：Curator 跑 N 次中 outcome=no_op_gate 的比例，业界共识健康区间 30%-60%

---

## 11. Tier 锁定

本计划是 **Tier 2（锁定计划）**。

理由：
- 多 agent 协作（Curator + Recall 共享 INDEX.md / freshness reminder）
- 跨进程时序（trigger 改 idle-based 涉及 Curator 与 Recall 进程交互）
- schema/protocol 改动（ReadMemoryResponse / GrepHit 加字段、TriggerReason 加 variant、StorageError 加 variant）
- Curator system prompt 关键改动（NO-OP gate 影响每一次 Curator 运行）
- 执行 trace 闭环：必填，每个 RP 都有 ledger + verification 输出

不允许跳过任何 RP。任何 RP 不通过完成标志，整体计划不算落地。

---

## 12. 衔接

本计划锁定后：

- 执行者用 `subagent-driven-development` skill 派 RP-V2-1 / RP-V2-2 / RP-V2-3 **并行**
- 每个 RP 完工时用 `verification-before-completion` skill 跑 §8 的对应 Done Criteria
- 三个 RP 全过后，**串行**做 RP-V2-4（要 RP-2 的 freshness 字段先落地）
- RP-V2-4 完成后：
  1. 更新 `verification/last_result.json`（追加 memory_curator_v2_hardening 段）
  2. 更新 `feature_list.json`（加 MEMORY-CURATOR-V2-HARDENING 条目）
  3. 更新 `claude-progress.txt`（Current focus 加 Memory Curator v2 Hardening COMPLETE）
  4. 更新 `AGENTS.md`（模块职责段同步——≥ 2 点改动必须）
  5. git commit + push（commit message 第一行含 `[AGENTS.md]` 前缀，例：`[AGENTS.md] Memory Curator v2 flywheel hardening: idle trigger + NO-OP gate + freshness reminder + INDEX.md`）

**不要跳过任何 RP；不要在 RP-V2-4 之前跑 bench**——那会把"基线"和"新行为"混在一起，无法对比。
