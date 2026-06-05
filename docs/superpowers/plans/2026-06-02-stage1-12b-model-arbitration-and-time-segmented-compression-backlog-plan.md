# Stage 1 Plan 12B: Model Arbitration And Time-Segmented Compression Backlog

日期：2026-06-02

状态：READY_FOR_IMPLEMENTATION

Tier：2 locked plan

输入：

- `docs/superpowers/plans/2026-06-02-stage1-12-bounded-world-compression-loop-plan.md`
- `docs/superpowers/plans/2026-06-02-stage1-14a-ocr-information-retention-evaluation-plan.md`
- `docs/superpowers/specs/2026-06-01-world-digestion-pipeline-design.md`
- `docs/superpowers/specs/2026-05-31-agent-loop-methodology.md`
- 当前运行问题报告：`memory/packets/buffers/world-session.md` 增长到 128MB、Ollama 502、warmup 长时间占用、Gold chunk 未写出。

## 0. 这次计划解决什么

Plan 12 已经把 raw world 压缩接到了 memory flywheel 上，但运行时暴露出三个系统问题：

1. Silver buffer 以 `source_kind` 单文件存在，没有日期、时间窗口、segment 维度。
2. world compression 绕过 `model_call_coordinator` 直接调用 Ollama，和 Recall / warmup / curator 争抢单卡。
3. 模型请求失败或仅返回 thinking 时，压缩任务没有进入可恢复的 durable job 状态。

Plan 12B 不是限制压缩飞轮。

Plan 12B 的目标是：

```text
把压缩飞轮改造成可排队、可恢复、可分段、可追踪、可长期运行的后台模型任务系统。
```

本计划不写短超时策略，不禁止 thinking，不把 busy 当失败，不因为 buffer 达到水位就丢世界事实。

## 1. 当前仓库真实状态

### 1.1 Packet 有时间，但 buffer 路径没有时间

文件：`cozmio/src-tauri/src/memory_runtime/packet.rs`

当前 `CanonicalPacket` 字段：

```rust
pub struct CanonicalPacket {
    pub packet_id: String,
    pub created_at: String,
    pub source_kind: String,
    pub source_paths: Vec<String>,
    pub source_refs: Vec<String>,
    pub time_start: Option<String>,
    pub time_end: Option<String>,
    pub body: String,
    pub content_hash: String,
    pub estimated_tokens: u32,
}
```

当前 `append_to_buffer()` 路径：

```rust
let buffer_path = buffers_dir.join(format!("{}.md", packet.source_kind));
```

实际效果：

```text
world-current -> memory/packets/buffers/world-current.md
world-day     -> memory/packets/buffers/world-day.md
world-session -> memory/packets/buffers/world-session.md
model-trace   -> memory/packets/buffers/model-trace.md
```

结论：

```text
packet 有 created_at/time_start/time_end，
archive 有 packet.created_at 日期目录，
Gold chunk 有日期，
daily branch 有日期，
但 Silver buffer 队列没有日期。
```

这会把多个 session、多个日期、多个时间段混入单个巨大 buffer。

### 1.2 Compression cursor 只知道 source_kind + byte offset

文件：`cozmio/src-tauri/src/memory_runtime/compression_slice.rs`

当前 cursor：

```rust
pub struct BufferCursor {
    pub source_kind: String,
    pub buffer_path: PathBuf,
    pub next_byte_offset: u64,
    pub last_consumed_at: Option<String>,
}
```

当前 slice 从：

```text
memory/packets/buffers/<source_kind>.md
```

按 byte offset 切。

缺口：

- cursor 不知道日期。
- cursor 不知道 segment。
- cursor 不知道 backlog oldest/newest。
- 单文件 trim 后，cursor 和 rewritten buffer 容易产生 offset 语义混乱。

### 1.3 Scheduler 已经绕开 coordinator

文件：`cozmio/src-tauri/src/memory_runtime/scheduler.rs`

当前注释：

```text
We bypass model_call_coordinator because we make a direct Ollama API call...
```

当前 `call_model_for_gold()` 直接构造 HTTP 请求到 Ollama：

```json
{
  "model": "...",
  "messages": [...],
  "stream": true,
  "options": {
    "temperature": 0.3,
    "num_predict": 2048
  }
}
```

运行问题：

- 单卡 Ollama 在 warmup / Recall / compression 并发时返回 502。
- retry 变成长时间占用逻辑，但没有进入统一模型队列。
- 运行时 Gold chunk 未写出。

### 1.4 Coordinator 当前把后台任务设计成 busy skip

文件：`cozmio/src-tauri/src/model_call_coordinator.rs`

当前 background 分类：

```rust
"memory_compaction" => ModelRequestClass {
    source: "memory_compaction",
    priority: ModelRequestPriority::Low,
    allow_wait: false,
}
```

测试也固定了：

```text
background loop must skip its tick when busy
```

这对普通 tick 型后台任务可以成立。

对 world compression 不成立。

world compression 是 durable memory job：

```text
busy != failed
busy = waiting
```

### 1.5 Thinking 当前可能被当作 Gold 输出

文件：`cozmio/src-tauri/src/memory_runtime/scheduler.rs`

当前逻辑：

```rust
if !content_buf.trim().is_empty() {
    return Ok(content_buf);
}
if !thinking_buf.trim().is_empty() {
    log::warn!("[world_compression] model returned empty content, using thinking output");
    return Ok(thinking_buf);
}
```

问题：

- thinking 可以记录。
- thinking 可以用于诊断。
- thinking 不能直接写成 Gold memory chunk。
- Gold memory 需要最终可消费 Markdown。

## 2. 设计锁

### 2.1 不再把 buffer 设计为 source_kind 单文件

禁止继续把 backlog 主队列写成唯一文件：

```text
memory/packets/buffers/<source_kind>.md
```

新的主队列：

```text
memory/packets/backlog/<source_kind>/<YYYY-MM-DD>/<segment-id>.md
memory/packets/backlog/<source_kind>/<YYYY-MM-DD>/<segment-id>.json
```

示例：

```text
memory/packets/backlog/world-session/2026-06-02/000001.md
memory/packets/backlog/world-session/2026-06-02/000001.json
memory/packets/backlog/world-session/2026-06-02/000002.md
memory/packets/backlog/model-trace/2026-06-02/000001.md
```

`buffers/` 可以保留为 legacy quarantine 或迁移输入，不能再作为唯一 Silver 队列。

### 2.2 Segment 是机械队列单元

每个 segment metadata 必须包含：

```json
{
  "segment_id": "000001",
  "source_kind": "world-session",
  "date": "2026-06-02",
  "created_at": "...",
  "time_start": null,
  "time_end": null,
  "source_paths": [],
  "packet_ids": [],
  "content_hashes": [],
  "source_refs": [],
  "byte_count": 0,
  "estimated_tokens": 0,
  "status": "pending"
}
```

这些字段都是机械事实。

`status` 只描述队列状态：

```text
pending
running
consumed
failed_waiting_retry
needs_finalize
archived
```

不得加入语义状态。

### 2.3 Compression job 是 durable job

模型忙、502、provider 暂不可用、content empty 都不能推进 cursor。

它们只改变 job record：

```text
queued -> running -> waiting_model_slot
queued -> running -> needs_finalize
queued -> running -> failed_waiting_retry
queued -> running -> completed
```

job record 必须落盘。

### 2.4 Coordinator 负责仲裁，不负责丢弃任务

world compression 必须走 `model_call_coordinator`。

但不能使用旧的 `allow_wait=false skip tick` 语义。

新增 request source：

```text
world_compression
world_compression_finalize
warmup
```

调度目标：

```text
Recall / foreground user-visible paths 仍为最高优先级。
world compression 可以等待模型槽位。
warmup 可以等待模型槽位。
等待状态必须可见。
```

### 2.5 Thinking 保留，但不直接进入 Gold

规则：

- thinking 写入 trace / run record。
- content 非空时，content 进入 Gold 校验。
- content 空但 thinking 非空时，job 进入 `needs_finalize`。
- finalize 请求只基于 bounded evidence + thinking digest + source refs 生成最终 Markdown。
- finalize 成功后写 Gold。
- finalize 不成功时，job 保持可恢复状态。

## 3. Success Picture

### 路径 A：单文件 buffer 不再增长为巨型混合队列

运行一段时间后，用户看到：

```text
memory/packets/backlog/world-session/2026-06-02/000001.md
memory/packets/backlog/world-session/2026-06-02/000002.md
...
```

而不是：

```text
memory/packets/buffers/world-session.md 128MB
```

### 路径 B：模型忙时压缩任务等待，不丢失

当 Recall 或 warmup 正在使用模型：

- compression job 保留。
- segment status 不变为 consumed。
- cursor 不前进。
- 下次模型槽位可用后继续。
- run record 能看到 wait_ms / active_holder / queue_position。

### 路径 C：thinking 不污染 Gold

当模型只返回 thinking：

- thinking_chars 写入 run record。
- Gold chunk 不写 thinking 原文。
- job 进入 `needs_finalize`。
- finalize 成功后写入 Gold chunk。

### 路径 D：缺失文件可以解释

如果 `memory/chunks/`、`memory/branches/`、`tree_index.json` 不存在，报告必须说清：

```text
no completed compression job yet
pending_segments=N
waiting_jobs=N
oldest_pending_at=...
last_model_error=...
```

不能让用户只能看到“好多文件不存在”。

## 4. Acceptance Evidence

### 静态验证

```powershell
cargo check -p cozmio --lib
cargo check -p cozmio --bin cozmio
powershell -NoProfile -ExecutionPolicy Bypass -File verification/scan_stage1_no_field_protocols.ps1
```

期望：exit code 0。

### 专项验证

新增：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_time_segmented_compression_backlog.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_world_compression_model_queue.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_compression_job_recovery.ps1
```

期望：

- backlog segment path 存在。
- legacy single buffer 不再是主写入目标。
- cursor 包含 source_kind/date/segment_id/byte_offset。
- model call 通过 coordinator。
- busy/waiting 不推进 cursor。
- needs_finalize 不写 Gold。
- completed 后写 chunk、branch、tree index、spine。

### 运行时 M3

启动 cozmio.exe 后：

```text
cozmio.log contains [world_compression] backlog_segment_written
cozmio.log contains [world_compression] job_queued
cozmio.log contains [world_compression] model_slot_waiting 或 model_slot_acquired
cozmio.log contains [world_compression] chunk_written
```

文件证据：

```text
memory/packets/backlog/<source_kind>/<date>/<segment>.md
memory/runs/digestion/<date>/<job-id>.json
memory/chunks/<date-or-id>.md
memory/branches/source/<source_kind>.md
memory/branches/daily/<date>.md
memory/tree_index.json
memory/spine.md
```

## 5. RP 列表

### RP-1：Time-Segmented Backlog 路径和 segment metadata

**Current Truth**

- `MemoryRuntimePaths` 当前有 `packet_buffers_dir` 和 `packet_cursors_dir`。
- 没有 `packet_backlog_dir`。
- `append_to_buffer()` 写入 `buffers/<source_kind>.md`。

**Implementation Shape**

修改：

```text
cozmio/src-tauri/src/memory_runtime/paths.rs
cozmio/src-tauri/src/memory_runtime/packet.rs
```

新增 path：

```rust
pub packet_backlog_dir: PathBuf,
pub packet_backlog_consumed_dir: PathBuf,
pub packet_backlog_failed_dir: PathBuf,
```

新增 types：

```rust
pub struct PacketBacklogSegmentMeta {
    pub segment_id: String,
    pub source_kind: String,
    pub date: String,
    pub created_at: String,
    pub time_start: Option<String>,
    pub time_end: Option<String>,
    pub source_paths: Vec<String>,
    pub packet_ids: Vec<String>,
    pub content_hashes: Vec<String>,
    pub source_refs: Vec<String>,
    pub byte_count: u64,
    pub estimated_tokens: u32,
    pub status: BacklogSegmentStatus,
}
```

新增 function：

```rust
pub fn append_to_backlog_segment(
    paths: &MemoryRuntimePaths,
    packet: &CanonicalPacket,
) -> Result<BacklogAppendResult, String>
```

写入规则：

- 依据 `packet.created_at[..10]` 选择 date 目录。
- 依据 source_kind 选择 source 目录。
- 当前 segment 未超过 `MODEL_INPUT_HARD_REJECT_TOKENS` 前可追加。
- 超过时创建下一个 segment。
- segment md header 写机械 metadata。
- segment json 写完整 metadata。
- content_hash 去重范围为同 source_kind + date 的 pending/running segments。

**Key Path Tracing**

```text
scan_bronze_sources
  -> CanonicalPacket
  -> append_to_backlog_segment
  -> memory/packets/backlog/<source_kind>/<date>/<segment>.md
  -> segment metadata json
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| 继续写入唯一 source_kind buffer | verifier 检查新 packet 后 backlog segment mtime 改变，legacy buffer mtime 不作为主证据 |
| segment 缺少时间 | verifier 检查 date/created_at/time_start/time_end 字段 |
| 去重跨日期误伤 | fixture 同 content_hash 不同 date，保留两个 segment |

**Acceptance Evidence**

- `verify_time_segmented_compression_backlog.ps1` PASS。
- 单测覆盖同 date 追加、跨 date 分开、segment rollover、hash 去重。

### RP-2：Cursor 从 source_kind offset 升级为 segment cursor

**Current Truth**

- `BufferCursor` 只有 `source_kind/buffer_path/next_byte_offset/last_consumed_at`。
- `select_next_slice()` 从 `buffers/<source_kind>.md` 按 offset 切。

**Implementation Shape**

修改：

```text
cozmio/src-tauri/src/memory_runtime/compression_slice.rs
```

新增 cursor：

```rust
pub struct SegmentCursor {
    pub source_kind: String,
    pub date: String,
    pub segment_id: String,
    pub segment_path: PathBuf,
    pub next_byte_offset: u64,
    pub last_consumed_at: Option<String>,
}
```

新增 selection：

```rust
pub fn select_next_backlog_slice(
    paths: &MemoryRuntimePaths,
    max_tokens: u32,
) -> Result<Option<CompressionSlice>, String>
```

选择顺序：

```text
oldest date
  -> lowest segment id
  -> cursor offset
```

slice metadata 必须包含：

```rust
pub date: String,
pub segment_id: String,
pub segment_status_path: PathBuf,
```

cursor 推进规则：

- Gold chunk、branch、tree index、spine、run record 全部写成功后推进。
- segment 全部消费后 metadata status 改为 `consumed`，文件移动到 consumed 目录或保留并标记 consumed。
- 任意失败不推进。

**Key Path Tracing**

```text
backlog pending segment
  -> select_next_backlog_slice
  -> model job
  -> Gold writes completed
  -> advance segment cursor
  -> segment consumed/archive
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| trim 文件导致 offset 错乱 | 新实现不依赖 rewrite 同一巨大 buffer |
| 新 segment 饿死旧 segment | verifier 检查 oldest-first |
| 失败推进 cursor | fixture 模拟 model error，cursor 不变 |

**Acceptance Evidence**

- 单测：失败不推进，成功推进，segment rollover 后进入下一 segment。
- verifier：cursor json 包含 source_kind/date/segment_id/byte_offset。

### RP-3：World compression 重新接入 model_call_coordinator

**Current Truth**

- `scheduler.rs::call_model_for_gold()` 直接 HTTP 调 Ollama。
- `model_call_coordinator.rs` 已存在。
- 当前 Low 后台分类使用 `allow_wait=false`。

**Implementation Shape**

修改：

```text
cozmio/src-tauri/src/model_call_coordinator.rs
cozmio/src-tauri/src/memory_runtime/scheduler.rs
```

新增 request source：

```rust
"world_compression" => ModelRequestClass {
    source: "world_compression",
    priority: ModelRequestPriority::Low,
    allow_wait: true,
}
"world_compression_finalize" => ModelRequestClass {
    source: "world_compression_finalize",
    priority: ModelRequestPriority::Low,
    allow_wait: true,
}
"warmup" => ModelRequestClass {
    source: "warmup",
    priority: ModelRequestPriority::Low,
    allow_wait: true,
}
```

要求：

- compression 进入 coordinator 后再打 provider。
- coordinator 记录 queue facts。
- 用户可见 Recall 仍排在前面。
- compression 等待不会丢 job。

**Key Path Tracing**

```text
compression job
  -> classify_request_source("world_compression")
  -> coordinator.acquire
  -> model call
  -> release permit
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| direct Ollama 路径残留 | scan `memory_runtime/scheduler.rs` 中直接绕过 coordinator 的注释/路径 |
| background job 队列堵死用户请求 | test queue ordering: recall_agent outranks world_compression |
| busy 仍变 skip | job record 状态必须是 waiting/running，不是 no_write_reason skip |

**Acceptance Evidence**

- `verify_world_compression_model_queue.ps1` PASS。
- 单测更新旧 `background loops skip` 断言，区分 ordinary tick loop 与 durable compression job。

### RP-4：Compression durable job record

**Current Truth**

- `DigestionRunRecord` 记录一次 run。
- busy / 502 / content empty 目前以 error record 结束，缺少 durable pending job。

**Implementation Shape**

新增：

```text
cozmio/src-tauri/src/memory_runtime/job.rs
```

Job path：

```text
memory/runs/digestion/jobs/<date>/<job-id>.json
```

Job fields：

```rust
pub struct CompressionJobRecord {
    pub job_id: String,
    pub source_kind: String,
    pub date: String,
    pub segment_id: String,
    pub segment_path: String,
    pub status: CompressionJobStatus,
    pub created_at: String,
    pub updated_at: String,
    pub model_wait_ms: Option<u64>,
    pub model_run_ms: Option<u64>,
    pub prompt_tokens: Option<u64>,
    pub completion_tokens: Option<u64>,
    pub content_chars: Option<u64>,
    pub thinking_chars: Option<u64>,
    pub error_layer: Option<String>,
    pub error_message: Option<String>,
    pub chunk_id: Option<String>,
}
```

Statuses：

```text
queued
waiting_model_slot
running_model
needs_finalize
writing_gold
completed
failed_waiting_retry
```

**Key Path Tracing**

```text
slice selected
  -> job queued
  -> waiting_model_slot
  -> running_model
  -> needs_finalize or writing_gold
  -> completed
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| app restart loses pending compression | pending jobs loaded on startup |
| model busy becomes failed terminal | status remains waiting/failed_waiting_retry, cursor unchanged |
| missing files unexplained | runtime audit lists pending/failed jobs |

**Acceptance Evidence**

- Restart fixture: pending job remains visible.
- `memory/runs/digestion/jobs/<date>/*.json` exists.
- unified eval can report pending job counts.

### RP-5：Thinking/content 分离与 finalize job

**Current Truth**

- `call_model_for_gold()` returns thinking when content empty.
- Gold output validation only sees returned markdown.

**Implementation Shape**

修改：

```text
cozmio/src-tauri/src/memory_runtime/scheduler.rs
cozmio/src-tauri/src/memory_runtime/gold_writer.rs
```

新增 result type：

```rust
pub struct GoldModelResponse {
    pub content: String,
    pub thinking: String,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
}
```

规则：

- content 非空：进入 `validate_gold_output()`。
- content 空 + thinking 非空：job status = `needs_finalize`。
- `needs_finalize` 调用 `build_gold_finalize_prompt()`。
- finalize prompt 输入包括：
  - bounded evidence slice。
  - source refs。
  - thinking digest 或 thinking excerpt。
  - target tokens。
- finalize 输出 content 后再写 Gold。
- thinking 不直接写入 chunk markdown。

**Key Path Tracing**

```text
model stream
  -> content_buf/thinking_buf
  -> content non-empty: validate/write
  -> content empty + thinking non-empty: needs_finalize
  -> finalize model call
  -> validate/write
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| thinking 被写入 Gold | verifier grep chunk for known thinking fixture text |
| content empty terminal失败丢 job | job status needs_finalize |
| finalize 丢 source refs | validate_gold_output rejects missing refs |

**Acceptance Evidence**

- Fixture provider only-thinking -> no chunk written yet, job needs_finalize。
- Fixture finalize content -> chunk written with source refs。

### RP-6：Warmup 变为 coordinator job

**Current Truth**

- `recall_agent::session::warmup_ollama()` 直接调用 provider.chat。
- 运行报告显示 warmup 可能长时间占用模型。

**Implementation Shape**

修改：

```text
cozmio/src-tauri/src/recall_agent/session.rs
cozmio/src-tauri/src/model_call_coordinator.rs
```

要求：

- warmup 进入 coordinator source `warmup`。
- warmup 写 runtime record：

```text
runtime/model_warmup/<date>/<run-id>.json
```

record 包含：

```text
queued_at
started_at
finished_at
model
provider
prompt_tokens
completion_tokens
elapsed_ms
status
error
```

不得写固定短超时。

不得绕过 coordinator。

**Key Path Tracing**

```text
startup
  -> warmup job queued
  -> coordinator acquire
  -> provider.chat
  -> record written
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| warmup 继续绕过队列 | scan direct provider.chat without coordinator permit |
| warmup 状态不可见 | record missing |
| warmup 抢占 Recall | queue ordering test |

**Acceptance Evidence**

- warmup record exists。
- coordinator trace/log shows warmup source。

### RP-7：Backlog health / retention report

**Current Truth**

- Plan 14A 用 OCR retention 思路定位链路损失。
- Plan 12 当前没有 backlog retention report。

**Implementation Shape**

新增：

```text
memory/runtime_audit.json 扩展
verification/stage1/verify_compression_backlog_health.ps1
```

Report fields：

```json
{
  "backlog_segment_count": 0,
  "pending_segment_count": 0,
  "running_job_count": 0,
  "needs_finalize_count": 0,
  "completed_job_count": 0,
  "pending_bytes": 0,
  "consumed_bytes": 0,
  "cursor_lag_bytes": 0,
  "oldest_pending_at": null,
  "last_model_wait_ms": null,
  "last_model_run_ms": null,
  "last_error_layer": null,
  "last_error_message": null,
  "gold_chunk_count": 0,
  "source_ref_retention_rate": null
}
```

**Key Path Tracing**

```text
backlog segments + job records + chunks
  -> runtime audit
  -> stage1 verifier
  -> unified eval dimension
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| 文件不存在无法解释 | audit has counts and last error |
| backlog grows silently | pending_bytes/cursor_lag_bytes visible |
| source refs lost | source_ref_retention_rate drops |

**Acceptance Evidence**

- `runtime_audit.json` includes backlog section。
- verifier can explain no chunk state as pending/waiting/failed, not silent absence。

### RP-8：Legacy buffer migration

**Current Truth**

- Runtime may already contain:

```text
memory/packets/buffers/world-session.md
memory/packets/buffers/world-day.md
memory/packets/buffers/world-current.md
memory/packets/buffers/model-trace.md
```

Some may be very large.

**Implementation Shape**

新增 migration：

```text
cozmio/src-tauri/src/memory_runtime/backlog_migration.rs
```

Rules：

- On bootstrap, detect non-empty legacy buffers.
- Split them into backlog segments by source_kind + current date or packet headers when available.
- Preserve legacy file under:

```text
memory/packets/legacy_buffers/<timestamp>/<source_kind>.md
```

- Write migration report:

```text
memory/packets/legacy_buffers/<timestamp>/migration_report.json
```

- Do not delete original until segments and report are written.

**Key Path Tracing**

```text
legacy buffers/<source_kind>.md
  -> parse packet headers
  -> backlog segments
  -> migration report
  -> archive legacy file
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| migration loses evidence | byte_count_before >= sum segment bytes, report difference |
| huge file read causes failure | stream split or bounded read chunks |
| date unknown | use migration date and mark date_source="migration" |

**Acceptance Evidence**

- legacy 128MB buffer can be segmented without Gold write。
- migration report exists。
- backlog health sees new segments。

### RP-9：Verification and unified eval integration

**Current Truth**

- Plan 13 unified eval exists.
- Plan 12 verifiers exist but do not check time-segmented backlog or durable jobs.

**Implementation Shape**

新增/修改：

```text
verification/stage1/verify_time_segmented_compression_backlog.ps1
verification/stage1/verify_world_compression_model_queue.ps1
verification/stage1/verify_compression_job_recovery.ps1
verification/stage1/verify_compression_backlog_health.ps1
verification/stage1/eval_manifest.json
verification/stage1/run_unified_agent_memory_eval.ps1
verification/README.md
```

新增 dimension：

```text
compression_backlog
model_arbitration
compression_recovery
```

**Key Path Tracing**

```text
runtime files/logs
  -> stage1 verifiers
  -> unified eval
  -> latest.json
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| 只有静态 PASS，无运行时证据 | verifier checks mtime freshness |
| 旧 buffer 继续增长 | compression_backlog FAIL |
| direct Ollama path remains | model_arbitration FAIL |

**Acceptance Evidence**

- unified eval report includes all three dimensions。
- Missing Gold files have a reason from backlog health。

## 6. 不属于本计划

本计划不实现：

- OCR 算法优化。
- Skill flywheel。
- Dream / counterfactual reasoning。
- UI 新页面。
- 多节点同步。
- 删除 Bronze 原始事实。

## 7. 执行顺序

1. RP-1：新增 time-segmented backlog paths + segment metadata。
2. RP-2：segment cursor + slice selection。
3. RP-8：legacy buffer migration。
4. RP-3：world compression 重新接 coordinator。
5. RP-4：durable job record。
6. RP-5：thinking/content 分离与 finalize。
7. RP-6：warmup coordinator job。
8. RP-7：backlog health report。
9. RP-9：verification + unified eval。

顺序理由：

```text
先解决队列物理形态，
再解决消费 cursor，
再迁移旧文件，
再接模型仲裁，
再补 job 状态和验证。
```

## 8. A-F 自我审查

**A. 输入完整**

- 已读 Plan 12。
- 已读 `packet.rs`、`paths.rs`、`compression_slice.rs`、`scheduler.rs`、`model_call_coordinator.rs`。
- 已纳入运行时报告中的 128MB buffer、502、warmup 长占用、Gold 未写出。

**B. Current Truth 真实**

- 当前 buffer 路径确实为 `memory/packets/buffers/<source_kind>.md`。
- 当前 cursor 确实只有 source_kind + byte offset。
- 当前 world compression 确实绕开 coordinator。
- 当前 coordinator 的 background loop 分类确实存在 `allow_wait=false`。

**C. 数据流闭环**

```text
Bronze source
  -> CanonicalPacket
  -> time-segmented backlog
  -> segment cursor
  -> durable compression job
  -> coordinator model slot
  -> content/finalize
  -> Gold chunk
  -> branch/tree/spine
  -> Recall consumption
  -> unified eval
```

**D. 语义边界**

- Code only handles time, source, path, byte count, token estimate, cursor, queue status, model result facts。
- Model writes semantic compression Markdown。
- Thinking is not written into Gold directly。

**E. 验收可裁决**

- 每个 RP 都有文件、命令、mtime、log 或 report 证据。
- Missing files must have backlog health explanation。

**F. 口子词扫描**

- 本计划不使用短超时作为完成条件。
- 本计划不使用禁 thinking 作为完成条件。
- 本计划不把 busy 作为 failed compression。
- 本计划不把 buffer 水位作为丢弃世界事实的理由。
