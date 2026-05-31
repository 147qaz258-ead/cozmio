# Memory Compression Flywheel — 实施计划

Date: 2026-05-28
Spec: `docs/superpowers/specs/2026-05-28-memory-compression-flywheel-design.md`
Anchor: `docs/superpowers/specs/2026-05-27-world-anchor.md`
Type: Agent 系统型 → Tier 2

---

## Acceptance Evidence

### 主路径 → 验收证据

- **画面**：Curator 在用户不活跃 10 分钟后自动触发，从 world projection 读取屏幕活动 facts，写入 memory md 文件
- **证据**：
  - M1：`git log master --since=2026-05-28 -- cozmio/src-tauri/src/memory_curator/` 非空
  - M2：`main.rs` 中 `spawn_trigger_loop` 调用仍然存在（不依赖 feature flag）
  - M3：`cozmio.log` 出现 `[memory_curator] trigger fired: WorldProjection` + `read_world` tool call
  - M3：`%LOCALAPPDATA%\cozmio\memory_curator\consumption.jsonl` 最后一条 `actions` 非空，`abstain` 为 null
  - M3：`%LOCALAPPDATA%\cozmio\memory\{facts,procedures,preferences,decisions,lessons,open_questions}\` 下出现 `.md` 文件，mtime 在 10 分钟内
  - M3：`%LOCALAPPDATA%\cozmio\memory_curator\world_cursor.json` 存在，`last_event_idx > 0`

### 边界场景 → 验收证据

- **画面**：world projection 没有新 events（cursor 已到最新）→ Curator 不触发
- **证据**：`cozmio.log` 无新的 `[memory_curator] trigger fired` 行；`world_cursor.json` 的 `last_event_idx` 不变

- **画面**：OCR 数据稀疏 → Curator abstain
- **证据**：`consumption.jsonl` 最后一条 `abstain.reason == "no_op_gate"`

### 失败场景 → 验收证据

- **画面**：ollama 不可用 → consumption.jsonl 记录 abstain: model_call_failed
- **证据**：`consumption.jsonl` 最后一条 `abstain.reason == "model_call_failed"`

### 不属于这次的 → 不在验收范围

- Presence injection（此刻/不久前的实时注入）— 世界锚点 §4，独立 spec
- 两层系统（extractMemories + autoDream）— 未来阶段
- 前端记忆查看 UI — 独立 spec

---

## RP-1：Cursor 机制 + world projection 读取函数

**Current Truth**
- `cozmio/src-tauri/src/memory_curator/paths.rs:1-48` — CuratorPaths 定义了 `memory_root`, `memory_dirs`, `ledger_file`, `index_md_path`，没有 world cursor 相关字段
- `cozmio/src-tauri/src/world_projector/paths.rs:19-47` — WorldProjectorPaths 定义了 `world_root`, `current_md_path`, `days_dir`，`day_md_path(date)` 返回 `<days_dir>/<YYYY-MM-DD>.md`
- `cozmio/src-tauri/src/memory_curator/tools.rs:17-23` — CURATOR_ALLOWED_TOOLS 有 5 个：read_trace / read_memory / grep_memory / write_memory / supersede_memory
- `cozmio/src-tauri/src/memory_curator/tools.rs:63-73` — ReadTraceArgs { session_id, from_event_idx, limit }
- `cozmio/src-tauri/src/memory_curator\tools.rs` 中 `dispatch()` 函数处理 read_trace 调用，内部调 `read_trace_file()`

**Implementation Shape**
```rust
// 在 paths.rs 中添加
pub struct WorldCursor {
    pub date: String,          // "2026-05-28"
    pub last_event_idx: usize, // 已消费到第 N 个 event
}

impl CuratorPaths {
    pub fn world_cursor_path(&self) -> PathBuf {
        self.memory_root.join("world_cursor.json")
    }
}

// 新文件 world_reader.rs
pub fn read_world_projection(
    world_paths: &WorldProjectorPaths,
    cursor: &WorldCursor,
    batch_size: usize, // 建议 200
) -> Result<(Vec<WorldEvent>, usize), WorldReadError>
// 返回 (events, new_cursor_idx)
// 解析 world/days/<date>.md 的 markdown sections
// 从 cursor.last_event_idx 开始，取 batch_size 个 events
```

**Key Path Tracing**
```
world_cursor.json → read_world_projection() → Vec<WorldEvent> → reactor 上下文 → 模型消费 → write_memory → 更新 world_cursor.json
```

**Risk → Detection**
| 风险 | 怎么发现 |
|------|----------|
| cursor 文件 JSON 格式错误 | read_world_projection 返回 Err → reactor abstain → consumption.jsonl 有记录 |
| world/days/<date>.md 不存在（当天没跑 world_projector） | 返回空 events → 不触发 Curator |
| 跨天时 cursor date 不匹配 | 检测 date 变化 → 重置 last_event_idx = 0 |

**口子词扫描**：无

**Acceptance Evidence**
- [ ] `world_cursor_path()` 返回正确路径
- [ ] `read_world_projection()` 能解析 `world/days/2026-05-28.md` 的前 200 个 events
- [ ] cursor JSON 序列化/反序列化 round-trip 通过
- [ ] 跨天 cursor 重置逻辑正确

---

## RP-2：触发条件改造 + schema 扩展

**Current Truth**
- `cozmio/src-tauri/src/memory_curator/trigger_monitor.rs:1-9` — 注释说明三个触发条件：trace tokens > 5000 / UserFeedback / md file > 8000 tokens
- `cozmio/src-tauri/src/memory_curator/trigger_monitor.rs:25-28` — TriggerContext { paths, recall_paths }
- `cozmio/src-tauri/src/memory_curator/trigger_monitor.rs:42-79` — spawn_trigger_loop：60s tick → debounce_ok → check_triggers → run_curator_once
- `cozmio/src-tauri/src/memory_curator/schema.rs` — TriggerReason enum 有 9 个 variant（Bootstrap/TraceAccumulated/HighPriorityFeedback/MemoryFileOversized/TraceAccumulatedAfterIdle/TraceHardLimit/IdleReflection/NightlySchedule/Manual）
- `cozmio/src-tauri/src/memory_curator/schema.rs` — `TRIGGER_TICK_SECS = 60`, `TRIGGER_DEBOUNCE_SECS = 300`

**Implementation Shape**
```rust
// schema.rs 新增
pub const IDLE_TRIGGER_SECS: u64 = 600; // 10 分钟
pub const WORLD_EVENTS_THRESHOLD: usize = 100;

// TriggerReason 新增 variant
WorldProjection { idle_secs: u64, new_events: usize }

// trigger_monitor.rs 改造
// TriggerContext 增加 world_paths: WorldProjectorPaths
// check_triggers 改为：
//   1. debounce_ok（不变）
//   2. 检查 idle_secs_since_last_recall >= IDLE_TRIGGER_SECS
//   3. 检查 world projection 新 events >= WORLD_EVENTS_THRESHOLD（读 cursor 对比）
//   4. 两者都满足 → 返回 TriggerReason::WorldProjection
```

**Key Path Tracing**
```
tick (60s) → debounce_ok → idle check → world events check →
  → if both pass: TriggerReason::WorldProjection → reactor::run_curator_once
  → if either fails: continue (next tick)
```

**Risk → Detection**
| 风险 | 怎么发现 |
|------|----------|
| idle_secs_since_last_recall 函数不存在 | 需要从现有代码中找到或实现 idle 检测 |
| world projection 文件锁（world_projector 正在写） | markdown 文件是原子写（.tmp + rename），读端拿到的是完整文件 |
| 触发频率太高（每 10 分钟 idle 就触发） | debounce 300s + world events threshold 100 双重限制 |

**口子词扫描**：无

**Acceptance Evidence**
- [ ] `TriggerReason::WorldProjection` variant 存在
- [ ] `check_triggers()` 在 idle >= 10min + events >= 100 时返回 Some(WorldProjection)
- [ ] `check_triggers()` 在 idle < 10min 时返回 None
- [ ] `check_triggers()` 在 events < 100 时返回 None
- [ ] 现有触发条件（Bootstrap/TraceAccumulated 等）仍然保留或被 WorldProjection 替代

---

## RP-3：工具替换 + reactor 适配

**Current Truth**
- `cozmio/src-tauri/src/memory_curator/tools.rs:17-23` — CURATOR_ALLOWED_TOOLS: read_trace / read_memory / grep_memory / write_memory / supersede_memory
- `cozmio/src-tauri/src/memory_curator/tools.rs:63-73` — ReadTraceArgs { session_id, from_event_idx, limit }
- `cozmio/src-tauri/src/memory_curator/tools.rs` — dispatch() match arm 处理 "read_trace" → read_trace_file()
- `cozmio/src-tauri/src/memory_curator/reactor.rs:426` — `"read_trace" =>` match arm 在 reactor 的 tool_call 处理中
- `cozmio/src-tauri/src/memory_curator/http_handlers.rs:92-146` — read_trace_handler HTTP endpoint

**Implementation Shape**
```rust
// tools.rs 改造
// 1. CURATOR_ALLOWED_TOOLS 改为：
pub const CURATOR_ALLOWED_TOOLS: &[&str] = &[
    "read_world",      // 替代 read_trace
    "read_memory",
    "grep_memory",
    "write_memory",
    "supersede_memory",
];

// 2. ReadTraceArgs → ReadWorldArgs
#[derive(Debug, serde::Deserialize)]
pub struct ReadWorldArgs {
    pub date: String,           // "2026-05-28"
    pub from_event_idx: usize,  // cursor 位置
    #[serde(default = "default_read_world_limit")]
    pub limit: usize,           // 建议 200
}

// 3. dispatch() 新增 "read_world" match arm
//    调用 world_reader::read_world_projection()
//    返回 events JSON

// reactor.rs 改造
// 构建 system prompt 时注入 world projection facts
// tool_call 处理中 "read_world" → 调 read_world_projection
// 每次 run 结束后更新 world_cursor.json
```

**Key Path Tracing**
```
reactor.run_curator_once() →
  → 构建 system prompt (含 world projection 初始 facts)
  → ReAct loop:
      → model 输出 tool_call: read_world(date, from_event_idx)
      → dispatch("read_world") → read_world_projection() → events JSON
      → model 观察 events，决定是否 write_memory
  → ReAct 结束 → 更新 world_cursor.json + consumption.jsonl
```

**Risk → Detection**
| 风险 | 怎么发现 |
|------|----------|
| 模型不知道调 read_world（工具名改了） | system prompt 写明工具名 + 工具描述 |
| read_trace HTTP handler 还在（旧代码残留） | 保留 HTTP handler 但标记 deprecated，或直接删除 |
| integration_tests 调 read_trace 会失败 | 更新 integration_tests 改用 read_world |

**口子词扫描**：无

**Acceptance Evidence**
- [ ] `CURATOR_ALLOWED_TOOLS` 包含 "read_world" 不包含 "read_trace"
- [ ] `dispatch("read_world", ...)` 返回 events JSON
- [ ] reactor 成功调用 read_world tool
- [ ] `world_cursor.json` 在 run 结束后更新
- [ ] 现有 integration_tests 更新后通过

---

## RP-4：System prompt 重写 + flywheel 同步

**Current Truth**
- `cozmio/src-tauri/src/memory_curator/prompts/system.md:1-99` — 当前 prompt 基于 "读 trace（用户和 Recall Agent 的对话历史）"
- `cozmio/src-tauri/src/memory_curator/system_prompt.rs:1-29` — build_curator_system_prompt() 替换 {{MAX_STEPS}} 占位符
- `cozmio/src-tauri/src/memory_curator/reactor.rs` — 注入 system prompt 到 ReAct 循环

**Implementation Shape**
```markdown
# system.md 重写

你是 Cozmio 的记忆整理器。

你的任务：观察屏幕活动事实，压缩成持久记忆文件。

【你的工作】
- 读 world projection（用户在屏幕上做了什么 — 窗口切换、应用使用、OCR 文字）
- 读已有 memory md
- 决定哪些值得长期记下来 / 修订 / 标记过期

【NO-OP GATE — 写入前必答】

ReAct 第一步前必须先答：未来 agent 会因为我这次写入而表现更好吗？

如果以下任一为真，直接 abstain：
- 屏幕活动全是系统事件（OCR daemon 启动、cozmio 自身窗口）
- 没有重复出现的模式
- 没有用户偏好 / 操作流程 / 环境事实信号

如果以下任一为真，值得记：
- 同一应用/窗口反复出现 → 可能是用户的工作模式
- 用户在多个应用间切换 → 可能是工作流程
- OCR 文字包含稳定的操作模式

【飞轮 5 步】（不变）

【硬规则】（不变，evidence_ref 改为 [frame_id:...] 来自 world projection）

【工具】
- read_world(date, from_event_idx, limit) — 读屏幕活动事实
- read_memory(path) — 读已有记忆
- grep_memory(query) — 搜索记忆
- write_memory(category, content, evidence_ref) — 写新记忆
- supersede_memory(path, reason, new_ref) — 废弃旧记忆
```

**Key Path Tracing**
```
system.md → system_prompt.rs::build_curator_system_prompt() → reactor 注入 → 模型读到新 prompt → 调 read_world → 写记忆
```

**Risk → Detection**
| 风险 | 怎么发现 |
|------|----------|
| 模型仍然 abstain（prompt 太保守） | consumption.jsonl 连续 5 条 abstain → 调 prompt |
| 模型不调 read_world（不知道有这个工具） | system prompt 明确列出工具 + 工具描述 |
| evidence_ref 格式不对 | 现有 evidence_ref.rs 验证逻辑不变 |

**口子词扫描**：无

**Acceptance Evidence**
- [ ] `system.md` 不包含 "trace" / "Recall Agent" / "对话历史"
- [ ] `system.md` 包含 "read_world" / "屏幕活动事实" / "world projection"
- [ ] `system_prompt.rs` 测试通过（占位符替换正确）
- [ ] `cargo check` 0 errors
- [ ] `cargo test --lib --no-run` pass

---

## Flywheel 同步（RP-5）

- `feature_list.json`：新增 `MEMORY-COMPRESSION-FLYWHEEL-2026-05-28` 条目
- `claude-progress.txt`：更新当前焦点 + 下一步
- `verification/last_result.json`：记录验证结果

---

## M1/M2/M3 三层证据

| 层 | 证据 |
|----|------|
| M1 | `git log master --since=2026-05-28 -- cozmio/src-tauri/src/memory_curator/` 非空 |
| M2 | `grep -n "spawn_trigger_loop" main.rs` 命中（不依赖 feature flag） |
| M3 | `cozmio.log` 出现 `[memory_curator] trigger fired: WorldProjection` |
| M3 | `memory_curator/consumption.jsonl` 最后一条 actions 非空 |
| M3 | `memory_curator/world_cursor.json` 存在且 last_event_idx > 0 |
| M3 | `memory/{category}/*.md` 文件 mtime 在 run 后 10 分钟内 |

---

## A-F 自我审查

**A. Spec 输入完整？**
- [x] 已读 spec（路径写在计划开头）
- [x] Success Picture 的每一条都翻译成了 Acceptance Evidence
- [x] Reframing 讨论被尊重（选定 B，没回头实现 A 或 C）

**B. Current Truth 真实？**
- [x] 每个 RP 的 Current Truth 都是从仓库读出来的
- [x] 引用的行号 / 文件名都对得上当前 HEAD

**C. 数据流闭环？**
- [x] RP-1: cursor → read_world → events → reactor
- [x] RP-2: tick → idle check → events check → trigger
- [x] RP-3: reactor → dispatch("read_world") → read_world_projection → events JSON
- [x] RP-4: system.md → build_prompt → reactor → 模型

**D. 风险都映射到了检测？**
- [x] 每个 RP 有 Risk → Detection 表

**E. 口子词清零？**
- [x] grep 计划全文，无口子词

**F. 验证可机械执行？**
- [x] Acceptance Evidence 全部是命令 / 文件 / 日志
- [x] M1/M2/M3 三层证据已写

---

## 执行顺序

```
RP-1 (cursor + world_reader)
  ↓
RP-2 (trigger 条件改造)  ← 依赖 RP-1 的 world_reader
  ↓
RP-3 (工具替换 + reactor 适配)  ← 依赖 RP-1 + RP-2
  ↓
RP-4 (system prompt 重写)  ← 依赖 RP-3
  ↓
RP-5 (flywheel 同步)
```

RP-1 和 RP-2 可以部分并行（schema 改动独立），但 RP-3 依赖两者都完成。
