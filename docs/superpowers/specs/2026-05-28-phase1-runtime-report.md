# Phase 1 + B1 Runtime Report (2026-05-28 15:07-15:36)

Date: 2026-05-28
Type: Runtime Verification Report
Status: OCR 链路部分工作,需 Phase 2 深入修复

## 执行摘要

**Phase 1(4 RP)+ B1(旧工具退役)已全部 ship 到 master 并生效**。应用于 15:07:41 启动,Phase 1 诊断 log 全部出现,但发现 **OCR worker 几乎不工作**的严重问题。

## 证据收集(Phase 1 四类诊断 log)

### ✅ 证据 1:[Startup] 启动统计

```
2026-05-28 15:07:41 [Startup] db_size=22978560 wal_size=41603792 frames=50067 ocr_text=92649 ocr_done=2934
```

**关键发现**:
- **WAL bloat**:wal_size=41.6MB > db_size=22.9MB(典型 WAL 未 checkpoint)
- **OCR 完成率极低**:ocr_done=2934 / frames=50067 = **5.86%**
- **OCR 文本稀疏**:ocr_text=92649 / frames=50067 = 1.85 行/帧(预期 ~30%)

### ✅ 证据 2:[ScreenMemoryWriter] flush 计数

```
15:08:05 flushed frames=2 ocr_hits=0 window_events=0 segments=1 url_visits=0
15:08:06 flushed frames=0 ocr_hits=0 window_events=8 segments=0 url_visits=0
15:08:07 flushed frames=1 ocr_hits=0 window_events=0 segments=0 url_visits=0
...
15:36:29 flushed frames=2 ocr_hits=0 window_events=0 segments=0 url_visits=0
15:36:34 flushed frames=2 ocr_hits=0 window_events=0 segments=0 url_visits=0
```

**关键发现**:
- Writer 每秒 flush 正常工作
- **`ocr_hits=0` 持续 28 分钟**(15:08-15:36)
- frames 持续写入(每秒 1-2 帧)
- 说明 **OCR daemon 没有向 writer 发送任何 hits**

### ✅ 证据 3:[OcrRunner] daemon 启动

```
15:08:05 [OcrRunner] selected OCR backend source=dev:verification_venv_gpu python=D:\C_Projects\Agent\cozmio\verification\ocr_runtime\venv-gpu\Scripts\python.exe script=D:\C_Projects\Agent\cozmio\scripts\paddle_ocr_daemon.py backend_id=paddle_cpu_safe device=cpu
15:08:07 [ocr_daemon] spawning python=... script=...
15:08:07 [ocr_daemon] spawned pid=11604, waiting for READY (timeout=180s)
15:08:12 [ocr_daemon] still waiting, elapsed=5s
15:08:14 [ocr_daemon stderr] runtime_diagnostics {"ok": true, ..., "ocr_init_ok": false, "probe_init": true, ...}
15:08:15 [ocr_daemon] READY after 8.3s
```

**第一次 daemon 启动**:
- Backend 选中成功
- Daemon spawn 成功(pid=11604)
- **但 `ocr_init_ok: false`**(PaddleOCR 初始化失败)
- 仍然输出 READY(这是 probe 模式的 READY,不是真正的工作模式)

```
15:18:42 [ocr_daemon] spawned pid=15976, waiting for READY (timeout=180s)
15:18:59 [ocr_daemon stderr] runtime_diagnostics {"ok": true, ..., "ocr_init_ok": false, "probe_init": true, ...}
15:19:03 [ocr_daemon stdout] READY
15:19:03 [ocr_daemon] READY after 21.0s
```

**第二次 daemon 重启**:
- 新 pid=15976
- 仍然 `ocr_init_ok: false`
- 但这次 READY 后**有 OCR 输出**(日志里看到大量中文 OCR 文本)

### ❌ 证据 4:[RecallStreamSink] 未测试

用户未进行 chat 测试,所以没有 `[RecallStreamSink]` log。

## 根因分析

### §2 OCR 链路:候选 E(新发现)— OCR worker 未启动或立即退出

**Phase 1 plan 的 4 个候选(A/B/C/D)全部不成立**:
- ❌ 候选 A(WAL bloat):虽然 WAL 确实 bloat,但 `ocr_hits=0` 说明根本没有新 hits 写入
- ❌ 候选 B(channel 丢消息):日志里完全没有 `AppendOcrHits send failed`
- ❌ 候选 C(schema rollback):没有 hits 进入 writer,不存在 rollback
- ❌ 候选 D(时间窗错位):reader 的问题,与 writer `ocr_hits=0` 无关

**新候选 E:OCR worker 线程未启动或启动后立即退出**

证据:
1. `supervisor.start()` 调用了 `ocr_runner.start_worker()`(代码已确认)
2. Daemon 两次 spawn 都 READY 了
3. 但 **日志里完全没有**:
   - `[OcrRunner] hits empty for frame ...`(Phase 1 RP-3 加的 log)
   - `[OcrRunner] AppendOcrHits sent/failed ...`(Phase 1 RP-3 加的 log)
   - 任何 OCR worker 处理帧的痕迹
4. 第二次 daemon READY 后,日志里有 2 条 `[ocr_daemon stdout] {"frame_id":"...", "ok":true, "hits":[...]}`
   - 说明 daemon **能工作**
   - 但 writer flush 仍然 `ocr_hits=0`
   - 说明这 2 条 OCR 结果**没有被 worker 发送给 writer**

**推断**:
- `start_worker()` spawn 了线程
- 线程进入 `run_worker_loop`
- `pop_next_worker_frame` 等待队列中的帧
- **但队列里没有帧**(或者 worker 在等待前就退出了)

可能原因:
1. `supervisor.tick()` 调用 `ocr_runner.enqueue(frame)`,但 enqueue 内部因为某个条件(如 `is_available()` 返回 false)直接 mark_frame_failed,没有真正入队
2. Worker 线程 panic 了,但 panic 被吞了(Rust 线程 panic 不会传播到主线程)
3. Worker 线程在 `pop_next_worker_frame` 的 wait 循环中,但 `queue.wake.notify_one()` 没有被调用

## Phase 2 行动计划

### 立即行动:加 OCR worker 心跳 log

在 `run_worker_loop` 开头加:
```rust
log::info!("[OcrRunner] worker thread started");
let mut processed_count = 0u64;
let mut last_heartbeat = Instant::now();

loop {
    if last_heartbeat.elapsed() >= Duration::from_secs(10) {
        log::info!("[OcrRunner] worker heartbeat: processed={} queue_len={}", 
                   processed_count, 
                   queue.state.lock().unwrap().pending.len());
        last_heartbeat = Instant::now();
    }
    
    let frame = match pop_next_worker_frame(&queue, &status, &core.writer_tx) {
        Some(frame) => frame,
        None => {
            log::info!("[OcrRunner] worker thread exiting (shutdown or queue closed)");
            return;
        }
    };
    
    processed_count += 1;
    // ... 现有处理逻辑
}
```

### 检查 enqueue 路径

在 `ocr_runner.rs::enqueue` 方法开头加:
```rust
log::debug!("[OcrRunner] enqueue called for frame {}", frame.frame_id);
if !self.is_available() {
    log::warn!("[OcrRunner] enqueue rejected: OCR backend unavailable");
    // ... 现有 mark_frame_failed 逻辑
}
```

### 检查 supervisor tick 是否调用 enqueue

在 `supervisor.rs::tick` 的 `self.ocr_runner.enqueue(frame.clone());` 前后加 log。

## B1 旧工具退役:未验证

用户未进行 chat 测试,无法确认:
- Trace 里是否只出现 read/grep/glob 三工具
- 旧 4 工具(grep_screen/read_screen/grep_memory/read_memory)是否真的不再被调用

## §1 §3 §4:未验证

- §1 glob tilde 展开:需 chat 测试
- §3 模型不说话:需 chat 测试
- §4 ffmpeg 闪窗:需观察 5 分钟

## 下一步

**用户需要**:
1. Chat 一次,触发 recall_agent 调用工具
2. 观察 5 分钟,看是否有 ffmpeg 闪窗
3. 把最新的 trace 文件路径告诉我

**我需要**:
1. 写 Phase 2 plan,修复 OCR worker 不工作的问题
2. 加心跳 log + enqueue log,造更多反馈
3. 可能需要检查 `is_available()` 的返回值(虽然 daemon READY 了,但 `start_worker` 可能因为其他原因返回 false)

## 附录:关键时间线

| 时间 | 事件 | 说明 |
|---|---|---|
| 15:07:41 | 应用启动 | [Startup] log 出现 |
| 15:08:05 | Screen memory capture started | mode=mp4 |
| 15:08:05 | OCR backend selected | source=dev:verification_venv_gpu |
| 15:08:07 | OCR daemon spawn | pid=11604 |
| 15:08:15 | OCR daemon READY | ocr_init_ok=false,8.3s |
| 15:08:05-15:36:34 | Writer flush 持续 | ocr_hits=0 持续 28 分钟 |
| 15:18:42 | OCR daemon 重启 | pid=15976 |
| 15:19:03 | OCR daemon READY | ocr_init_ok=false,21.0s |
| 15:15:04 + 15:18:xx | 2 条 OCR stdout | 有 hits,但未进 writer |

## 维护历史

| 日期 | 改动 | 作者 |
|---|---|---|
| 2026-05-28 | 初版,Phase 1 + B1 runtime 验证报告 | 主 agent |
