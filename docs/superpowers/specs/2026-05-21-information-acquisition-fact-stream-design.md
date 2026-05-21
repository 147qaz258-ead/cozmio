# 信息获取层事实化重构 (Fact Stream)

Date: 2026-05-21
Status: Superseded by 2026-05-21-screen-memory-design.md
Scope: 桌面端 `cozmio/src-tauri/` — `window_monitor.rs` / `main_loop.rs` / `scene_packet.rs` / `screenpipe_adapter.rs`，新增 `fact_stream` 与 `agent_query_api` 模块
Type: Agent 系统型（信息源头层；下游 agent 自行回看历史做语义判断）

---

## 1. 背景与问题

### 1.1 现状

`window_monitor.rs::compute_context()` 当前返回 `ProcessContext`，字段如下：

```rust
struct ProcessContext {
    stay_duration_seconds: u32,
    switches_in_last_minute: u32,
    rapid_switch_intervals_under_5s: u32,    // ← 语义判断
    foreground_changed_within_5s: bool,       // ← 语义判断
}
```

主循环 (`main_loop.rs`) 每次窗口标题变化 → 调用 `compute_context()` → 把 `ProcessContext` 拼进 prompt → 调模型。

`ScenePacket`（`scene_packet.rs`）顶部声明：
> Forbidden fields: `intent`, `stuck`, `task_stage`, `is_oscillating`, `recommended_action`...

但 `rapid_switch_intervals_under_5s` 与 `foreground_changed_within_5s` 在精神上与 `is_oscillating` 等价——都是代码替模型决定语义阈值（"5 秒以内的切换叫 rapid"），再以"事实"伪装喂给模型。

`AGENTS.md` 第 52-58 行已点名：`window_monitor.rs:52-58` 为语义边界违规位置。

### 1.2 这是"信息源头污染"问题

- **下游模块（`memory_consolidation`、`context_admission`、`context_compiler` 等）所有数据都源自此处**
- 源头如果带语义标签，下游再纯粹也无法挽回
- 等于在错误的输入上做正确的事

### 1.3 论文对照

ProAgentBench (arXiv 2602.04482) 的采集范式（来自项目精读笔记 `docs/论文研究/ProAgentBench...md`）：

> 用 LifeTrace 收集电脑使用数据，包括每秒 1 张屏幕截图，以及应用使用日志，比如时间戳、应用名称、窗口标题。系统会根据应用切换和时间连续性，把用户活动切成一个个 event。

论文的"5 分钟历史窗口"是**模型的输入历史长度**，不是采集层的计算。代码层只采集原始时间序列，"什么算 rapid switching"由模型在 5 分钟序列上自行判断。

### 1.4 这次重构要解决什么

把 `window_monitor` 从"边采边判断"改成"只采集事实，agent 自己回看历史序列做语义判断"。

不解决：memory 模块命名混乱、context 模块边界、UI 一致性、视频/OCR、其他 70+ 个未对齐的 spec。这些是后续独立 spec 的范围。

---

## 2. 不在范围内（明确划线）

| 事项 | 处理方式 |
|---|---|
| 视频录屏与 OCR 文本索引 | 留 schema 接口（`VisualRef::VideoSegment` / `VisualRef::OcrText`），本 spec 不实现 |
| MCP server 包装 | 留 HTTP 路由分层，未来在 HTTP API 之上加 MCP 层；本 spec 不实现 |
| 截图保留期/清理策略 | 不实现，先跑数据看实际占用再决定 |
| `memory_*` 模块命名混乱 | 本 spec 不动 |
| `context_admission` / `context_compiler` 边界 | 本 spec 不动；下游模块按新事实流改造是独立 spec |
| `screenpipe_adapter` 是否合并到 fact_stream | 本 spec 仅记录其与新事实流并存的过渡状态；统一是独立 spec |
| Sidebar / 工作台 UI 改造 | 本 spec 不动 |
| 配额、隐私过滤、敏感信息脱敏 | 本 spec 仅保证字段最小化（不存键盘输入、不存剪贴板）；进一步隐私层是独立 spec |

---

## 3. 锁定决策

| 决策点 | 选择 | 理由 |
|---|---|---|
| **采集策略** | B：变化触发 + 心跳兜底 | 比 1Hz 论文派省 30 倍数据量；比自适应间隔更纯粹（无隐性语义） |
| **心跳间隔** | 30 秒 | 5 分钟窗口能给模型 10 个采样点，刚好够重建用户注意力粒度 |
| **何为"变化"** | `window_title` 与 `process_name` 两字段精确字符串相等才算"未变"；任一不等就 append；用 `trigger_reason` 标注采集触发原因 | 代码不替模型判断"什么算有意义的变化"；模型回看时自己判断 |
| **截图** | WindowChange 时存 PNG，Heartbeat 不存截图；schema 用 `VisualRef` enum 留视频/OCR 接口 | 心跳无视觉信息丢失（文本能表达），变化点必带视觉证据；schema 留扩展槽 |
| **agent 取数接口** | 本地 HTTP API（127.0.0.1，token 鉴权）；为 MCP 留路由分层 | 强制 dogfooding（本地 qwen 也走 HTTP）；HTTP 是地基永远不废；MCP 协议尚在演化先不绑 |

---

## 4. 架构

### 4.1 模块边界

```
┌──────────────────────────────────────────────────────────────┐
│                  Cozmio 桌面端 (Rust / Tauri)                │
│                                                              │
│  ┌──────────────────┐                                       │
│  │ window_capture   │  原生采集（capture_all / 系统 API）   │
│  │  (内部子模块)    │                                       │
│  └────────┬─────────┘                                       │
│           ▼                                                  │
│  ┌──────────────────┐                                       │
│  │  fact_stream     │  ← 新模块（核心）                      │
│  │  - sampler       │     采集调度（30s 心跳 + 变化触发）     │
│  │  - writer        │     append-only 写入                  │
│  │  - reader        │     按时间范围读取                     │
│  │  - storage       │     磁盘文件结构                       │
│  │  - schema        │     WindowSnapshot / VisualRef enum   │
│  └────────┬─────────┘                                       │
│           │                                                  │
│           ▼                                                  │
│  ┌──────────────────┐                                       │
│  │ agent_query_api  │  ← 新模块（接口）                      │
│  │  (HTTP server)   │     127.0.0.1 + token 鉴权            │
│  └────────┬─────────┘                                       │
│           │                                                  │
│           ▼ HTTP                                             │
│  ┌──────────────────┐    ┌─────────────────┐                │
│  │  main_loop       │    │ external agent  │                │
│  │  (内部 client)   │    │ (Claude Code…)  │                │
│  │  通过 HTTP 取数  │    │ 通过 HTTP 取数  │                │
│  └──────────────────┘    └─────────────────┘                │
└──────────────────────────────────────────────────────────────┘
```

**关键约束**：
- 主循环 `main_loop.rs` 不再直接持有 `WindowMonitor` 状态——改为通过本地 HTTP API 读取 `fact_stream`。这是强制 dogfooding。
- `fact_stream::reader` 是 Rust 内部 API，但**只对 `agent_query_api` 暴露**；其他模块（含 `main_loop`）必须走 HTTP 才能拿数据。
- `fact_stream::writer` 由 `sampler` 独占调用，单写者。

### 4.2 数据流

```
桌面 OS 状态
   │
   ▼ window_capture::capture_all()  每 30s 或检测到 title 变化时触发
WindowSnapshot { ...原始字段..., trigger_reason }
   │
   ▼ fact_stream::writer::append(snapshot)
JSONL 行写入 data_dir/fact_stream/YYYY-MM-DD/snapshots.jsonl
（如 trigger_reason==WindowChange）→ PNG 写入 screenshots/YYYY-MM-DD/<id>.png
   │
   │
   ▼ ⏱ agent 触发时（用户主动 / 主循环 tick）
agent_query_api::GET /timeline?from=<ts>&to=<ts>
   │
   ▼ fact_stream::reader::range(from, to)
读 JSONL（按日期分片定位）→ 返回 snapshot[] 序列
   │
   ▼ 模型/agent 拿到原始序列
模型在序列上自行判断 rapid_switch / stay / 任务边界（语义层）
```

### 4.3 与现有代码的关系

| 现有模块 | 改动 |
|---|---|
| `window_monitor.rs` | 拆解为：`fact_stream::sampler`（采集调度）+ `window_capture` 子模块（原生 OS 调用）。**删除** `compute_context` 整个函数与 `ProcessContext` 结构 |
| `main_loop.rs` | 不再调 `compute_context`；改为通过 HTTP `GET /timeline?from=<now-300>&to=<now>` 拿 5 分钟序列拼到 prompt |
| `scene_packet.rs` | 删除依赖 `ProcessContext` 的字段；新增字段 `recent_snapshot_refs: Vec<String>`（snapshot id 列表，让模型/下游可按需回查）；`Forbidden fields` 列表新增 `rapid_switch*` / `stay_duration*` / `*_changed_within_*s` |
| `screenpipe_adapter.rs` | 不动；与 `fact_stream` 并存；统一是独立 spec |
| `memory_consolidation` / `context_*` 模块 | 不动；它们读到的 `ScenePacket` 字段名变化已通过 schema 兼容（旧字段缺省值留空） |

---

## 5. 数据 Schema

### 5.1 WindowSnapshot

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowSnapshot {
    pub id: String,                  // ULID，时序可排
    pub timestamp: i64,              // Unix epoch seconds
    pub timestamp_ms: i64,           // Unix epoch milliseconds（细粒度）
    pub trigger_reason: TriggerReason,

    pub window_title: String,
    pub process_name: String,
    pub pid: u32,
    pub cwd: Option<String>,
    pub screen_rect: ScreenRect,

    pub visual_ref: Option<VisualRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum TriggerReason {
    WindowChange,    // window_title 或 process_name 与上一条不等
    Heartbeat,       // 距离上一条 append ≥ 30 秒
    Bootstrap,       // 进程启动时的第一条
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenRect {
    pub x: i32, pub y: i32,
    pub width: u32, pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum VisualRef {
    Png { path: String },                              // 本 spec 实现
    VideoSegment { path: String, offset_ms: u64 },     // 未来：视频接入扩展槽
    OcrText { text: String, model: String },           // 未来：OCR 文本扩展槽
}
```

**字段最小化原则**：
- `cwd` 只在能从 OS API 拿到时填；拿不到就 `None`，不调用任何派生计算
- `screen_rect` 是 OS 直接给的事实，无判断
- 不存键盘输入、不存剪贴板、不存网络请求——这些是单独权限，由后续独立 spec 处理

**禁用字段**（schema 自检，CI 阶段静态检查）：

```rust
// fact_stream::schema 模块新增 const 列表
pub const FORBIDDEN_FIELDS: &[&str] = &[
    "stay_duration", "stay_duration_seconds",
    "switches_in_last_minute", "rapid_switch_intervals",
    "rapid_switch_intervals_under_5s",
    "foreground_changed_within_5s",
    "is_oscillating", "stuck", "task_stage",
    "user_intent", "intent_label", "intent_confidence",
    "recommended_action", "value_judgment", "rescue_decision",
];
```

构建期单元测试：扫描 `WindowSnapshot` 与所有相关 struct，断言无禁用字段。

### 5.2 磁盘存储结构

```
$DATA_DIR/fact_stream/
├── 2026-05-21/
│   ├── snapshots.jsonl          ← 当日所有 snapshot，每行一个 JSON
│   └── screenshots/
│       ├── 01HXXXX...abc.png    ← snapshot id 对应文件名
│       └── ...
├── 2026-05-22/
│   └── ...
└── INDEX.json                   ← 仅 { "first_day": "...", "last_day": "..." }
```

**JSONL 格式选择理由**：
- append-only 天然友好（O(1) 写入）
- 按日期分片避免单文件无限增长
- JSON 行可被任意工具直接 grep / jq 检查（dogfooding "agent 友好"）
- 读取时按日期定位文件，不需要全表扫描

**写入保证**：
- 单写者（仅 `fact_stream::writer`）
- 每条 snapshot fsync 一次（牺牲一些吞吐换持久性；30s + 切换触发的频率下完全够用）
- 截图先写 `<id>.png.tmp` 再 rename 到 `<id>.png`（避免半截图被读到）

---

## 6. 采集层（fact_stream::sampler）

### 6.1 触发逻辑

```
loop forever:
    let now = Instant::now();
    let snapshot = window_capture::capture_all()?;

    let trigger = match (
        last_appended,
        snapshot.window_title == last_appended.window_title
            && snapshot.process_name == last_appended.process_name,
        now.duration_since(last_appended.timestamp_instant) >= 30s,
    ) {
        (None, _, _)              => Some(Bootstrap),
        (_, false, _)             => Some(WindowChange),
        (_, true, true)           => Some(Heartbeat),
        (_, true, false)          => None,  // 不 append
    };

    if let Some(reason) = trigger {
        let mut s = build_snapshot(snapshot, reason);
        if reason == WindowChange {
            s.visual_ref = Some(VisualRef::Png {
                path: write_png(snapshot.screenshot_bytes, &s.id)?
            });
        }
        writer::append(&s)?;
    }

    sleep_until(min(
        next_heartbeat_deadline,
        next_window_change_check  // 比如 1 秒一次轻量查询 title
    ));
}
```

**轻量查询频率**：每 1 秒查一次 title/process（仅 `GetForegroundWindow` + `GetWindowTextW`，不截图）。截图只在 `WindowChange` 时进行。这意味着：
- 静止状态的 CPU 几乎为零
- 切换密集时最多每秒一张截图（实践上很少有人 1 秒切两次）

**采集失败处理**：
- 任意 `window_capture` 失败（OS API 错误、权限、最小化等）→ 写入一条 `WindowSnapshot` 但 `window_title="<capture_failed>"`，`process_name=""`，`visual_ref=None`，**不丢事件**
- 截图失败但 title 拿到 → 写 snapshot，`visual_ref=None`，`trigger_reason=WindowChange`（保留事实：发生了变化但没拿到图）
- 磁盘写失败 → 重试 3 次（exponential backoff 100ms / 500ms / 2s），仍失败则记录 error log 并继续运行（不阻塞采集），下一次成功时不补写丢失的事件

### 6.2 移除的逻辑

以下函数与字段从代码库**整体删除**：

- `WindowMonitor::compute_context` → 删
- `ProcessContext` struct → 删
- `compute_effective_poll_interval` + `SensingGainConfig` → 删（自适应间隔不再需要，固定 1s 轻量轮询足够）
- 所有调用 `compute_context` 的地方 → 改为不调用
- `prompt_context/` 目录中引用 `ProcessContext.rapid_switch*` 的 prompt 模板 → 改为引用 `recent_snapshot_refs`

---

## 7. agent_query_api（HTTP 层）

### 7.1 端点

绑定地址：`127.0.0.1:<port>`（默认 9876，可由 config 覆盖；冲突时自动下一个空闲端口）

| Method | Path | 描述 |
|---|---|---|
| GET | `/timeline?from=<ts>&to=<ts>&limit=<n>` | 范围查询，返回 snapshot[] |
| GET | `/timeline/cursor` | 当前最新 snapshot 的 id 与 timestamp |
| GET | `/timeline/visual/<snapshot_id>` | 返回 PNG bytes（404 如果该 snapshot 是 Heartbeat 无视觉） |
| GET | `/health` | `{"ok": true, "version": "..."}`，无需 token |

**所有非 `/health` 端点都要求 header**：
```
Authorization: Bearer <token>
```

### 7.2 Token 鉴权

- Cozmio 启动时（首次或 token 文件缺失），生成 32 字节随机 token，写入 `$DATA_DIR/api_token`，文件权限 `0600`
- agent 启动时自己读 `$DATA_DIR/api_token` 取 token
- token 不轮换、不过期；删除文件并重启 cozmio 即可重置
- 失败响应：`401 Unauthorized` + `{"error": "invalid_token"}`

### 7.3 响应 schema

`GET /timeline` 响应：

```json
{
  "snapshots": [
    {
      "id": "01HXXXX...",
      "timestamp": 1716287400,
      "timestamp_ms": 1716287400123,
      "trigger_reason": "WindowChange",
      "window_title": "...",
      "process_name": "chrome.exe",
      "pid": 12345,
      "cwd": null,
      "screen_rect": { "x": 0, "y": 0, "width": 1920, "height": 1080 },
      "visual_ref": { "kind": "Png", "path": "01HXXXX...abc.png" }
    }
  ],
  "count": 23,
  "from_ts": 1716287100,
  "to_ts": 1716287400,
  "truncated": false
}
```

`truncated: true` 表示请求范围内的 snapshot 数超过 `limit`（默认 1000），客户端可缩小范围或分页。

**没有专门的 sub-resource 暴露视觉**：客户端拿到 `visual_ref.path` 后，自己拼成 `GET /timeline/visual/<snapshot_id>` 调用（path 是文件名，snapshot_id 与 path 的 stem 相同）。

### 7.4 错误处理

| 场景 | HTTP 状态 | body |
|---|---|---|
| 缺 token | 401 | `{"error": "missing_token"}` |
| token 错 | 401 | `{"error": "invalid_token"}` |
| 参数缺/非法 | 400 | `{"error": "bad_request", "detail": "..."}` |
| 视觉文件不存在（已被外部删？） | 404 | `{"error": "visual_not_found"}` |
| 范围空（合法但无数据） | 200 | `{"snapshots": [], "count": 0, ...}` |
| 内部错误 | 500 | `{"error": "internal", "trace_id": "..."}` |

### 7.5 路由分层（为 MCP 留接口）

```rust
// agent_query_api/lib.rs
pub fn build_router() -> Router {
    Router::new()
        .route("/timeline", get(handlers::list_timeline))
        .route("/timeline/cursor", get(handlers::cursor))
        .route("/timeline/visual/:id", get(handlers::visual))
        .route("/health", get(handlers::health))
        .layer(auth_middleware)
}

// 未来 mcp_server 模块可以这样调用：
// mcp_server::tool("get_timeline", |args| async {
//     let resp = http_client.get(format!("/timeline?from={}&to={}", args.from, args.to)).await?;
//     ...
// })
```

handlers 层不直接持有 fact_stream 引用——**永远走 HTTP**。这意味着未来 MCP server 可以是同进程内的 reqwest 客户端，也可以是独立进程。

---

## 8. main_loop 改造

### 8.1 当前流程（要被替代）

```
window_monitor.capture()
  → window_monitor.compute_context()
    → 拼 ProcessContext.rapid_switch_intervals_under_5s 等到 prompt
      → 调模型
```

### 8.2 新流程

```
（采集由 fact_stream::sampler 独立异步进行，main_loop 不参与采集）

main_loop tick 触发条件：
  - 用户操作（toast 反馈、popup tool）
  - 定时器（默认 60s 一次轻量回看）
  - fact_stream 通知（reserved，本 spec 不实现）

main_loop tick:
  let resp = http_client.get(
    format!("http://127.0.0.1:{}/timeline?from={}&to={}",
            port, now-300, now)
  ).header("Authorization", &token).send().await?;

  let snapshots: Vec<WindowSnapshot> = resp.json::<TimelineResponse>().await?.snapshots;

  // ScenePacket 改造后字段
  let scene = ScenePacket::build_from_facts(
      ...,
      recent_snapshot_refs: snapshots.iter().map(|s| s.id.clone()).collect(),
      // 模型 prompt 中以 JSON 形式拼入 snapshots（截断到 K 条）
  );

  // 模型 prompt 注入：
  //   "过去 5 分钟事实序列（共 N 条）：[snapshot json...]"
  //   模型自行判断 rapid switching / stuck / 任务边界
```

**关键变化**：
1. 不再有 `compute_context()` 的输出标签
2. 模型 prompt 直接看到原始 snapshot 序列（JSON 数组，按 timestamp 升序）
3. 模型 prompt 模板里加一段引导："这是用户过去 5 分钟的窗口活动序列，请综合判断当前状态。"
4. 模型自己看 `trigger_reason` 与时间间隔，自己得出"这 5 分钟切换了 N 次、平均停留 X 秒"等结论

### 8.3 Prompt 模板示例（模型层语义判断的输入）

```
[SCENE_PACKET]
window_title="..."
process_name="..."
cwd="..."
recent_window_activity (last 5 minutes, JSONL):
{"id":"...","ts":1716287100,"trigger":"WindowChange","title":"...","process":"chrome.exe"}
{"id":"...","ts":1716287115,"trigger":"WindowChange","title":"...","process":"code.exe"}
{"id":"...","ts":1716287145,"trigger":"Heartbeat","title":"...","process":"code.exe"}
...

[INSTRUCTION]
基于上述事实序列判断用户当前状态。注意：序列中没有任何预先计算的标签（如"快速切换"、"长时间停留"），请你自行从原始时间戳与窗口序列推断。
```

---

## 9. 错误处理与可观测性

| 场景 | 行为 |
|---|---|
| `fact_stream::sampler` panic | tokio task 重启（exponential backoff），同时 emit 一条 error event 到 trace_ledger |
| HTTP server 端口占用 | 自动 fallback 到下一空闲端口；写入 `$DATA_DIR/api_endpoint`；agent 读取此文件得到端口 |
| 磁盘满 | sampler 暂停采集，UI 提示用户清理；token 文件、INDEX.json 永远保留 |
| 截图占用磁盘过大 | 本 spec 不主动清理；`/health` 响应中暴露 `disk_used_mb` 与 `oldest_day` 让用户/agent 自行决定 |
| token 文件损坏（解析失败） | 重新生成；旧 token 失效；用户首次发现连接 401 时手动重启 cozmio |

---

## 10. 测试

### 10.1 单元测试

- `fact_stream::sampler::trigger_decision` — 表驱动测试 (last, current, elapsed) → trigger
- `fact_stream::writer::append_atomicity` — 故意中断写入，下次启动时验证文件无半行 JSON
- `fact_stream::reader::range` — 写入 N 条后随机区间查询，验证返回数与顺序
- `agent_query_api::auth` — 缺/错/正确 token 的 401/200 验证
- `agent_query_api::range_response` — 边界 ts、空范围、超 limit 截断

### 10.2 Property-based 测试

- 任意 snapshot 序列 → 经 writer 写入 → 经 reader 读出 → 与原序列逐字段相等
- 任意触发场景序列 → sampler 输出的 snapshot 数与"WindowChange + Heartbeat"事件数一致

### 10.3 静态检查（CI）

- 扫描 `WindowSnapshot` 及相关 struct 字段名，禁止匹配 `FORBIDDEN_FIELDS` 列表
- 扫描 `main_loop.rs` 与 `scene_packet.rs`，禁止 `import` 已删除的 `ProcessContext`

### 10.4 集成测试

启动一个 mock cozmio 进程，模拟以下序列：
- T+0: bootstrap，window=A
- T+5: window 切到 B
- T+35: 心跳（window 仍是 B）
- T+40: window 切到 C

验证：
- HTTP `GET /timeline?from=0&to=40` 返回 4 条
- trigger_reason 序列：[Bootstrap, WindowChange, Heartbeat, WindowChange]
- 第 1、2、4 条有 visual_ref::Png；第 3 条 visual_ref=None
- token 错误时 401

---

## 11. 数据迁移

**没有迁移**——这是 cozmio 第一次有真正的事实流。当前 `WindowMonitor::buffer`（`ProcessBuffer`）只是 RAM 中的滑动窗口，没持久化历史，所以删了不丢数据。

**用户视角**：升级到此版本后，过去的窗口活动**没有**历史；从安装此版本起开始累积事实流。

---

## 12. Future Extension Slots（关键扩展槽，下个 spec 接手时直接读这一节）

### 12.1 视频化录屏

未来 spec 接入路径：
1. `fact_stream::sampler` 增加可选的 `video_recorder` 子模块（由 config flag 启用）
2. video_recorder 启动 ffmpeg 子进程，1fps 录屏成 H.264，按时间分段（每 5 分钟一个 mp4）
3. WindowChange 时不再写 PNG，改为写一条 `VisualRef::VideoSegment { path: "<segment.mp4>", offset_ms }`
4. `agent_query_api` 增加 `GET /timeline/visual/<snapshot_id>` 行为：根据 VisualRef 类型返回 PNG 或视频帧（用 ffmpeg 按 offset 抽帧）
5. **schema 兼容**：旧 PNG snapshot 与新 VideoSegment snapshot 共存；agent 通过 `visual_ref.kind` 区分

### 12.2 OCR 文本索引

未来 spec 接入路径：
1. 新增 `fact_stream::ocr_indexer`，订阅 `WindowChange` snapshot，对其 PNG/视频帧跑 OCR
2. OCR 结果以**新 snapshot**的形式 append 到事实流（不修改原 snapshot——保持不可变），`trigger_reason: OcrDerived`，`visual_ref: VisualRef::OcrText { text, model }`
3. 增加 schema 字段 `derived_from: Option<String>` 指向源 snapshot 的 id
4. `agent_query_api` 增加 `GET /timeline/search?q=<text>` 全文检索 OcrText 类型 snapshot

### 12.3 MCP server 包装

未来 spec 接入路径：
1. 新增 `mcp_server` 模块，作为 HTTP API 的客户端而非旁路
2. 暴露 MCP 工具：`get_timeline_window` / `get_visual` / `search_timeline`
3. 工具实现内部走 reqwest 调本地 HTTP API（dogfooding）
4. cozmio 主进程同时监听 HTTP（127.0.0.1:9876）与 MCP（stdio 或 unix socket）

### 12.4 多源事实合并（screenpipe 等）

未来 spec 接入路径：
1. `fact_stream::schema` 增加字段 `source: SnapshotSource`，枚举 `Cozmio` / `Screenpipe` / `External`
2. `screenpipe_adapter` 改造为往 fact_stream 写 `source: Screenpipe` 的 snapshot
3. `GET /timeline` 增加 `?source=<...>` 过滤参数
4. 多源去重策略（同一 timestamp 多个源）由独立 spec 决定

### 12.5 用户隐私控制

未来 spec 接入路径：
1. 增加 `GET /timeline` 的 `redact` 参数，按 process_name 屏蔽（如 `redact=keepass.exe,bank-app.exe`）
2. 增加 `DELETE /timeline?from=<ts>&to=<ts>` 让用户通过任何 agent 删除某段历史
3. 增加敏感窗口标题模式列表（用户可配置正则），匹配的 snapshot `window_title` 在写入时已脱敏

**所有以上扩展不需要破坏 schema、不需要数据迁移**——`WindowSnapshot` 的字段是开放扩展（新增字段都是 `Option<T>` 或带 default 的 enum 变体）。

---

## 13. 成功标准

完成时下列每一条都应可观测验证：

1. `window_monitor.rs` 中 `compute_context` / `ProcessContext` / `rapid_switch_*` / `stay_duration_*` / `foreground_changed_within_*s` 全部不存在（grep 确认）
2. 启动 cozmio，连续运行 1 小时，`$DATA_DIR/fact_stream/<today>/snapshots.jsonl` 至少 100 行，每行 JSON 合法
3. `GET http://127.0.0.1:<port>/timeline?from=0&to=now` 带正确 token 返回 200 + JSON
4. 同样请求带错 token 返回 401
5. 主循环（`main_loop.rs`）中无任何 `compute_context` 引用，新流程通过 HTTP 拉历史
6. 模型 prompt 中包含 "recent_window_activity (last 5 minutes, JSONL):" 段，且段内无任何 `rapid_switch` / `stay_duration` 字段
7. CI 静态检查：`FORBIDDEN_FIELDS` 列表中所有字段名在 cozmio crate 内零匹配
8. 集成测试 §10.4 通过

---

## 14. 风险与未决项

| 风险 | 影响 | 缓解 |
|---|---|---|
| HTTP 调用使主循环延迟变高 | 模型响应慢 | 本地 reqwest 到 127.0.0.1 通常 <1ms；超 50ms 需要排查 |
| 5 分钟窗口对极活跃用户 snapshot 数过多（>500 条） | prompt token 溢出 | `agent_query_api` 默认 limit 1000；模型层 prompt 在拼接时再做长度截断（保留头尾） |
| token 文件被恶意进程读取 | 历史泄露 | 文件权限 0600；用户 OS 账号下其他进程只要有读权限就能读——这是 Windows/macOS 本机隔离极限，本 spec 不解决 |
| sampler 耗电 | 笔记本待机变差 | 1 秒一次只查 title 不截图，极轻；后续可加"系统进入睡眠时停采"逻辑（独立 spec） |

未决项（不影响本 spec 落地，但需要后续 spec 处理）：
- 多用户场景（一台机器多个 OS 账号）下的 token 隔离
- agent 通过 HTTP 触发"立即截图"的能力（pull 模式补强）
- 是否需要把 `screenpipe_adapter` 收编进 fact_stream（合并 vs 共存）

---

## 15. 落地顺序（供编写计划阶段参考）

本节是设计→计划的桥梁，仅列依赖顺序，不展开实施细节：

1. `fact_stream::schema`（WindowSnapshot / VisualRef enum / FORBIDDEN_FIELDS const）
2. `fact_stream::storage`（JSONL 写入、按日期分片、rename 原子性）
3. `fact_stream::writer` + `fact_stream::reader`
4. `fact_stream::sampler`（替代 WindowMonitor）
5. `agent_query_api`（HTTP server + token + 三个端点）
6. main_loop 改造为 HTTP client
7. ScenePacket 字段改造与 prompt 模板更新
8. 删除 `compute_context` / `ProcessContext` / `SensingGainConfig`
9. CI 静态检查
10. 集成测试

每一步可独立验证（前一步未完成时后一步可用 mock）。

---

## 16. Glossary

- **Fact Stream（事实流）**：append-only 的 WindowSnapshot 序列，仅含可验证事实，无任何代码计算的语义标签
- **Trigger Reason（触发原因）**：代码描述自己为什么 append 了这条 snapshot（窗口变化 / 心跳 / 启动），不是描述用户做了什么
- **VisualRef（视觉引用）**：snapshot 关联的视觉证据指针，开放变体允许未来 PNG / Video / OCR 共存
- **Dogfooding（吃自己的狗粮）**：cozmio 本地 main_loop 也只走 HTTP API 拿 fact_stream，与外部 agent 完全平等
- **Forbidden Fields（禁用字段）**：CI 静态检查清单，违反语义边界的命名一律拒绝合入
