# Screen Memory Phase 1 Locked Implementation Plan

Date: 2026-05-21
Status: Locked draft for implementation sequencing
Design anchor: `docs/superpowers/specs/2026-05-21-screen-memory-design.md`
Related prior spec: `docs/superpowers/specs/2026-05-21-information-acquisition-fact-stream-design.md`

## 0. Locked Direction

本计划锁定的不是"大方向"，而是执行者无需再补判断的实现顺序与代码落点。

锁定目标：

> 在不破坏现有 `fact_stream` / `agent_query_api` / `main_loop` 事实边界的前提下，新建 `screen_memory` Layer 2：本地视频 + OCR + SQLite/FTS5 + 5 个只读工具端点，并复用现有本地 HTTP + token 鉴权入口。

必须同时满足：

- 写入时只存事实，不写任何 intent / importance / topic / task 推断。
- Layer 1 现有 `fact_stream` 与 `/timeline*` 端点保留可用，不回退、不重写、不删路径。
- Layer 2 新增实现必须是 **增量挂载**，不是把 Layer 1 替换成新系统。
- `main_loop` 现有 observer 链路不在本次重构中改成消费 screen memory；本次只负责把 screen memory 建成可被 agent 调用的新历史环境层。
- 前端 UI、播放器、时间线、回放对话框不在本计划范围内。

## 1. Flywheel Context

已读取：

- `claude-progress.txt`
- `feature_list.json`
- `verification/last_result.json`
- `docs/superpowers/specs/2026-05-21-screen-memory-design.md`
- `docs/superpowers/specs/2026-05-21-information-acquisition-fact-stream-design.md`
- 当前仓库相关代码
- `git status --short`
- `git log --oneline -5`

当前仓库不是干净状态：已有多处未提交修改，且 `cozmio/src-tauri/src/fact_stream/` 与 `cozmio/src-tauri/src/agent_query_api/` 在工作树中存在但仍是未跟踪文件。执行实施时必须把 screen memory 变更限制在本计划列出的文件集合，禁止顺手清理或重写无关脏变更。

## 2. Current Truth

### 2.1 已存在且必须视为基线的实现

1. `fact_stream` 已经落地为 **JSONL + PNG** 事实流，而不是 SQLite。
   - Schema 已存在：`cozmio/src-tauri/src/fact_stream/schema.rs:3-55`
   - Storage 已存在：`cozmio/src-tauri/src/fact_stream/storage.rs:6-170`
   - Reader 已存在：`cozmio/src-tauri/src/fact_stream/reader.rs:3-19`
   - Sampler 已存在：`cozmio/src-tauri/src/fact_stream/sampler.rs:5-117`

2. `agent_query_api` 已经落地为本地 HTTP 服务，并暴露 3 个 Layer 1 端点。
   - 路由：`/timeline`、`/timeline/cursor`、`/timeline/visual/:id`
   - 注册位置：`cozmio/src-tauri/src/agent_query_api/server.rs:42-52`
   - Handler 位置：`cozmio/src-tauri/src/agent_query_api/handlers.rs:54-214`

3. 鉴权机制已经存在，且真实路径不是 spec 里写的 `~/.cozmio/api_token`。
   - 真实 token 文件：`data_dir/cozmio/api_token`
   - 路径定义：`cozmio/src-tauri/src/agent_query_api/auth.rs:23-25`
   - API endpoint 文件：`data_dir/cozmio/api_endpoint`
   - 写入位置：`cozmio/src-tauri/src/agent_query_api/server.rs:112-116`

4. `main.rs` 已经在应用启动时拉起 query API server。
   - 模块注册：`cozmio/src-tauri/src/main.rs:21-22`
   - 启动 server：`cozmio/src-tauri/src/main.rs:482-496`

5. `main_loop` 当前仍然直接调用 `window_monitor` 抓当前屏幕，但最近 5 分钟活动事实是通过 HTTP 从 Layer 1 拉取的。
   - `FactStreamClient` 消费 `/timeline`：`cozmio/src-tauri/src/fact_stream/client.rs:18-71`
   - `main_loop` 调用 client：`cozmio/src-tauri/src/main_loop.rs:537-585`

6. `window_monitor` 现在只维护最小状态：抓图 + 标题变化判断；并没有 screen memory 所需的视频/OCR/segment 存储。
   - `WindowSnapshot`：`cozmio/src-tauri/src/window_monitor.rs:3-9`
   - `capture()`：`cozmio/src-tauri/src/window_monitor.rs:23-35`
   - `has_changed()` 仅比较标题：`cozmio/src-tauri/src/window_monitor.rs:38-44`

### 2.2 与设计文档存在的真实偏差

1. screen memory spec 说 Layer 1 已实现且不动，这与当前仓库相符；但旧 fact-stream spec 的末尾迁移说明里有"老 HTTP 端点不实现"表述，已经被仓库现实推翻。计划执行时必须 **信代码，不信过时描述**。

2. screen memory spec 写 token 在 `~/.cozmio/api_token`，仓库真实实现是 `dirs::data_local_dir()/cozmio/api_token`。实施时统一以现有 auth 模块为准，**不改 token 根路径**。

3. screen memory spec 以 SQLite 作为 Layer 2 主存储；仓库真实 Layer 1 仍是 JSONL。实施时不能"迁移" Layer 1 到 SQLite，只能新增 Layer 2 SQLite，并通过 import/link 方式桥接 Layer 1。

4. `fact_stream::schema::FORBIDDEN_FIELDS` 已经存在一版禁用字段列表（`cozmio/src-tauri/src/fact_stream/schema.rs:39-55`），但 screen memory spec 需要 **扩充另一套禁用字段**。实施时不能把 screen memory 的禁用字段塞回 Layer 1 schema 假装完成，而要在 `screen_memory` 自己的 struct 扫描测试里独立生效。

### 2.3 本计划明确不做的事

- 不改 `prompt_context` 的格式语义，只保留现有 `recent_window_activity_last_5m` 行为。
- 不把 `main_loop` 改成读取 screen memory。
- 不实现前端播放器、时间线 UI、缩略图面板。
- 不实现云端同步、多设备、MCP server 包装。
- 不给代码加入敏感词过滤、应用黑名单、importance 评分。

## 3. Implementation Shape

### 3.1 新模块骨架（锁定）

在 `cozmio/src-tauri/src/` 新增：

```text
screen_memory/
  mod.rs
  paths.rs
  types.rs
  health.rs
  capture/
    mod.rs
    supervisor.rs
    video_recorder.rs
    frame_catalog.rs
    ocr_runner.rs
    window_meta_linker.rs
    segment_builder.rs
  storage/
    mod.rs
    schema.rs
    writer.rs
    reader.rs
    stats.rs
  tools/
    mod.rs
    search_ocr.rs
    list_segments.rs
    read_segment.rs
    get_screenshot.rs
    get_neighbors.rs
  http_api/
    mod.rs
    handlers.rs
```

不新建独立 crate；直接作为 `src-tauri` 内部模块落地，原因：

- 现有 `agent_query_api`、`main_loop`、`fact_stream` 都在同一 crate；同 crate 最少接线成本。
- 本期目标是单机桌面进程内服务，不需要单独发布 screen_memory crate。
- 现有 `rusqlite`、`axum`、`tokio` 已在 `Cargo.toml` 中可用：`cozmio/src-tauri/Cargo.toml:18-37`。

### 3.2 数据目录（锁定）

以 `dirs::data_local_dir().join("cozmio")` 为根，新增：

```text
<data_dir>/cozmio/screen_memory/
  db.sqlite
  videos/
    YYYY-MM-DD/
      HHMM.mp4
      HHMM.mp4.tmp
      HHMM/
        000001.jpg      # ffmpeg 不可用时的 JPEG fallback 目录
```

禁止使用 `~/.cozmio/` 新根路径，避免与已存在的 token/api_endpoint 路径体系分裂。

### 3.3 进程模型（锁定）

- `main.rs` 启动时新增一个 `screen_memory::capture::supervisor` 后台任务。
- Query API 仍只启动 **一个** axum server；Layer 2 工具路由通过 `Router::nest("/tools", ...)` 挂到现有 server 上。
- `video_recorder`、`ocr_runner`、`window_meta_linker`、`segment_builder` 都不直接对外暴露；统一通过 `supervisor` 管理生命周期与 health。
- 所有写库操作统一走 `screen_memory::storage::writer::ScreenMemoryWriter` 单写者线程，其他后台任务通过 channel 发送写入请求。

### 3.4 存储边界（锁定）

- 视频原文件永远落盘，不进 SQLite blob。
- SQLite 只存索引与事实字段。
- OCR FTS5 表只存原文、bbox、confidence、frame_id，不存主题词或摘要。
- segment 是机械聚合，不是语义会话。

## 4. Key Path Tracing

### 4.1 启动链路

`main.rs` 启动流程将变成：

1. 现有 `QueryApiServer::serve()` 仍按 `cozmio/src-tauri/src/main.rs:482-496` 启动。
2. 在同一 setup 阶段初始化 `screen_memory::paths::ScreenMemoryPaths`。
3. 调 `screen_memory::storage::schema::ensure_schema()` 建表。
4. 启动 `screen_memory::capture::supervisor::spawn(...)`。
5. 在 `agent_query_api::server.rs` 把 `/tools/*` 路由挂载进同一 Router。

### 4.2 视频帧入库链路

`screen_memory::capture::supervisor`
→ `video_recorder` 每秒产生 `CapturedFrameFact`
→ channel
→ `ScreenMemoryWriter::append_frame_batch()`
→ `frames` 表
→ 如果切段条件触发，再由 `segment_builder` 发 `UpsertSegmentFact`
→ `segments` 表

### 4.3 OCR 入库链路

`video_recorder` 产出 frame 后
→ `ocr_runner` 拿到帧图片路径或临时导出 JPG
→ 调 PaddleOCR CLI
→ 产出 `OcrHitFact { frame_id, text, bbox, confidence }`
→ `ScreenMemoryWriter::append_ocr_hits()`
→ `ocr_text` FTS5 表
→ 同时把 `frames.ocr_status` 从 `pending` 改为 `done` / `failed`

### 4.4 Layer 1 窗口元数据导入链路

`window_meta_linker`
→ 通过 `FactStreamReader::range()` 读取 Layer 1 snapshots（`cozmio/src-tauri/src/fact_stream/reader.rs:12-18`）
→ 以 `(timestamp_ms, id)` bookmark 去重导入
→ 写 `window_events`
→ 用 `nearest_frame_id` 关联最近 frame

### 4.5 Agent 调用链路

外部 agent / Claude Code
→ `GET /tools/search_ocr`
→ `screen_memory::http_api::handlers::search_ocr`
→ `screen_memory::tools::search_ocr::run`
→ `screen_memory::storage::reader::search_ocr`
→ SQLite FTS5
→ 返回 frame_id / segment_id / timestamp / bbox / confidence / context_window_title

### 4.6 screenshot 回看链路

外部 agent / Claude Code
→ `GET /tools/get_screenshot?frame_id=...`
→ `screen_memory::tools::get_screenshot::run`
→ 查 `frames.video_path + offset_ms`
→ 优先从 LRU PNG cache 命中
→ 未命中则调用 ffmpeg 从 mp4 解出单帧 PNG
→ 返回 `image/png`

## 5. Locked Schema Decisions

### 5.1 SQLite 表（锁定）

必须建以下表：

- `frames`
- `segments`
- `window_events`
- `url_visits`
- `ocr_text` (FTS5)
- `tool_cache`（仅用于截图 LRU 元数据，不存语义）
- `import_state`（记录 Layer 1 导入 bookmark）

`import_state` 的存在是本计划新增锁定项，避免执行者再决定如何幂等导入：

```sql
CREATE TABLE import_state (
    import_key TEXT PRIMARY KEY,
    last_timestamp_ms INTEGER NOT NULL,
    last_source_id TEXT NOT NULL
);
```

锁定 `import_key='fact_stream_window_events'`。

### 5.2 Frame/segment ID 方案（锁定）

- Layer 2 的 `frame_id`、`segment_id`、`event_id`、`visit_id` 全部使用 ULID。
- Layer 1 `WindowSnapshot.id` 保持现状 UUID，不迁移。
- 因此需要在 `Cargo.toml` 新增 `ulid` 依赖，不复用现有 `uuid` 生成 Layer 2 主键。

理由：segment/frame 时间序可读，且不破坏 Layer 1 已有 ID 现实。

### 5.3 Segment 切分规则（锁定）

严格按 spec，不给执行者二次发挥：

- 新 frame 与当前 segment 同属一段，当且仅当：
  - `main_process_name` 相同（以 frame 对应的最近 `window_events.process_name` 为准），且
  - `timestamp_ms` 与上一 frame 差值 `<= 60000`
- 任何以下条件触发切段：
  - process_name 变化
  - 时间断裂 `> 60000`
  - 当天目录切换不是切段条件；segment 可跨整点，但不可跨时间断裂

`window_title` 变化只更新 `window_titles_json`，**不单独切段**。

### 5.4 OCR 引擎接入方式（锁定）

第一版固定采用 **外部 PaddleOCR CLI 子进程**，而不是引入 Rust 原生绑定。

原因：

- 仓库当前没有 Paddle 绑定依赖；直接上 binding 会引入平台安装和 ABI 决策熵。
- spec 已锁 PaddleOCR 优先，但没有锁死 binding 形式。
- CLI 子进程最符合现有 `ffmpeg` 子进程接法，也最容易把不可用状态暴露到 `/health`。

执行要求：

- `ocr_runner` 只依赖一个明确的 `paddleocr` 可执行路径配置项。
- 不存在时：`screen_memory.health.ocr_runner = "down"`；frame 继续落库，`ocr_status='failed'`。
- 不允许因为 OCR 不可用而阻断视频/segments/window_events 写入。

### 5.5 视频录制方案（锁定）

第一版固定采用 **ffmpeg 长进程 5 分钟分段**：

- `-f gdigrab -framerate 1`（Windows 主屏）
- `-c:v libx264 -preset veryfast -crf 28 -r 1`
- 每 5 分钟一段

当 ffmpeg 不存在或进程拉起失败：

- 自动降级到 JPEG fallback：每秒单张 JPEG 到 `videos/YYYY-MM-DD/HHMM/` 目录
- `frames.video_path` 仍填写相对路径，但标记 `storage_kind='jpeg_sequence'`（新增到 `frames` 表）
- `get_screenshot` 优先直接读 JPEG 再转 PNG 返回

这是本计划对 spec 的**必要补充**：没有 `storage_kind`，执行者无法在 mp4 与 JPEG fallback 间无歧义读取。

## 6. RP-1: Create `screen_memory` skeleton and bootstrap

### Goal

把 Layer 2 的模块边界、路径、health 状态与 schema 建立出来，但不先碰 Layer 1 行为。

### Files to change

- `cozmio/src-tauri/src/main.rs`
- `cozmio/src-tauri/src/agent_query_api/server.rs`
- `cozmio/src-tauri/src/screen_memory/mod.rs`
- `cozmio/src-tauri/src/screen_memory/paths.rs`
- `cozmio/src-tauri/src/screen_memory/health.rs`
- `cozmio/src-tauri/src/screen_memory/storage/schema.rs`
- `cozmio/src-tauri/Cargo.toml`

### Implementation

1. `main.rs` 注册 `mod screen_memory;`。
2. `paths.rs` 提供唯一根路径：`dirs::data_local_dir()/cozmio/screen_memory`。
3. `schema.rs` 创建所有 Layer 2 表；`ensure_schema()` 在启动时执行。
4. `health.rs` 定义：
   - `video_recorder_status: up|down|degraded`
   - `ocr_runner_status: up|down`
   - `disk_full: bool`
   - `db_recovery_required: bool`
   - `capture_mode: mp4|jpeg_sequence`
5. `agent_query_api::server.rs` 先预留 `nest("/tools", ...)`，即使 handler 还未填满，也先把模块接口接好。

### Verification

- `cargo test -p cozmio screen_memory::storage::schema`
- `cargo check -p cozmio`
- 启动应用后 `GET /health` 返回新增 `screen_memory` 状态块

## 7. RP-2: Implement SQLite writer/reader core

### Goal

完成 Layer 2 的真实持久化基座，保证单写者、只读查询、多读并发。

### Files to change

- `screen_memory/storage/writer.rs`
- `screen_memory/storage/reader.rs`
- `screen_memory/storage/stats.rs`
- `screen_memory/types.rs`

### Implementation

1. `ScreenMemoryWriter` 持有单个可写 `rusqlite::Connection`，启动时开启 WAL。
2. 定义写入消息枚举：
   - `AppendFrames(Vec<FrameFact>)`
   - `AppendOcrHits(Vec<OcrHitFact>)`
   - `AppendWindowEvents(Vec<WindowEventFact>)`
   - `UpsertSegment(SegmentFact)`
   - `AppendUrlVisits(Vec<UrlVisitFact>)`
   - `UpdateHealth(HealthFact)`
3. writer 每秒 flush/commit 一次；不允许每个模块自己开写连接。
4. `ScreenMemoryReader` 每次查询新建只读 connection。
5. `stats.rs` 提供 `/health` 所需：`disk_used_mb`、`frames_total`、`oldest_day`。

### Verification

- 单元测试：1000 frame 插入 + 查询
- 单元测试：WAL 模式下 reader/writer 并发读取
- 单元测试：FTS5 search 基础命中

## 8. RP-3: Implement video recorder and frame catalog

### Goal

把 1fps 视频事实变成 `frames` 表可查实体，并支持 mp4/jpg 双模式。

### Files to change

- `screen_memory/capture/supervisor.rs`
- `screen_memory/capture/video_recorder.rs`
- `screen_memory/capture/frame_catalog.rs`

### Implementation

1. `video_recorder` 独立维护当前 5 分钟 segment 的录制状态。
2. 每秒产出一个 `FrameFact`：
   - `frame_id`
   - `timestamp_ms`
   - `video_path`
   - `offset_ms`
   - `segment_id`（先挂到当前 mechanical segment）
   - `window_event_id = NULL`
   - `ocr_status='pending'`
   - `storage_kind='mp4'|'jpeg_sequence'`
3. `frame_catalog` 负责把录制时间基准映射成 `offset_ms`，禁止在查询时反推。
4. ffmpeg 不可用时切 JPEG fallback，并更新 health。
5. 这一层不做运动检测、不跳静帧。

### Verification

- mock ffmpeg 可用/不可用两套测试
- `frames` 行数与录制秒数相符
- `.tmp` → rename 原子性测试

## 9. RP-4: Implement OCR runner

### Goal

为每秒 frame 补齐全文搜索层，但 OCR 失败不阻塞事实写入。

### Files to change

- `screen_memory/capture/ocr_runner.rs`
- `screen_memory/tools/search_ocr.rs`

### Implementation

1. `ocr_runner` 从 frame 队列消费待 OCR 帧。
2. 对 mp4 模式：先按 frame 的 `video_path + offset_ms` 导出临时 JPG 再跑 OCR。
3. 对 jpeg_sequence 模式：直接读 JPEG。
4. CLI 解析结果后写 `ocr_text`，并更新 `frames.ocr_status`。
5. `search_ocr` 只接受自然语言 query，内部转 FTS5 安全语法；不暴露 OR/NOT。

### Verification

- query 转义单元测试
- limit cap 单元测试（默认 50，最大 200）
- OCR 失败时 `ocr_status='failed'` 且 frame 仍可被 neighbors/read_segment 看到

## 10. RP-5: Import Layer 1 window metadata and build segments

### Goal

把 Layer 1 `fact_stream` 作为窗口元数据底层通道引进 Layer 2，而不修改 Layer 1 文件布局和 API。

### Files to change

- `screen_memory/capture/window_meta_linker.rs`
- `screen_memory/capture/segment_builder.rs`
- 仅必要时少量改 `screen_memory/storage/reader.rs`

### Implementation

1. `window_meta_linker` 定时读取 `FactStreamReader::range()`。
2. 通过 `import_state` 中的 bookmark 增量导入，排序键固定为 `(timestamp_ms, source_id)`。
3. 每条 Layer 1 snapshot 映射到 Layer 2 `window_events`：
   - `event_id = ULID`
   - `timestamp_ms = snapshot.timestamp_ms`
   - `trigger_reason = snapshot.trigger_reason`
   - `window_title/process_name/pid/cwd` 直接透传
   - `nearest_frame_id` 通过 `ABS(frame.timestamp_ms - event.timestamp_ms)` 最小值查找
4. `segment_builder` 不读取 window title 文本做语义切分，只依据 process_name 和 60 秒时间断裂。
5. `segments.main_process_name` 以段内 frame 数最多的 `process_name` 统计得出；并列时取最早出现者，避免 nondeterminism。

### Verification

- bookmark 幂等测试：重复导入不重复写 window_events
- nearest_frame_id 正确性测试
- segment 切段边界测试：process change / 60s gap / title-only change

## 11. RP-6: Expose the 5 tool endpoints on existing query API

### Goal

在不新增第二个 server 的前提下，把 Layer 2 读工具暴露给 agent。

### Files to change

- `cozmio/src-tauri/src/agent_query_api/server.rs`
- `cozmio/src-tauri/src/agent_query_api/handlers.rs`（只保留 Layer 1）
- `cozmio/src-tauri/src/screen_memory/http_api/mod.rs`
- `cozmio/src-tauri/src/screen_memory/http_api/handlers.rs`
- `cozmio/src-tauri/src/screen_memory/tools/*.rs`

### Implementation

1. `agent_query_api::server.rs` 保留现有 `/timeline*` 路由不动。
2. 新增 `Router::nest("/tools", screen_memory::http_api::router(...))`。
3. Layer 2 工具固定为：
   - `GET /tools/search_ocr`
   - `GET /tools/list_segments`
   - `GET /tools/read_segment`
   - `GET /tools/get_screenshot`
   - `GET /tools/get_neighbors`
4. 全部复用现有 Bearer token middleware；不要再造第二套 token。
5. `GET /health` 扩展返回体，但保留 `ok` 与 `version` 字段，避免破坏现有调用者。

### Verification

- 5 个 handler 的 200/400/404/limit 边界测试
- 旧 `/timeline`、`/timeline/cursor`、`/timeline/visual/:id` 回归测试继续通过
- 无 token 调 `/tools/*` 返回 401

## 12. RP-7: Add forbidden-field enforcement and final verification

### Goal

把语义边界做成构建期失败条件，并给出 demo 级验证闭环。

### Files to change

- `screen_memory/types.rs`
- `screen_memory/storage/schema.rs`
- `screen_memory/.../tests`
- `docs/superpowers/specs/2026-05-21-information-acquisition-fact-stream-design.md`（仅顶部状态行）

### Implementation

1. 在 `screen_memory` 新增自己的 `FORBIDDEN_FIELDS`：
   - `importance_score`
   - `topic`
   - `task_inference`
   - `user_intent`
   - `workspace_hint`
   - `scene_label`
   - `activity_type`
   - `is_focused`
   - `engagement_score`
   - `main_topic`
2. 写单元测试扫描 `screen_memory` 暴露 struct 的字段名；命中即 fail。
3. 把旧 spec 顶部状态行更新为 `Status: Superseded by 2026-05-21-screen-memory-design.md`，但不删内容。
4. 保持 `fact_stream` 和 `agent_query_api` 目录内的 Layer 1 已有行为回归可测。

### Verification

- `cargo test -p cozmio screen_memory`
- `cargo test -p cozmio fact_stream`
- `cargo test -p cozmio agent_query_api`
- `cargo check -p cozmio`
- 手动/脚本 demo：
  - 录制 30 分钟浏览 session
  - 命中 `search_ocr`
  - `get_screenshot(frame_id)` 肉眼可验证关键词存在
  - 5 个问题至少 4 题证据一致

## 13. Risk → Detection Mapping

| Risk | Detection | Required response |
|---|---|---|
| ffmpeg 不存在或拉起失败 | `/health.screen_memory.video_recorder_status != "up"`；video recorder tests fail | 自动切 JPEG fallback，绝不阻断 frames 入库 |
| OCR CLI 不存在 | `/health.screen_memory.ocr_runner_status = "down"`；`ocr_status='failed'` 激增 | 保持工具可用，但 `search_ocr` 结果为 0；不得阻断 segment/window_events |
| Layer 1 导入重复写 | bookmark 幂等测试；`window_events` 行数重复增长 | 修 `import_state` 逻辑，禁止上线前跳过 |
| screenshot 无法从 mp4 解帧 | `get_screenshot` 404/500 测试；demo frame 回看失败 | 检查 `offset_ms` catalog 和 ffmpeg 解帧命令 |
| segment 切分掺入语义 | struct 字段扫描、segment tests 发现 title-only 切段 | 回退到 process_name/60s 纯机械规则 |
| 新 `/tools` 破坏旧 `/timeline` | 旧 agent_query_api tests fail | 回滚 router 改动，确保 only additive |
| SQLite 锁竞争 | reader/writer 并发测试失败 | 统一回单写者 + WAL；禁止多模块写连接 |
| spec/代码路径分裂（`~/.cozmio` vs LocalAppData） | auth tests / manual token path check | 统一以 `agent_query_api::auth` 为唯一真相 |
| dirty worktree 上误改 Layer 1 文件 | `git diff -- cozmio/src-tauri/src/fact_stream cozmio/src-tauri/src/agent_query_api` 超出计划范围 | 缩回变更，禁止顺手重构 |

## 14. 口子词扫描清单

计划执行前后，逐项扫掉这些未锁定表述：

- “可以考虑” → 已锁定为外部 PaddleOCR CLI / 现有 axum server 挂载
- “后面再决定” → `import_state`、`storage_kind`、ULID、Router::nest 都已定
- “视情况而定” → ffmpeg down 必降级 JPEG；OCR down 不阻断写入
- “适当优化” → 本期不做性能优化，不做 motion detection，不做主动清理
- “如果需要可以改 main_loop” → 本计划明确不改 main_loop 消费 screen memory
- “可以顺便迁移 Layer 1 到 SQLite” → 明确禁止
- “按经验切段” → 明确禁止，只有 process_name / 60s 规则
- “健康状态以后补” → 明确要求 RP-1 起就落 `/health` 状态块

## 15. Self-Review Checklist (A-F)

### A. Current Truth 完整性
- [x] 读取了 flywheel 文件与设计文档
- [x] 代码真实状态已核对到文件/行号
- [x] 识别了 spec 与仓库现实冲突点

### B. 边界锁定
- [x] 明确了本次不做 UI / MCP / main_loop 改造
- [x] 明确了 Layer 1 保留、Layer 2 增量挂载
- [x] 明确了 token/path 以现有 auth 模块为准

### C. 数据流闭合
- [x] 启动链路闭合
- [x] 视频/OCR/window_events/segment 写入链路闭合
- [x] agent 读工具链路闭合

### D. 决策熵清零
- [x] `import_state` 方案已锁定
- [x] `storage_kind` 方案已锁定
- [x] OCR/ffmpeg 接入方式已锁定
- [x] `/tools` 挂载位置已锁定

### E. 验证闭合
- [x] 每个 RP 都有最小验证
- [x] 有旧 `/timeline` 回归验证要求
- [x] 有最终 demo 级人工证据要求

### F. 语义边界自检
- [x] 没有把 importance/topic/task 推断塞进 schema
- [x] 没有要求代码做 summarize/find important moments/infer task
- [x] segment 定义保持机械事实聚合

## 16. Execution Order

唯一允许的执行顺序：

1. RP-1 模块骨架 + schema + health
2. RP-2 SQLite writer/reader
3. RP-3 video recorder + frame catalog
4. RP-4 OCR runner + search_ocr
5. RP-5 window_meta_linker + segment_builder
6. RP-6 `/tools/*` HTTP 端点挂载
7. RP-7 forbidden-field enforcement + final verification + old spec status sync

不得跳步先写 handler，不得先做 UI，不得先重构 Layer 1。

## 17. Handoff Rule

计划锁定后，下一步只能是执行与验证：

- 若要单会话并行开发：调用 `subagent-driven-development`
- 若要人工逐步落地：按 RP 顺序执行，并在结束前调用 `verification-before-completion`
