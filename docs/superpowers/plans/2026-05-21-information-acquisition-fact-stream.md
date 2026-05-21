# 信息获取层事实化重构 — 锁定实施计划

Date: 2026-05-21
Status: Locked
Design: `docs/superpowers/specs/2026-05-21-information-acquisition-fact-stream-design.md`
Plan tier: 2（多模块 / 异步时序 / 协议改动 / 模型输出链路 / 执行 trace 闭环）

---

## Current Truth

| 维度 | 事实 |
|---|---|
| `ProcessContext` | `window_monitor.rs:48-54`，4 字段：`stay_duration_seconds` / `switches_in_last_minute` / `rapid_switch_intervals_under_5s` / `foreground_changed_within_5s`。后两者是语义边界违规（代码替模型定阈值） |
| `compute_context()` | `window_monitor.rs:79-161`，`WindowMonitor` 的方法，扫描 `ProcessBuffer` 计算 4 个字段 |
| `SensingGainConfig` | `window_monitor.rs:206-211`，3 字段，被 `compute_effective_poll_interval` 用于自适应轮询 |
| `compute_effective_poll_interval()` | `window_monitor.rs:232-249`，用 `ProcessContext` 的 switch/stay 字段调节轮询间隔 |
| `main_loop.rs` 引用 ProcessContext | 13 处：L196 声明、L516-520 调用 compute_context、L534/563/577/614/652/867/925/1007 传递 clone、L1018 赋值 last、L1143/L1225 辅助函数参数 |
| `ScenePacket` | `scene_packet.rs:13-22`，8 字段，**无** ProcessContext 引用，与 ProcessContext 完全独立 |
| `ScenePacket FORBIDDEN_FIELD_NAMES` | `scene_packet.rs:25-36`，10 项，**缺** `rapid_switch*` / `stay_duration*` / `*_changed_within_*s` |
| `prompt_context` 模块 | `builder.rs` L10 import ProcessContext，`formatters.rs` L5 `format_process_context()` 只输出 `stay_duration_seconds` 和 `switches_in_last_minute`，**不**输出 `rapid_switch_*` / `foreground_changed_*` |
| `model_client.rs` | L369/378/388/413/428 参数类型引用 ProcessContext；L434 `format_stay_duration_for_model`；L439 拼入 `process_context_facts` 块 |
| Cargo.toml 依赖 | **无** axum、**无** ulid；有 uuid v4、reqwest 0.12、tokio 1 (full)、serde 1、serde_json 1、chrono 0.4 |
| `screenpipe_adapter.rs` | 存在，独立模块，无 ProcessContext 引用，与 fact_stream 将并存 |
| `format_stay_duration_for_model` | `window_monitor.rs:7-13`，独立函数，cap 30 分钟 |
| `ProcessBuffer` | `window_monitor.rs:23-26`，`VecDeque<BufferedEntry>`，capacity 1000，纯 RAM 无持久化 |
| `WindowMonitor` | `window_monitor.rs:66-69`，2 字段：`last_window_title` + `buffer: ProcessBuffer` |

---

## RP 列表

### RP-1: fact_stream::schema — 数据类型与禁用字段清单

**交付物**：`cozmio/src-tauri/src/fact_stream/` 目录 + `mod.rs` + `schema.rs`

**Implementation Shape**：

```rust
// fact_stream/mod.rs
pub mod schema;
// RP-2/RP-3/RP-4 后续追加: pub mod storage; pub mod writer; pub mod reader; pub mod sampler;

// fact_stream/schema.rs
use serde::{Serialize, Deserialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowSnapshot {
    pub id: String,                  // uuid v4，时序可排（用 timestamp_ms 前缀 + random）
    pub timestamp: i64,              // Unix epoch seconds
    pub timestamp_ms: i64,           // Unix epoch milliseconds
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
    WindowChange,
    Heartbeat,
    Bootstrap,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenRect {
    pub x: i32, pub y: i32,
    pub width: u32, pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum VisualRef {
    Png { path: String },
    VideoSegment { path: String, offset_ms: u64 },   // 扩展槽
    OcrText { text: String, model: String },           // 扩展槽
}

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

**单元测试**：
- `test_forbidden_fields_not_in_schema` — 用反射/字符串匹配扫描 `WindowSnapshot` 及 `ScenePacket` 所有字段名，断言无 FORBIDDEN_FIELDS 匹配
- `test_trigger_reason_serde_roundtrip` — 三种变体序列化/反序列化
- `test_visual_ref_serde_roundtrip` — 三种变体序列化/反序列化

**验证**：`cargo test -p cozmio fact_stream::schema` 全过

---

### RP-2: fact_stream::storage — JSONL 磁盘存储

**交付物**：`fact_stream/storage.rs`

**Implementation Shape**：

```rust
// fact_stream/storage.rs
use std::path::{Path, PathBuf};
use super::schema::WindowSnapshot;

pub struct FactStreamStorage {
    base_dir: PathBuf,  // $DATA_DIR/fact_stream/
}

impl FactStreamStorage {
    pub fn new(data_dir: &Path) -> Self;
    pub fn day_path(&self, date: &str) -> PathBuf;      // base_dir/YYYY-MM-DD/
    pub fn snapshots_path(&self, date: &str) -> PathBuf; // .../snapshots.jsonl
    pub fn screenshots_dir(&self, date: &str) -> PathBuf;// .../screenshots/

    /// 追加一行 JSONL。先写 .tmp 再 rename（原子性）。
    /// 每条 snapshot fsync 一次。
    pub fn append_snapshot(&self, snapshot: &WindowSnapshot) -> std::io::Result<()>;

    /// 写入截图 PNG：先写 <id>.png.tmp 再 rename 到 <id>.png
    pub fn write_screenshot(&self, date: &str, id: &str, png_bytes: &[u8]) -> std::io::Result<String>;

    /// 按日期范围读取 snapshots，返回 Vec<WindowSnapshot>
    /// 从 from_date 到 to_date 逐日读 JSONL
    pub fn read_range(&self, from_ts: i64, to_ts: i64) -> std::io::Result<Vec<WindowSnapshot>>;

    /// 读取最新一天的最新一条
    pub fn read_latest(&self) -> std::io::Result<Option<WindowSnapshot>>;

    /// 写入/读取 INDEX.json
    pub fn update_index(&self) -> std::io::Result<()>;
}
```

**Key Path Tracing**：
- 写入路径：`FactStreamStorage::append_snapshot` → 确定 day_path → 打开/创建 snapshots.jsonl → serde_json::to_string → write + fsync
- 截图路径：`FactStreamStorage::write_screenshot` → screenshots_dir → write `.tmp` → rename
- 读取路径：`FactStreamStorage::read_range` → 根据 from_ts/to_ts 算出日期范围 → 逐日读 JSONL → 逐行 serde_json::from_str → 过滤 timestamp 范围

**单元测试**：
- `test_append_and_read_roundtrip` — 写 N 条后读取，逐字段相等
- `test_append_atomicity` — 写入过程中模拟中断（写半行），下次读取跳过无效行
- `test_screenshot_write_atomicity` — 写 `.tmp` 后不 rename，确认最终路径不可读
- `test_date_sharding` — 写入跨午夜数据，确认正确分片到两个日期目录
- `test_empty_range_returns_empty` — 合法但无数据的时间范围返回空数组

**验证**：`cargo test -p cozmio fact_stream::storage` 全过

---

### RP-3: fact_stream::writer + fact_stream::reader

**交付物**：`fact_stream/writer.rs` + `fact_stream/reader.rs`

**Implementation Shape**：

```rust
// fact_stream/writer.rs
use super::storage::FactStreamStorage;
use super::schema::WindowSnapshot;

pub struct FactStreamWriter {
    storage: FactStreamStorage,
}

impl FactStreamWriter {
    pub fn new(storage: FactStreamStorage) -> Self;

    /// 单写者入口。sampler 独占调用。
    pub fn append(&self, snapshot: &WindowSnapshot) -> std::io::Result<()>;

    /// 写入截图并返回 visual_ref path
    pub fn write_visual(&self, snapshot_id: &str, png_bytes: &[u8]) -> std::io::Result<String>;
}
```

```rust
// fact_stream/reader.rs
use super::storage::FactStreamStorage;
use super::schema::WindowSnapshot;

pub struct FactStreamReader {
    storage: FactStreamStorage,
}

impl FactStreamReader {
    pub fn new(storage: FactStreamStorage) -> Self;

    /// 按时间范围读取 snapshots
    pub fn range(&self, from_ts: i64, to_ts: i64) -> std::io::Result<Vec<WindowSnapshot>>;

    /// 读取最新一条
    pub fn latest(&self) -> std::io::Result<Option<WindowSnapshot>>;
}
```

**Key Path Tracing**：
- `sampler` → `writer.append(snapshot)` → `storage.append_snapshot(snapshot)`
- `sampler` (WindowChange) → `writer.write_visual(id, png_bytes)` → `storage.write_screenshot(date, id, png_bytes)`
- `agent_query_api handler` → `reader.range(from, to)` → `storage.read_range(from, to)`

**单元测试**：
- `test_writer_reader_roundtrip` — 写 20 条 snapshot，reader 读回，逐字段相等
- `test_writer_with_screenshots` — 写 3 条 WindowChange（带截图）+ 2 条 Heartbeat（无截图），读取验证 visual_ref

**验证**：`cargo test -p cozmio fact_stream::writer fact_stream::reader` 全过

---

### RP-4: fact_stream::sampler — 替代 WindowMonitor 的采集调度

**交付物**：`fact_stream/sampler.rs`

**Implementation Shape**：

```rust
// fact_stream/sampler.rs
use super::schema::*;
use super::writer::FactStreamWriter;
use crate::window_monitor::WindowMonitor;  // 过渡期复用 capture 能力
use std::time::{Duration, Instant};

pub struct Sampler {
    writer: FactStreamWriter,
    last_appended: Option<LastAppended>,
    heartbeat_interval: Duration,  // 固定 30s
    poll_interval: Duration,       // 固定 1s（轻量 title 查询）
}

struct LastAppended {
    window_title: String,
    process_name: String,
    timestamp_instant: Instant,
}

impl Sampler {
    pub fn new(writer: FactStreamWriter) -> Self;

    /// 核心循环：每秒查一次 title/process，判断是否触发 append
    pub async fn run(&mut self) -> Result<(), Box<dyn std::error::Error>>;
}

/// 纯函数，表驱动测试
fn decide_trigger(
    last: Option<&LastAppended>,
    current_title: &str,
    current_process: &str,
    elapsed_since_last: Duration,
    heartbeat_interval: Duration,
) -> Option<TriggerReason> {
    match last {
        None => Some(TriggerReason::Bootstrap),
        Some(last) => {
            let title_changed = current_title != last.window_title;
            let process_changed = current_process != last.process_name;
            if title_changed || process_changed {
                Some(TriggerReason::WindowChange)
            } else if elapsed_since_last >= heartbeat_interval {
                Some(TriggerReason::Heartbeat)
            } else {
                None
            }
        }
    }
}
```

**Key Path Tracing**：
- 启动：`Sampler::new(writer)` → 在 `main.rs` 或独立 tokio task 中 `sampler.run().await`
- 循环体：`window_capture::capture_all()` → `decide_trigger()` → 如有触发 → `build_snapshot()` → (WindowChange 时) `writer.write_visual()` → `writer.append(snapshot)`
- 轻量查询：每 1s 调用 `cozmio_core` 的 `get_foreground_window_title` + `get_foreground_process_name`（不截图）
- 截图仅在 WindowChange 时：调用 `cozmio_core::capture_screenshot()`

**采集失败处理**（设计文档 §6.1）：
- capture 失败 → snapshot `window_title="<capture_failed>"`, `process_name=""`, `visual_ref=None`
- 截图失败但 title 拿到 → `visual_ref=None`, `trigger_reason=WindowChange`
- 磁盘写失败 → 重试 3 次 (100ms/500ms/2s backoff)，仍失败则 log::error 并继续

**单元测试**：
- `test_decide_trigger_bootstrap` — 无 last → Bootstrap
- `test_decide_trigger_window_change` — title 变 → WindowChange
- `test_decide_trigger_process_change` — process 变 → WindowChange
- `test_decide_trigger_heartbeat` — title 不变但 elapsed ≥ 30s → Heartbeat
- `test_decide_trigger_no_trigger` — title 不变且 elapsed < 30s → None
- `test_sampler_produces_correct_trigger_sequence` — 模拟 T+0/T+5/T+35/T+40 四事件，验证 4 条 snapshot 的 trigger_reason 序列

**验证**：`cargo test -p cozmio fact_stream::sampler` 全过

---

### RP-5: agent_query_api — 本地 HTTP 服务

**交付物**：`cozmio/src-tauri/src/agent_query_api/` 目录 + `mod.rs` + `server.rs` + `auth.rs` + `handlers.rs`

**新增 Cargo 依赖**：`axum = "0.7"`（含 tower-http middleware）

**Implementation Shape**：

```rust
// agent_query_api/mod.rs
pub mod server;
pub mod auth;
pub mod handlers;

// agent_query_api/auth.rs
use std::path::PathBuf;

pub fn ensure_token(data_dir: &Path) -> std::io::Result<String>;
pub fn validate_token(provided: &str, data_dir: &Path) -> bool;

// agent_query_api/server.rs
use axum::Router;
use std::net::SocketAddr;

pub struct QueryApiServer {
    reader: fact_stream::reader::FactStreamReader,
    data_dir: PathBuf,
}

impl QueryApiServer {
    pub fn new(reader: fact_stream::reader::FactStreamReader, data_dir: PathBuf) -> Self;

    /// 绑定 127.0.0.1:9876，冲突时自动 +1
    /// 启动后写入 $DATA_DIR/api_endpoint 文件
    pub async fn serve(self) -> Result<(), Box<dyn std::error::Error>>;
}

// agent_query_api/handlers.rs
// GET /timeline?from=<ts>&to=<ts>&limit=<n>  → TimelineResponse
// GET /timeline/cursor                        → CursorResponse
// GET /timeline/visual/<id>                   → PNG bytes
// GET /health                                 → {"ok":true,"version":"..."}
```

**Token 鉴权**（设计文档 §7.2）：
- 首次启动或 token 文件缺失 → 生成 32 字节随机 token → 写入 `$DATA_DIR/api_token`
- 非 `/health` 端点要求 `Authorization: Bearer <token>`
- token 不轮换不过期；删除文件重启即重置

**端口冲突**（设计文档 §9）：
- 绑定 9876，失败则尝试 9877-9886
- 成功后写入 `$DATA_DIR/api_endpoint`（如 `127.0.0.1:9876`）
- agent 读取此文件获取端口

**响应 Schema**（设计文档 §7.3）：
```rust
#[derive(Serialize)]
struct TimelineResponse {
    snapshots: Vec<WindowSnapshot>,
    count: usize,
    from_ts: i64,
    to_ts: i64,
    truncated: bool,  // 超过 limit 时 true
}

#[derive(Serialize)]
struct CursorResponse {
    latest_id: Option<String>,
    latest_timestamp: Option<i64>,
}
```

**Key Path Tracing**：
- 请求 → `axum::extract::State` 拿到 `FactStreamReader` → `reader.range(from, to)` → 构建 `TimelineResponse`
- 截图请求 → `reader` 找到 snapshot → 读取 `visual_ref.path` 对应 PNG 文件 → 返回 `image/png`

**单元测试**：
- `test_auth_missing_token_returns_401`
- `test_auth_wrong_token_returns_401`
- `test_auth_correct_token_returns_200`
- `test_timeline_range_response`
- `test_timeline_empty_range_returns_200_empty`
- `test_timeline_truncated_response`
- `test_visual_endpoint_returns_png`
- `test_visual_not_found_returns_404`
- `test_health_no_auth_required`

**验证**：`cargo test -p cozmio agent_query_api` 全过

---

### RP-6: main_loop 改造为 HTTP client

**交付物**：修改 `main_loop.rs`

**改动范围**：

1. **删除** `use crate::window_monitor::WindowMonitor` 和所有 `ProcessContext` 引用
2. **新增** `fact_stream::client` — 极简 HTTP client 封装

```rust
// fact_stream/client.rs（内部使用，不对外暴露）
use reqwest::Client;
use super::schema::WindowSnapshot;

pub struct FactStreamClient {
    base_url: String,  // http://127.0.0.1:<port>
    token: String,
    http: Client,
}

impl FactStreamClient {
    pub fn from_data_dir(data_dir: &Path) -> Self;
    pub async fn get_timeline(&self, from_ts: i64, to_ts: i64, limit: Option<usize>) -> Result<Vec<WindowSnapshot>, Box<dyn std::error::Error>>;
    pub async fn get_cursor(&self) -> Result<Option<(String, i64)>, Box<dyn std::error::Error>>;
    pub async fn get_health(&self) -> Result<bool, Box<dyn std::error::Error>>;
}
```

3. **main_loop tick 改造**：

```
旧流程:
  window_monitor.capture() → compute_context() → 拼 ProcessContext 到 prompt → 调模型

新流程:
  fact_stream_client.get_timeline(now-300, now, None).await
    → Vec<WindowSnapshot> → 拼 JSONL 序列到 prompt → 调模型
```

4. **main_loop 不再直接持有 WindowMonitor**：
   - 删除 `let mut monitor = WindowMonitor::new();` (L176)
   - 删除 `let mut last_process_context` (L196)
   - 新增 `let fact_stream_client = FactStreamClient::from_data_dir(&data_dir);`

5. **所有 `process_context` 参数传递点替换**：
   - `model_client.call_raw_with_context_from()` — 去掉 `process_context` 参数，改为传入 `Vec<WindowSnapshot>` 或其摘要
   - `store_error_judgment` / `store_model_cooldown_judgment` — 去掉 `process_context` 参数
   - `build_popup_context_debug` / `build_popup_context` — 去掉 `process_context` 参数

**Key Path Tracing**：
- main_loop tick → `fact_stream_client.get_timeline(now-300, now)` → HTTP GET → agent_query_api → reader.range() → JSONL 读取 → 返回 snapshots
- main_loop 拿到 snapshots → 构建 prompt context（见 RP-7）→ 调 model

**fallback 行为**：HTTP 调用失败（服务未启动/端口错）→ log::warn + 使用空 snapshot 序列继续（不阻塞主循环）

**验证**：`cargo check -p cozmio` 通过 + `cargo test -p cozmio main_loop` 通过

---

### RP-7: ScenePacket 字段改造与 prompt 模板更新

**交付物**：修改 `scene_packet.rs` + `prompt_context/` + `model_client.rs`

**改动 1 — ScenePacket**：

```rust
// scene_packet.rs 新增/修改字段
pub struct ScenePacket {
    pub timestamp: i64,
    pub window_title: String,
    pub process_name: String,
    pub cwd: String,
    pub recent_event_summaries: Vec<String>,
    pub run_guide_text: Option<String>,
    pub session_context: Option<String>,
    pub user_feedback_refs: Vec<String>,
    // ↓ 新增
    pub recent_snapshot_refs: Vec<String>,  // snapshot id 列表
}
```

FORBIDDEN_FIELD_NAMES 新增：
```rust
"rapid_switch_intervals_under_5s",
"stay_duration_seconds",
"stay_duration",
"foreground_changed_within_5s",
```

**改动 2 — prompt_context**：

`prompt_context/formatters.rs`：
- **删除** `format_process_context()` 函数
- **新增** `format_recent_window_activity(snapshots: &[WindowSnapshot]) -> String`

输出格式：
```
recent_window_activity (last 5 minutes, JSONL):
{"id":"...","ts":1716287100,"trigger":"WindowChange","title":"...","process":"chrome.exe"}
{"id":"...","ts":1716287115,"trigger":"WindowChange","title":"...","process":"code.exe"}
...

[INSTRUCTION]
基于上述事实序列判断用户当前状态。注意：序列中没有任何预先计算的标签（如"快速切换"、"长时间停留"），请你自行从原始时间戳与窗口序列推断。
```

`prompt_context/builder.rs`：
- **删除** 所有 `process_context: &ProcessContext` 参数
- **新增** `snapshots: &[WindowSnapshot]` 参数
- `build_popup_context*` 系列函数签名更新

**改动 3 — model_client.rs**：

- **删除** L369/378/388/413/428 的 `process_context` 参数
- **删除** L434 `format_stay_duration_for_model` 调用
- **删除** L439 `process_context_facts` 块
- **新增** 接收 `recent_activity_text: String`（由 prompt_context 格式化好的 JSONL 文本）
- prompt 模板中用 `recent_activity_text` 替代 `process_context_facts`

**Key Path Tracing**：
- main_loop 拿到 snapshots → 传给 prompt_context builder → formatters.format_recent_window_activity() → 生成 JSONL 文本 → 传入 model_client → 拼入 prompt → 调模型

**验证**：`cargo test -p cozmio prompt_context model_client scene_packet` 全过

---

### RP-8: 删除旧代码

**交付物**：从 `window_monitor.rs` 删除以下内容

| 删除项 | 位置 |
|---|---|
| `ProcessContext` struct | `window_monitor.rs:48-54` |
| `compute_context()` | `window_monitor.rs:79-161` |
| `SensingGainConfig` struct | `window_monitor.rs:206-211` |
| `compute_effective_poll_interval()` | `window_monitor.rs:232-249` |
| `ProcessBuffer` struct | `window_monitor.rs:23-26` |
| `BufferedEntry` struct | `window_monitor.rs:16-20` |
| `format_stay_duration_for_model()` | `window_monitor.rs:7-13` |
| `MAX_TRUSTED_STAY_DURATION_SECS` const | `window_monitor.rs:5` |
| `WindowMonitor.buffer` field | `window_monitor.rs:66-69` |

**保留**：`WindowMonitor` struct 仅保留 capture 能力（`capture_all` 调用 `cozmio_core`），作为 `fact_stream::sampler` 的内部依赖。保留还是重命名视 RP-4 实际重构深度决定——如果 sampler 直接调用 `cozmio_core`，则 `WindowMonitor` 可整个删除。

**全局 grep 确认清单**（删除后验证）：
- `ProcessContext` → 0 匹配
- `compute_context` → 0 匹配
- `SensingGainConfig` → 0 匹配
- `compute_effective_poll_interval` → 0 匹配
- `rapid_switch` → 0 匹配
- `stay_duration` → 0 匹配（不含注释/设计文档）
- `foreground_changed_within_5s` → 0 匹配

**验证**：上述 grep 全零 + `cargo check -p cozmio` 通过 + `cargo test -p cozmio` 通过

---

### RP-9: CI 静态检查

**交付物**：`cozmio/src-tauri/tests/semantic_boundary_check.rs`

**Implementation Shape**：

```rust
#[test]
fn no_forbidden_fields_in_fact_stream_schema() {
    // 扫描 WindowSnapshot + ScenePacket 所有字段名
    // 断言无 FORBIDDEN_FIELDS 匹配
}

#[test]
fn no_process_context_imports() {
    // grep main_loop.rs / scene_packet.rs / model_client.rs / prompt_context/
    // 断言无 "ProcessContext" / "compute_context" 引用
}

#[test]
fn no_rapid_switch_or_stay_duration_in_prompt_path() {
    // grep model_client.rs / prompt_context/ formatters
    // 断言无 rapid_switch / stay_duration / foreground_changed_within_5s
}
```

**验证**：`cargo test -p cozmio semantic_boundary_check` 全过

---

### RP-10: 集成测试

**交付物**：`cozmio/src-tauri/tests/fact_stream_integration.rs`

**测试序列**（设计文档 §10.4）：
- T+0: bootstrap, window=A → 写入 Bootstrap snapshot + 截图
- T+5: window 切到 B → 写入 WindowChange snapshot + 截图
- T+35: 心跳（window 仍是 B）→ 写入 Heartbeat snapshot，无截图
- T+40: window 切到 C → 写入 WindowChange snapshot + 截图

**验证项**：
1. `GET /timeline?from=0&to=40` 带正确 token → 200 + 4 条 snapshots
2. trigger_reason 序列 = [Bootstrap, WindowChange, Heartbeat, WindowChange]
3. 第 1/2/4 条 `visual_ref.kind == "Png"`；第 3 条 `visual_ref == None`
4. 错误 token → 401
5. `$DATA_DIR/fact_stream/` 目录结构正确：snapshots.jsonl + screenshots/ 子目录

**验证**：`cargo test -p cozmio fact_stream_integration` 全过

---

## RP 依赖图

```
RP-1 (schema)
  ↓
RP-2 (storage)
  ↓
RP-3 (writer + reader) ← 依赖 RP-1 + RP-2
  ↓
RP-4 (sampler)         ← 依赖 RP-3
  ↓
RP-5 (agent_query_api) ← 依赖 RP-3 reader
  ↓
RP-6 (main_loop HTTP client) ← 依赖 RP-5
  ↓
RP-7 (ScenePacket + prompt)  ← 依赖 RP-6
  ↓
RP-8 (删除旧代码)            ← 依赖 RP-6 + RP-7（所有消费者已迁移）
  ↓
RP-9 (CI 静态检查)           ← 依赖 RP-8
  ↓
RP-10 (集成测试)             ← 依赖 RP-5 + RP-4
```

可并行的 RP 对：
- RP-4 和 RP-5 可并行（sampler 与 HTTP server 无依赖）
- RP-6 和 RP-7 的前期准备可并行（先分别写 client 和 prompt 改造，最后合入 main_loop）

---

## Risk → Detection 映射

| 风险 | 影响 | Detection | 缓解 |
|---|---|---|---|
| HTTP 调用延迟 >50ms | 主循环卡顿 | main_loop 记录 HTTP 调用耗时，>50ms 时 log::warn | 本地 127.0.0.1 通常 <1ms；超时设 500ms，fallback 空 snapshots |
| 极活跃用户 5min >500 条 snapshot | prompt token 溢出 | prompt 拼接时检查 token 数 | 截断策略：保留头 20 条 + 尾 20 条，中间用 `... truncated N entries ...` |
| sampler panic | 丢失采集数据 | tokio task 重启 + log::error + trace_ledger 事件 | exponential backoff 重启 |
| 端口 9876-9886 全占用 | HTTP 服务无法启动 | serve() 返回 Err → 写入 api_endpoint 为空 → main_loop fallback | log::error 提示用户释放端口；main_loop 使用空 snapshots 继续 |
| 删除 ProcessContext 后遗留引用 | 编译失败 | `cargo check` + RP-9 静态检查 | 逐文件 grep 确认后再删 |
| fsync 性能 | 写入延迟 | 基准测试：30s+变化触发频率下 fsync 影响可忽略 | 如有问题可改为每 10 条 fsync 一次 |
| JSONL 文件损坏（半行） | reader 读取出错 | reader 跳过无效行 + log::warn | atomic write (.tmp → rename) + reader 容错 |

---

## 口子词扫描清单

以下词汇出现在计划中即表示有未决决策需要补充：

| 口子词 | 扫描位置 | 说明 |
|---|---|---|
| "待定" / "TBD" / "TODO" | 全文 | 必须在计划锁定前填入 |
| "视情况" / "如果需要" | 全文 | 必须替换为明确条件 |
| "后续处理" | 全文 | 必须指定后续 = 哪个 RP / 哪个 spec |
| "可能" + 动词 | 实现 Shape | 如果是分支逻辑，必须写明条件；如果是风险，移入 Risk 表 |
| "某" + 名词 | 参数/路径 | 必须替换为具体值 |

---

## 自我审查清单

- **A. 每个 RP 的验证命令是否可执行？** 是。全部基于 `cargo test` / `cargo check` / `grep`，无人工判断依赖。
- **B. Current Truth 是否与代码一致？** 是。行号来自 Explore agent 的实际 grep，核心发现已交叉验证（ScenePacket 无 ProcessContext 引用、formatters 只输出 2/4 字段等）。
- **C. 数据流追踪是否完整（从采集到模型 prompt）？** 是。RP-4 sampler → RP-3 writer → JSONL → RP-3 reader → RP-5 HTTP → RP-6 main_loop client → RP-7 prompt_context → model_client → 模型。
- **D. 删除旧代码后是否有遗漏引用？** RP-8 列出了 9 项删除目标 + 全局 grep 确认清单 7 项；RP-9 CI 静态检查兜底。
- **E. 是否有决策留给了执行者？** 无。schema 字段、触发逻辑、HTTP 端点、token 机制、prompt 格式、删除清单全部锁死。
- **F. 是否与设计文档一致？** 是。所有决策点（采集策略 B、30s 心跳、title+process 精确相等、WindowChange 存 PNG、本地 HTTP + token、main_loop dogfooding）均来自设计文档 §3 锁定决策。

---

## 执行衔接

本计划锁定后，推荐使用 `subagent-driven-development` 分派执行：

- **Batch 1（可并行）**：RP-1 + RP-2（无相互依赖，schema 和 storage 独立编写）
- **Batch 2**：RP-3（依赖 RP-1 + RP-2）
- **Batch 3（可并行）**：RP-4 + RP-5（sampler 与 HTTP server 独立）
- **Batch 4**：RP-6 → RP-7（顺序依赖，main_loop 先接 HTTP client，再改 prompt）
- **Batch 5**：RP-8（删除旧代码，必须在 RP-6 + RP-7 完成后）
- **Batch 6**：RP-9 + RP-10（验证层，可并行）

每个 Batch 完成后运行 `cargo check -p cozmio` + 相关 `cargo test`，失败则不推进下一 Batch。
