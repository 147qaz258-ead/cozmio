# Phase 2 — OCR Worker Heartbeat & Diagnostics Plan

Date: 2026-05-28
Type: Implementation Plan(decision-complete)
Owner: 主 agent
Plan ID: PHASE2-OCR-WORKER-DIAGNOSTICS-2026-05-28

## 上游依据

- `docs/superpowers/specs/2026-05-28-phase1-runtime-report.md` — Phase 1 runtime 验证发现 OCR worker 几乎不工作(`ocr_hits=0` 持续 28 分钟,只有 2 条 OCR 输出)
- `docs/superpowers/specs/2026-05-28-cozmio-product-bugs-problem-definition.md` — §2 OCR 链路问题定义
- `.agents/skills/systematic-debugging/SKILL.md` — NO FIXES WITHOUT RELIABLE FEEDBACK LOOP FIRST

## 目标

**造更多反馈**,让下次实测能精确定位 OCR worker 为什么不处理帧。

Phase 2 **不修复产品逻辑**,只加诊断 log。修复留 Phase 3。

## Phase 1 → Phase 2 的关键洞察

Phase 1 plan 假设 OCR worker 在跑,只是写入链路有问题(WAL bloat / channel 丢消息 / schema rollback)。

**Phase 1 runtime 证明这个假设错了**:
- `ocr_hits=0` 持续 28 分钟 → writer 根本没收到 hits
- 日志里完全没有 `[OcrRunner] hits empty` 或 `AppendOcrHits sent/failed` → Phase 1 RP-3 加的 log 一次都没触发
- 说明 **OCR worker 的 `run_worker_loop` 根本没有进入处理帧的逻辑**

可能原因 3 个:
1. Worker 线程根本没 spawn(但 `start_worker` 应该返回 true,因为 daemon READY 了)
2. Worker 线程 spawn 了但立即 panic/退出
3. Worker 线程在 `pop_next_worker_frame` 的 wait 循环中,但队列里没有帧(enqueue 失败或没被调用)

## 验收口径

- 所有改动在 master 上
- `cargo build -p cozmio --bin cozmio` 0 errors
- M3 待用户实跑:重启 cozmio.exe + 跑 5 分钟,日志里出现:
  - `[OcrRunner] worker thread started`(启动时一次)
  - `[OcrRunner] worker heartbeat: processed=N queue_len=M`(每 10 秒一次)
  - `[OcrRunner] enqueue called for frame ...`(每秒 ~1 次)
  - 如果 worker 退出:`[OcrRunner] worker thread exiting ...`

## 不属于本计划

- 修复 OCR worker 不工作的根因 → Phase 3
- §1 §3 §4 的验证 → 需用户 chat 测试
- B1 旧工具退役验证 → 需用户 chat 测试
- WAL checkpoint / OCR daemon `ocr_init_ok: false` 问题 → Phase 3

## RP-1 — OCR worker 心跳 log

### 文件
`cozmio/src-tauri/src/screen_memory/capture/ocr_runner.rs`

### 改动位置
`run_worker_loop` 函数(line ~1490)

### 现状

```rust
fn run_worker_loop(
    core: &mut OcrWorkerCore,
    queue: Arc<OcrQueue>,
    status: Arc<Mutex<OcrRunnerStatus>>,
) {
    loop {
        let frame = match pop_next_worker_frame(&queue, &status, &core.writer_tx) {
            Some(frame) => frame,
            None => return,
        };
        // ... 处理 frame
    }
}
```

### 新代码

在 `run_worker_loop` 开头加心跳逻辑:

```rust
fn run_worker_loop(
    core: &mut OcrWorkerCore,
    queue: Arc<OcrQueue>,
    status: Arc<Mutex<OcrRunnerStatus>>,
) {
    log::info!("[OcrRunner] worker thread started");
    let mut processed_count = 0u64;
    let mut last_heartbeat = Instant::now();

    loop {
        // Heartbeat every 10 seconds so Phase 2 can see if the worker is
        // alive but starved (queue empty) vs. dead (thread exited/panicked).
        if last_heartbeat.elapsed() >= Duration::from_secs(10) {
            let queue_len = queue.state.lock().unwrap().pending.len();
            log::info!(
                "[OcrRunner] worker heartbeat: processed={} queue_len={}",
                processed_count,
                queue_len
            );
            last_heartbeat = Instant::now();
        }

        let frame = match pop_next_worker_frame(&queue, &status, &core.writer_tx) {
            Some(frame) => frame,
            None => {
                log::info!(
                    "[OcrRunner] worker thread exiting (shutdown requested or queue closed), processed={} frames total",
                    processed_count
                );
                return;
            }
        };

        processed_count += 1;

        // ── Change detection: skip OCR if screen content hasn't changed ──
        // ... 现有逻辑完全不动
    }
}
```

### 测试

无新增单测(心跳 log 不是行为契约)。

### 验证

用户重启后,日志应出现:
```
[OcrRunner] worker thread started
[OcrRunner] worker heartbeat: processed=0 queue_len=0  (10 秒后)
[OcrRunner] worker heartbeat: processed=0 queue_len=0  (20 秒后)
...
```

如果 `processed` 一直是 0 → worker 在跑但队列空
如果没有 heartbeat → worker 没启动或已退出

## RP-2 — enqueue 调用 log

### 文件
`cozmio/src-tauri/src/screen_memory/capture/ocr_runner.rs`

### 改动位置
`enqueue` 方法(line ~975)

### 现状

```rust
pub fn enqueue(&mut self, mut frame: FrameFact) {
    if !self.is_available() {
        frame.ocr_status = "failed".to_string();
        let _ = self.writer_tx.send(WriteRequest::AppendFrames(vec![frame]));
        if let Ok(mut status) = self.status.lock() {
            status.failed += 1;
            status.last_error = Some("ocr backend unavailable at enqueue".to_string());
        }
        return;
    }
    // ... 入队逻辑
}
```

### 新代码

在 `enqueue` 开头加 debug log:

```rust
pub fn enqueue(&mut self, mut frame: FrameFact) {
    log::debug!("[OcrRunner] enqueue called for frame {}", frame.frame_id);

    if !self.is_available() {
        log::warn!(
            "[OcrRunner] enqueue rejected for frame {}: OCR backend unavailable (python_path={:?} script_path={:?})",
            frame.frame_id,
            self.python_path,
            self.script_path
        );
        frame.ocr_status = "failed".to_string();
        let _ = self.writer_tx.send(WriteRequest::AppendFrames(vec![frame]));
        if let Ok(mut status) = self.status.lock() {
            status.failed += 1;
            status.last_error = Some("ocr backend unavailable at enqueue".to_string());
        }
        return;
    }

    // ... 现有入队逻辑完全不动
}
```

在入队成功后(line ~1040 附近,`self.queue.wake.notify_one()` 之后)加:

```rust
                state.pending.push_back(frame);
                let len = state.pending.len();
                self.queue.wake.notify_one();
                log::debug!(
                    "[OcrRunner] frame {} enqueued, queue_len={}",
                    frame.frame_id,  // 注意:frame 已经 move 进 pending,这里用不了
                    len
                );
                len
```

**修正**:frame 已经 move 了,不能再用。改成:

```rust
                let frame_id_for_log = frame.frame_id.clone();
                state.pending.push_back(frame);
                let len = state.pending.len();
                self.queue.wake.notify_one();
                log::debug!(
                    "[OcrRunner] frame {} enqueued, queue_len={}",
                    frame_id_for_log,
                    len
                );
                len
```

### 测试

无新增单测。

### 验证

用户重启后,日志应每秒出现 ~1 次:
```
[OcrRunner] enqueue called for frame 01KS...
[OcrRunner] frame 01KS... enqueued, queue_len=1
```

如果没有 enqueue log → supervisor.tick() 没调用 enqueue
如果有 enqueue 但 queue_len 一直是 0 → 帧被立即消费(worker 在跑)
如果 queue_len 持续增长 → worker 不消费

## RP-3 — supervisor tick 调用 enqueue 的 log

### 文件
`cozmio/src-tauri/src/screen_memory/capture/supervisor.rs`

### 改动位置
`tick` 方法(line ~160)

### 现状

```rust
pub fn tick(&mut self) -> Option<FrameFact> {
    let mut frame = self.recorder.tick()?;
    // ... WIRE-05 逻辑
    // 1. Forward to writer
    let _ = self.writer_tx.send(WriteRequest::AppendFrames(vec![frame.clone()]));
    // 2. Feed segment builder
    let (process_name, window_title) = self.latest_window_meta();
    self.segment_builder.feed_frame(&frame, process_name.as_deref(), window_title.as_deref());
    // 3. Enqueue for OCR
    self.ocr_runner.enqueue(frame.clone());
    // ...
}
```

### 新代码

在 `self.ocr_runner.enqueue(frame.clone());` 前加:

```rust
    // 3. Enqueue for OCR (non-blocking).
    log::trace!("[CaptureSupervisor] tick: about to enqueue frame {} for OCR", frame.frame_id);
    self.ocr_runner.enqueue(frame.clone());
```

**注意**:用 `log::trace!` 而不是 `debug`,因为这是每秒一次的高频 log。只在需要时开启 trace 级别。

### 测试

无新增单测。

### 验证

用户重启后,如果开启 trace 级别日志(`RUST_LOG=trace`),应每秒看到:
```
[CaptureSupervisor] tick: about to enqueue frame 01KS... for OCR
```

## RP-4 — 飞轮三件套

### 文件
- `verification/last_result.json`
- `feature_list.json`
- `claude-progress.txt`(如果存在)

### 改动

#### 4.1 `verification/last_result.json`

```json
{
  "eval_name": "phase2_ocr_worker_diagnostics_2026-05-28",
  "generated_at": "2026-05-28T<当前时间>+08:00",
  "status": "pass_static_runtime_pending",
  "scope": "RP-1..RP-3 of plan 2026-05-28-phase2-ocr-worker-heartbeat-and-diagnostics-plan.md",
  "summary": "3 RPs static-complete on master. RP-1: run_worker_loop 开头加 worker thread started log + 10 秒心跳 log(processed count + queue_len)+ 退出时 exiting log。RP-2: enqueue 开头加 debug log(每次调用 + rejected 原因)+ 入队成功后 debug log(frame_id + queue_len)。RP-3: supervisor.rs tick 方法在 enqueue 前加 trace log。cargo build -p cozmio --bin cozmio: 0 errors. M3 待用户实跑:重启 cozmio.exe + 跑 5 分钟,检查 cozmio.log 是否出现 4 类新 log。",
  "rp_summary": {
    "rp_1_worker_heartbeat": "PASS — run_worker_loop 开头加 log::info worker thread started + processed_count/last_heartbeat 变量 + loop 内每 10 秒 heartbeat log + pop_next_worker_frame 返回 None 时 exiting log。",
    "rp_2_enqueue_log": "PASS — enqueue 开头加 log::debug enqueue called + is_available() false 分支加 log::warn rejected + 入队成功后(push_back + notify_one 之后)加 log::debug enqueued(需 clone frame_id 因为 frame 已 move)。",
    "rp_3_supervisor_tick_log": "PASS — supervisor.rs tick 方法在 self.ocr_runner.enqueue 前加 log::trace about to enqueue。"
  },
  "static_scans": [
    {"path": "cargo build -p cozmio --bin cozmio", "status": "PASS"}
  ],
  "files_touched": [
    "cozmio/src-tauri/src/screen_memory/capture/ocr_runner.rs (RP-1 + RP-2)",
    "cozmio/src-tauri/src/screen_memory/capture/supervisor.rs (RP-3)",
    "verification/last_result.json (RP-4)",
    "feature_list.json (RP-4)"
  ],
  "m3_runtime_pending": {
    "instructions": "用户重启 cozmio.exe + 跑 5 分钟,检查 cozmio.log 是否出现以下 4 类新 log",
    "expected_log_evidence": [
      "[OcrRunner] worker thread started (启动时一次)",
      "[OcrRunner] worker heartbeat: processed=N queue_len=M (每 10 秒一次)",
      "[OcrRunner] enqueue called for frame ... (每秒 ~1 次,debug 级别)",
      "[OcrRunner] frame ... enqueued, queue_len=N (每秒 ~1 次,debug 级别)",
      "[CaptureSupervisor] tick: about to enqueue frame ... (每秒 ~1 次,trace 级别,需 RUST_LOG=trace)",
      "如果 worker 退出:[OcrRunner] worker thread exiting ..."
    ],
    "phase3_decision_table": {
      "case_1": "有 worker started + 有 heartbeat + processed=0 + queue_len=0 → worker 在跑但队列空 → 检查 enqueue log",
      "case_2": "有 worker started + 无 heartbeat → worker 启动后立即退出/panic → 检查 panic backtrace",
      "case_3": "无 worker started → start_worker() 返回 false 或线程 spawn 失败 → 检查 is_available() 返回值",
      "case_4": "有 enqueue called + 无 enqueued → enqueue 内部 rejected → 看 rejected log 原因",
      "case_5": "有 enqueued + queue_len 持续增长 + processed=0 → worker 不消费 → 检查 pop_next_worker_frame 是否卡住",
      "case_6": "有 enqueued + queue_len=0 + processed>0 → worker 正常工作 → 回到 Phase 1 的 WAL bloat / channel 丢消息假设"
    }
  },
  "next_session_handoff": "Phase 2 完成 = 用户实跑后,日志里出现上面 expected_log_evidence 的至少 3 条(worker started + heartbeat + enqueue called)。拿到数据后按 phase3_decision_table 精确定位 Phase 3 修哪一层。"
}
```

#### 4.2 `feature_list.json`

在 `features` 数组开头加:

```json
{
  "id": "PHASE2-OCR-WORKER-DIAGNOSTICS-2026-05-28",
  "title": "Phase 2 — OCR Worker Heartbeat & Diagnostics (造反馈,不修产品)",
  "type": "diagnostics + reliable_feedback_loop",
  "status": "pass_static_runtime_pending",
  "verification_script": "cargo build -p cozmio --bin cozmio",
  "last_verification": {
    "status": "pass_static_runtime_pending",
    "timestamp": "2026-05-28",
    "summary": "3 RPs static-complete on master. RP-1: run_worker_loop 加 worker thread started log + 10 秒心跳(processed count + queue_len)+ exiting log。RP-2: enqueue 加 debug log(called + rejected + enqueued)。RP-3: supervisor tick 加 trace log。cargo build 0 errors。M3 runtime pending:用户重启 + 跑 5 分钟,检查 cozmio.log 4 类新 log。Phase 3 根据 log 数据按决策表精确定位修哪一层。"
  },
  "notes": "Plan: docs/superpowers/plans/2026-05-28-phase2-ocr-worker-heartbeat-and-diagnostics-plan.md. Upstream: docs/superpowers/specs/2026-05-28-phase1-runtime-report.md(Phase 1 发现 ocr_hits=0 持续 28 分钟,OCR worker 几乎不工作)。Phase 2 不修产品,只造反馈。修复留 Phase 3。"
}
```

同时更新 `current_task_id`:

```json
{
  "current_task_id": "PHASE2-OCR-WORKER-DIAGNOSTICS-2026-05-28",
  ...
}
```

## 验证总表

| RP | 文件 | 改动类型 | M1 | M2 | M3 |
|---|---|---|---|---|---|
| 1 | ocr_runner.rs | 加 log | commit on master | 已 spawn(无变化) | 用户实跑,cozmio.log 出现 worker started + heartbeat |
| 2 | ocr_runner.rs | 加 log | commit on master | 已 spawn(无变化) | 用户实跑,cozmio.log 出现 enqueue called + enqueued |
| 3 | supervisor.rs | 加 log | commit on master | 已 spawn(无变化) | 用户实跑 + RUST_LOG=trace,cozmio.log 出现 tick about to enqueue |
| 4 | verification/ + feature_list.json | 飞轮 | commit on master | N/A | N/A |

## 飞轮 commits 规划

1. **commit A**(RP-1 + RP-2):`feat(diagnostics): OCR worker heartbeat + enqueue debug log`
   - ocr_runner.rs 单文件,两处改动(run_worker_loop + enqueue)
2. **commit B**(RP-3):`feat(diagnostics): supervisor tick trace log before OCR enqueue`
   - supervisor.rs 单文件
3. **commit C**(RP-4):`chore: phase2 verification artefacts and progress`
   - verification/last_result.json + feature_list.json

## 风险 / 假设

- **假设 1**:log::debug 和 log::trace 在 cozmio.log 里可见。已确认 Phase 1 的 log::info 可见,debug/trace 取决于 RUST_LOG 环境变量或 log 初始化配置。
- **风险 1**:RP-2 的 enqueue log 是 debug 级别,每秒 ~1 次,5 分钟 ~300 条。如果 RUST_LOG=debug,日志会膨胀。但这是诊断阶段,可接受。Phase 3 修完后可以删除或改成 trace。
- **风险 2**:RP-1 的 heartbeat 每 10 秒一次,24 小时 ~8640 条,每条 ~100 字节 ~864 KB/天。可接受。

## 文件清单

新建:无

修改:
- `cozmio/src-tauri/src/screen_memory/capture/ocr_runner.rs`
- `cozmio/src-tauri/src/screen_memory/capture/supervisor.rs`
- `verification/last_result.json`
- `feature_list.json`

## 维护历史

| 日期 | 改动 | 作者 |
|---|---|---|
| 2026-05-28 | 初版 plan,3 RP 全部 decision-complete,等待执行 | 主 agent |
