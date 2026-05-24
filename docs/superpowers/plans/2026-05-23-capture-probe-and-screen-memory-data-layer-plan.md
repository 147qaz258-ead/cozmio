# 屏幕记忆数据层验证 — Capture Probe 锁定计划

Date: 2026-05-23
Status: Locked (Tier 2)
Type: Bugfix + Test infrastructure
Owner: 接手者（不是计划作者）
Time budget: 2-3 hours wall clock

---

## 0. 这个文档是什么

把"屏幕记忆数据采集层是否真的活了"这件事打到一个 **decision-complete 可执行规格**。本计划锁完后唯一的出路是执行 + 验证。

执行者用 `subagent-driven-development` skill 派子 agent；每个 RP 完成时用 `verification-before-completion` skill 验证。

---

## 1. 主线问题（不要忘）

> Cozmio 屏幕记忆 spec §0 铁律："写入时丢失的内容，未来任何检索都无法恢复"。
> 当前现状：5 维探针 90 秒跑出 **overall: FAIL**。
> 这一轮要做的：**让 capture-probe 的 5 个维度全 PASS**，证明 spec §0 铁律在现实中真的成立。

**不许扩范围**。不要碰 recall agent / bench / curator / 前端 / OCR 准确率。本轮只动数据层 + capture-probe 自身 + 把"原始数据完整性"锁进可重复测试。

---

## 2. 必读文件（按顺序）

1. `d:\C_Projects\Agent\cozmio\AGENTS.md` — 项目铁律 + **语义边界原则**
2. `d:\C_Projects\Agent\cozmio\docs\superpowers\specs\2026-05-21-screen-memory-design.md` §0, §3.2-3.3, §6.1（采集层 spec、30s 心跳、OCR 失败必须不阻塞主流程）
3. `d:\C_Projects\Agent\cozmio\.agents\skills\recall-agent-bench\SKILL.md` — bench 是后端唯一指定测试，**capture-probe 是它的同级 sibling**（专门测数据层）
4. `d:\C_Projects\Agent\cozmio\probe_first_run.json` — 上一次跑出来的真实 FAIL 报告，作为本计划的 baseline 证据
5. `d:\C_Projects\Agent\cozmio\cozmio\src-tauri\src\bin\capture_probe.rs` — 你要改的探针代码
6. `d:\C_Projects\Agent\cozmio\cozmio\src-tauri\src\screen_memory\capture\video_recorder.rs` — ffmpeg 子进程管理，graceful kill 在这里改
7. `d:\C_Projects\Agent\cozmio\cozmio\src-tauri\src\screen_memory\capture\supervisor.rs` — supervisor.flush_on_shutdown，要扩到也优雅关 ffmpeg

---

## 3. Flywheel Bootstrap

flywheel 状态完整：
- `claude-progress.txt` 50KB
- `feature_list.json` ✓
- `verification/last_result.json` ✓
- 不需要 bootstrap

---

## 4. Current Truth（基于真实证据，不是猜的）

### 4.1 capture-probe 第一次跑（90 秒，2026-05-23 16:26 UTC）

来自 `probe_first_run.json`（这是 ground truth，本计划基于此）：

| Verdict | 状态 | note |
|---|---|---|
| frames_growing | PASS | 80 帧（floor 45） |
| segments_writing | PASS | 1 个新段 |
| window_events_writing | **FAIL** | 0 行 — `window_meta_linker not running OR fact_stream is silent` |
| ocr_progress | **WARN** | 80 帧全 pending — OCR daemon 还在加载模型 |
| mp4_decodable | **FAIL** | 没有新 mp4 写出（全是 .mp4.tmp） |

absolute counts：frames=9676, segments=42, window_events=413（之前累积）, ocr_text=0（spec §3.3 要求非 0）

### 4.2 已经修过、不要再动的

来自 git diff（同一会话 supervisor 重写 + ffmpeg fix + ocr daemon 改造）：
- `supervisor.rs`：CaptureSupervisor 4 子系统全部接好（VideoRecorder + SegmentBuilder + OcrRunner + WindowMetaLinker），cargo test 29 passed
- `video_recorder.rs`：`-f mp4 -movflags frag_keyframe+empty_moov+default_base_moof` 加好了，`rotate_segment` 改成等自然退出
- `ocr_runner.rs`：改造成长驻 Python daemon，`paddleocr` 3.5.0 + `enable_mkldnn=False` 的 OneDNN 兼容方案
- `scripts/paddle_ocr_daemon.py`：新建，handshake = stdout 第一行 "READY"
- `bin/capture_probe.rs`：刚跑出 FAIL 那份代码

**不要重写以上模块**。只在 RP 列出的具体行号 / 函数做最小改动。

### 4.3 fact_stream 在 capture-probe 下是 SKIP 还是 FAIL？

事实：`fact_stream` 是 desktop app 的窗口元数据采集器（用 Windows API 抓前台窗口），**capture-probe 没启动它**。所以 capture-probe 跑时 fact_stream JSONL 不会有新 snapshot，window_meta_linker 自然导不出新 window_events。

这意味着当前 FAIL 是**测试问题**（测了不该测的），不是产品 bug。RP-2 把它降级成 SKIP。

---

## 5. RP 列表

| RP | 名称 | 文件 | 估时 | 依赖 |
|---|---|---|---|---|
| RP-1 | capture-probe 关闭时优雅 kill ffmpeg + 等 mp4 finalize | `bin/capture_probe.rs` + `screen_memory/capture/supervisor.rs` + `video_recorder.rs` | 1h | 无 |
| RP-2 | capture-probe 加 fact_stream 子模式 + window_events SKIP 阈值 | `bin/capture_probe.rs` | 30min | 无 |
| RP-3 | capture-probe 等 OCR daemon "READY" + 推进至少 1 帧 done | `bin/capture_probe.rs` + `screen_memory/capture/supervisor.rs` 测试 | 1h | 无 |
| RP-4 | capture-probe 锁进 SKILL + handoff 文档收尾 | `.agents/skills/recall-agent-bench/SKILL.md` + `docs/superpowers/handoffs/2026-05-23-screen-memory-end-to-end-handoff.md` | 30min | RP-1/2/3 完成 |

---

## RP-1: graceful ffmpeg shutdown + mp4 finalize

### 目标

让 capture-probe 在 N 秒采集结束时**优雅退出 ffmpeg**，让它写完 moov atom，使得 `mp4_decodable` 维度从 FAIL 变 PASS。

### Current Truth

- `supervisor.flush_on_shutdown()` 当前只调 `segment_builder.flush()`（见 `supervisor.rs` line 158-162）
- ffmpeg 还在跑（`-t 300` 给的是 5 分钟时长），probe 跑 90 秒，supervisor thread join 后**ffmpeg 子进程被 OS 回收**（孤儿进程被强杀），mp4 写一半没 finalize
- `frag_keyframe` 已经让 mp4 部分可播 — 但 **必须有一个完整段**才能让 ffprobe 不报错
- `video_recorder::rotate_segment` 已改成"等自然退出 + 5min 超时兜底"，但 capture-probe 不会触发 rotate（90s < 300s）

### Implementation Shape

#### Step 1: video_recorder 加 graceful_shutdown

`screen_memory/capture/video_recorder.rs`：

```rust
impl VideoRecorder {
    /// Graceful shutdown — send 'q' to ffmpeg's stdin (the universal "stop
    /// recording cleanly" signal in ffmpeg), wait up to 5s for it to flush
    /// the moov atom and exit, then finalize the .mp4.tmp → .mp4 rename.
    /// Falls back to kill if 5s elapses (matches existing rotate_segment
    /// safety net).
    pub fn graceful_shutdown(&mut self) {
        if self.mode != Some(RecordingMode::Mp4) {
            return;
        }
        if let Some(ref mut child) = self.ffmpeg_child {
            // Try to send 'q' to stdin if we have it; otherwise SIGINT-equivalent.
            // On Windows, taskkill /pid <pid> sends WM_CLOSE which ffmpeg handles.
            if let Some(stdin) = child.stdin.as_mut() {
                use std::io::Write;
                let _ = stdin.write_all(b"q\n");
                let _ = stdin.flush();
            }

            // Wait up to 5s for ffmpeg to write moov and exit
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            loop {
                match child.try_wait() {
                    Ok(Some(_)) => break,
                    Ok(None) if std::time::Instant::now() < deadline => {
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                    _ => {
                        // Timeout or error — force kill
                        log::warn!(
                            "[VideoRecorder] graceful_shutdown timeout, force-killing"
                        );
                        let _ = child.kill();
                        let _ = child.wait();
                        break;
                    }
                }
            }
        }
        self.finalize_mp4();
    }
}
```

**关键约束**：
- ffmpeg 必须有 stdin pipe — 当前 `start_mp4_recording` 用 `stdin: Stdio::null()`（默认），需改成 `stdin: Stdio::piped()`
- 改完不影响正常录制（ffmpeg 不读 stdin 除非看到 'q'）

#### Step 2: supervisor.flush_on_shutdown 调 graceful_shutdown

`screen_memory/capture/supervisor.rs`：

```rust
pub fn flush_on_shutdown(&mut self) {
    self.recorder.graceful_shutdown();  // NEW
    self.segment_builder.flush();
}
```

#### Step 3: capture-probe 调 flush_on_shutdown 后多等 3 秒

`bin/capture_probe.rs` 在 supervisor_handle.join() 之后插入：

```rust
let _ = supervisor_handle.join();

// Give the writer thread time to drain the final UpsertSegment that
// flush_on_shutdown emitted, before we count tables.
std::thread::sleep(Duration::from_millis(3000));

writer_stop.store(true, Ordering::Relaxed);
```

(已经有 2 秒 sleep — 改成 3 秒，让 graceful_shutdown 的 5 秒预算 + 写者 1 秒 flush 都跑完。)

### 测试要求

`video_recorder.rs` 加单测：

```rust
#[test]
fn graceful_shutdown_when_no_recording_is_noop() {
    let tmp = tempfile::tempdir().unwrap();
    let mut r = VideoRecorder::new(tmp.path().join("videos"));
    // mode is None — graceful_shutdown should not panic
    r.graceful_shutdown();
}
```

不加 e2e 测试（要真 ffmpeg 跑、要真桌面图像，不属于 cargo test 范围）。e2e 验证由 RP-4 的 capture-probe 跑。

### Key Path Tracing

```
capture_probe.run_capture_probe(secs=90)
  → spawn supervisor_thread (90s)
  → spawn writer_thread
  → tokio::sleep(90)
  → supervisor_stop.store(true)
  → supervisor_thread.join()
    └─ supervisor 退出循环 → flush_on_shutdown()
       └─ recorder.graceful_shutdown()       ← NEW
          ├─ stdin << 'q'
          ├─ wait ≤5s for moov flush
          └─ finalize_mp4 (rename .mp4.tmp → .mp4)
       └─ segment_builder.flush()
  → sleep 3s (writer drains)
  → writer_stop.store(true) → writer_thread.join()
  → 探针 sample_new_mp4 → ffprobe → mp4_decodable=PASS
```

### 完成标志

- `cargo build --bin cozmio` 通过
- `cargo test screen_memory::capture::video_recorder` 通过（含新单测）
- `cargo run --release --bin cozmio-eval -- capture-probe --secs 90` 输出 `mp4_decodable: PASS`，note 含 ffprobe 出的 codec 名（h264）

### 自我审查（A-F）

- A. 改动数量：3 个文件（video_recorder + supervisor + capture_probe），每个文件改动 < 30 行
- B. 决策已锁：graceful_shutdown 用 stdin 'q' + 5s 超时 + force kill 兜底
- C. 不破坏现有：rotate_segment 路径不变；现有 supervisor 测试不变
- D. 不引入语义字段
- E. 测试覆盖：单测 + RP-4 capture-probe e2e
- F. 用户体验：90 秒 probe 真出完整 mp4，下次 ffprobe 解码成功

---

## RP-2: window_events 在 headless 模式下应当 SKIP

### 目标

capture-probe 不启动 fact_stream（它是 desktop-only 的窗口监控器），所以 window_meta_linker 没数据可导。当前 verdict FAIL 是误报，应改为 SKIP 或者在 probe 里**也启动一个最小的 fact_stream sampler**让管道完整。

### 决策（已锁）

**选项 A：把 window_events_writing 在 headless 模式下改成 SKIP**

不在 capture-probe 启 fact_stream。理由：
- fact_stream 用 Windows GetForegroundWindow API，跟 capture-probe 的 "headless test" 定位冲突
- spec §3.4 已经说 window_meta 是采集层独立子工程，由 desktop app 负责采、probe 只负责验消费

实现：当前代码已有 `if secs < 30 { SKIP }` 分支（line 491-496），把条件改成总是 SKIP（不论 secs 多长），note 说明 "headless probe doesn't run fact_stream sampler"。

### Implementation Shape

`bin/capture_probe.rs::compute_verdicts`：

```rust
let window_events_writing = if delta.window_events >= 1 {
    Verdict {
        status: "PASS",
        note: format!("{} new window events", delta.window_events),
    }
} else {
    // capture-probe doesn't start the fact_stream sampler (which is a
    // desktop-app-only Windows-API foreground-window watcher). Without
    // fact_stream snapshots, window_meta_linker has nothing to import,
    // so 0 here is expected, not a regression. The wiring proof for
    // window_meta_linker lives in supervisor.rs unit tests.
    Verdict {
        status: "SKIP",
        note: format!(
            "headless probe doesn't run fact_stream sampler (got {} delta)",
            delta.window_events
        ),
    }
};
```

### 测试要求

不加测试。RP-4 的 capture-probe 重跑会验证：window_events_writing = SKIP。

### 完成标志

- `cargo run --release --bin cozmio-eval -- capture-probe --secs 60` 输出 `window_events_writing: SKIP`
- 不再因为 fact_stream 没跑而被算 FAIL

### 自我审查（A-F）

- A. 改动数量：1 个文件，~10 行
- B. 决策已锁：选 A（SKIP），不在 probe 里启 fact_stream
- C. 不破坏现有：所有其它 verdict 路径不变
- D. 不引入语义字段
- E. 测试由 RP-4 的 e2e 跑覆盖
- F. probe 报告不再误报这一条

---

## RP-3: capture-probe 等 OCR daemon 启动 + 至少 1 帧 done

### 目标

OCR daemon 第一次启动需要加载 PaddleOCR 模型（~30-60s）。当前 capture-probe 跑 90 秒，daemon 加载完时帧已经攒了 80 个 pending，probe 退出前 daemon 才刚开始处理。要么：

- (A) probe 主动等 daemon "READY" 再开始计时
- (B) probe 跑完后再多等 60 秒让 daemon 处理完积压
- (C) 提示 daemon 已经预热（独立预热进程）

**决策已锁：(B)**。理由：
- (A) 把 daemon 启动时间塞进 probe 时长，让人难以知道"采集 60s 实际跑了多久"
- (C) 引入新进程，违反"一条命令"原则
- (B) 最简单：probe 阶段照常采集 N 秒；之后进入 drain 阶段最多再等 60 秒，让 OCR 处理完，再算 verdict

### Implementation Shape

`bin/capture_probe.rs`：

```rust
// 1. 在 spawn supervisor 时，预先启动 OCR daemon。改 supervisor.rs::start
//    暴露一个 prewarm_ocr 方法，capture-probe 在 supervisor.start() 之后
//    立刻调一次，让 daemon 在 capture 开始前就在加载。
//    (改动需要 supervisor.rs 加一个 pub fn prewarm_ocr(&mut self) 调
//     ocr_runner.ensure_daemon())

// 2. 探针主流程改为：
//    A. supervisor.start() + supervisor.prewarm_ocr()
//    B. 等最多 60 秒看 ocr_runner.is_available() && daemon spawned
//    C. tokio::sleep(secs)  ← 真正的采集窗口
//    D. supervisor_stop + flush_on_shutdown
//    E. drain phase: 最多再 60 秒，每 5 秒查一次 frames_done 是否
//       >= delta.frames_pending 的某个 floor（比如 50%）
//    F. 算 verdict

// 3. report 加新字段：
//    pub struct ProbeReport {
//        ...
//        ocr_warmup_secs: f64,        // daemon 加载耗时
//        capture_secs: f64,           // 真正采集时长（应 ≈ secs_requested）
//        ocr_drain_secs: f64,         // drain 阶段耗时
//        secs_actual: f64,            // 总耗时
//    }
```

#### supervisor.rs 改动

```rust
impl CaptureSupervisor {
    /// Force-spawn the OCR daemon NOW (before tick loop starts), so its
    /// model load cost (~30-60s) doesn't get charged to the capture
    /// window. Returns immediately; the daemon is async on its own thread.
    pub fn prewarm_ocr(&mut self) -> bool {
        // OcrRunner::ensure_daemon is private; expose a passthrough.
        self.ocr_runner.ensure_daemon().is_ok()
    }
}
```

注意：`ocr_runner.rs` 的 `ensure_daemon` 当前是 private。RP-3 子 agent 必须把它改成 `pub(crate)` 或者在 OcrRunner 上加一个 pub `prewarm()` 方法转调。

### Verdict 阈值调整

`compute_verdicts::ocr_progress`：

```rust
// PASS  if frames_done >= 1 OR ocr_text >= 1
// WARN  if all pending are still pending after drain (daemon never finished loading)
// FAIL  if frames_failed > 0 AND frames_done == 0 (daemon broke)
// SKIP  if delta.frames == 0 (no frames captured)
```

跟当前差不多，但 note 要明确区分"daemon never spawned" / "daemon loading slow" / "daemon crashed"。

### 测试要求

加单测：

```rust
#[test]
fn prewarm_ocr_returns_false_when_paddle_not_installed() {
    // Construct supervisor with OcrRunner that has no python found.
    // Just verify prewarm doesn't panic and returns bool.
}
```

### Key Path Tracing

```
run_capture_probe(secs=90)
  → spawn supervisor (idle)
  → supervisor.start()
  → supervisor.prewarm_ocr()              ← NEW: kick off daemon load
  → wait_for_daemon_ready_or_timeout(60s) ← NEW: poll until daemon["READY"] or 60s
  → tokio::sleep(secs)                    ← real capture window
  → supervisor_stop, supervisor.join()
    └─ flush_on_shutdown (graceful_shutdown ffmpeg, finalize segment)
  → drain_loop_max_60s:                   ← NEW
      while ocr_pending_count > 0 AND elapsed < 60s:
          sleep 5s; re-query frames table
  → 算 verdict
```

### 完成标志

- `cargo run --release --bin cozmio-eval -- capture-probe --secs 60` 在 90-180 秒内完成
- `ocr_progress: PASS` 且 note 含 `delta.frames_done >= 1`
- 报告中 `ocr_warmup_secs > 0` 且 `< 90`（不会无限等）

### 自我审查（A-F）

- A. 改动数量：3 个文件（capture_probe + supervisor + ocr_runner expose），加起来 < 100 行
- B. 决策已锁：选 (B)，capture 阶段独立 + drain 阶段最多 60 秒
- C. 不破坏现有：ocr_runner 公开 API 只新增 `prewarm()`，旧 API 不动
- D. 不引入语义字段
- E. 测试覆盖：prewarm 单测 + RP-4 e2e
- F. 报告里能区分"daemon 没装"/"daemon 慢"/"daemon 坏"

---

## RP-4: 锁定 capture-probe 进 SKILL + handoff 文档

### 目标

把 capture-probe 列为 cozmio 数据层的**唯一指定测试**，跟 bench 同级。下次任何人修数据采集层（fact_stream / screen_memory / OCR），必须报告 capture-probe + bench 两个结果才算完成。

### Implementation Shape

#### Step 1: 跑一次完整的 capture-probe 收基线

```powershell
cd D:\C_Projects\Agent\cozmio\cozmio\src-tauri
cargo run --release --bin cozmio-eval -- capture-probe --secs 90 --out d:\C_Projects\Agent\cozmio\verification\probes\capture_probe_baseline.json
```

期望：所有 5 维 PASS（除了 window_events_writing = SKIP）。把 baseline 提交到 git。

#### Step 2: 更新 `.agents/skills/recall-agent-bench/SKILL.md`

在第 5 节"触发条件"里**加一行**：

```markdown
任何后端改动都要跑：

- 改 `recall_agent/**`
- 改 `screen_memory/**`           ← 加注：必须额外跑 capture-probe
- 改 `fact_stream/**`
- 改 `agent_query_api/**`
- 改 `memory_curator/**`
...
```

在第 11 节 "Quick reference" 里加：

```powershell
# 数据层验证（跟 bench 同级，但只测采集，不测 agent 行为）
cargo run --release --bin cozmio-eval -- capture-probe --secs 90 --out probe.json
```

在第 12 节"锁定声明"补：

```
报告必须含两段：
1. Bench result (RP-级别 - agent 行为)
2. Capture-probe result (数据层完整性) — 改了 screen_memory/fact_stream/OCR 时必填
```

#### Step 3: 收尾 handoff 文档

`docs/superpowers/handoffs/2026-05-23-screen-memory-end-to-end-handoff.md` 已经写完一半，本计划完成后需要：

a. Task 3 的 Python SQL 探针**整段删除**，替换成：
   ```
   cargo run --release --bin cozmio-eval -- capture-probe --secs 90 --out report.json
   ```
b. Task 4 的"FAIL 分诊表"按 capture-probe 的 5 维重写一次：

| 哪个维度 FAIL | 看哪 |
|---|---|
| frames_growing | cozmio.log 找 ffmpeg 启动错或 Screenshot capture 错 |
| segments_writing | cozmio.log 找 segment_builder 任何 error |
| ocr_progress | 让 OCR daemon 在前台跑：`& "D:\app\Anaconda\python.exe" cozmio\scripts\paddle_ocr_daemon.py` 看是否 READY |
| mp4_decodable | 看 graceful_shutdown 日志是否触发；videos/<date>/ 看 .mp4 vs .mp4.tmp 比例 |
| window_events_writing | 应该是 SKIP（headless 模式）；如果是 FAIL 说明阈值改 reverted |

#### Step 4: 写 verification/last_result.json

新增一段 capture-probe 部分：

```json
{
  "capture_probe": {
    "baseline_run": "verification/probes/capture_probe_baseline.json",
    "verdicts_at_baseline": {
      "frames_growing": "PASS",
      "segments_writing": "PASS",
      "window_events_writing": "SKIP",
      "ocr_progress": "PASS",
      "mp4_decodable": "PASS"
    },
    "owner": "屏幕记忆数据层（screen_memory + fact_stream + OCR daemon）",
    "command": "cargo run --release --bin cozmio-eval -- capture-probe --secs 90"
  }
}
```

### 完成标志

- `verification/probes/capture_probe_baseline.json` 存在且 overall = PASS
- `recall-agent-bench/SKILL.md` 里 capture-probe 已被列为同级测试
- `2026-05-23-screen-memory-end-to-end-handoff.md` Task 3-4 改写完
- `verification/last_result.json` 新增 capture_probe 段

### 自我审查（A-F）

- A. 改动数量：3 个 markdown + 1 个 json
- B. 决策已锁：把 capture-probe 锁进 SKILL，跟 bench 同级
- C. 不破坏现有：bench 不动；recall-agent-bench SKILL 只增不删
- D. 没动代码
- E. baseline 跑一次就是测试
- F. 用户以后跑一条命令就知道数据层活没活

---

## 6. 落地顺序

```
RP-1 ─┐
RP-2 ─┤── 都可并行（不同决策点，不冲突）
RP-3 ─┘
        └── RP-4（依赖 RP-1/2/3 的 capture-probe 全 PASS）
```

执行者可以并行派 RP-1/RP-2/RP-3 三个子 agent；RP-4 单独串行做。

---

## 7. Risk → Detection 映射

| 风险 | 何时暴露 | Detection 在哪 |
|---|---|---|
| graceful_shutdown 死锁 | probe 永远不退出 | 5s 超时已在 RP-1 实现里写死 |
| ffmpeg 不响应 'q' | mp4_decodable 仍 FAIL + 日志看到 "graceful_shutdown timeout" | RP-4 baseline 跑一次会暴露 |
| prewarm_ocr 启动失败但被吞 | ocr_progress 仍 WARN | RP-3 已要求报告里 `ocr_warmup_secs` 字段 |
| RP-2 SKIP 改成不合理（永远 SKIP 屏蔽真问题）| window_events 在 desktop app 跑时也 SKIP | bench 仍然测 desktop 模式下 fact_stream，所以掩盖不了 |
| RP-3 drain 阶段无限等 | probe 不退出 | drain 60s 上限已在实现写死 |
| RP-4 SKILL 改动跟用户期望冲突 | 用户读 SKILL 报告"我希望 only bench" | 等用户审 RP-4 commit |

---

## 8. 口子词扫描清单

执行者完成所有 RP 后跑：

```powershell
# AGENTS.md 禁词
$forbidden = @('importance', 'is_oscillating', 'is_focused', 'just_arrived',
               'last_switch_direction', 'stuck', 'task_stage', 'user_intent',
               'workspace_hint', 'urgency')
foreach ($w in $forbidden) {
    $hits = git diff --name-only HEAD~..HEAD | ForEach-Object {
        Select-String -Path $_ -Pattern $w -SimpleMatch -ErrorAction SilentlyContinue
    }
    if ($hits) { throw "FORBIDDEN WORD '$w' in your diff" }
}

# scope 出格保护
git diff --name-only HEAD~..HEAD | ForEach-Object {
    if ($_ -match 'recall_agent/|memory_curator/|chat_commands\.rs|components/Chat\.js|src-tauri/src/bin/bench\.rs') {
        throw "OUT OF SCOPE: $_"
    }
}
```

---

## 9. 自我审查（计划层面 A-F）

- A. **每个 RP 可独立交付**：✅ RP-1/2/3 物理上不同函数；RP-4 是文档+baseline，必然最后
- B. **没给执行者留决策熵**：每个 RP 都点了具体 file:line + 决策已锁 + 阈值给死
- C. **不强制并行**：RP-1/2/3 可以并行，但 RP-4 必须串行（要前 3 个完成才能跑 baseline）
- D. **不改 spec 既有概念**：spec §0/3.2/3.3/6.1 都被尊重；只动测试代码 + skill
- E. **挂得上 flywheel**：RP-4 直接更新 `verification/last_result.json` + skill；下个 session 接班可读
- F. **用户验证整体闭环**：RP-4 完成后用户跑一条命令 `cargo run --release --bin cozmio-eval -- capture-probe --secs 90`，5 维全 PASS（除 window_events SKIP）就是"屏幕记忆数据层活了"的证据

---

## 10. Done Criteria（全部满足才算完）

- [ ] RP-1：cargo build + capture-probe 出 mp4_decodable: PASS
- [ ] RP-2：capture-probe 出 window_events_writing: SKIP（不再 FAIL）
- [ ] RP-3：capture-probe 出 ocr_progress: PASS（at least 1 frame done）
- [ ] RP-4：`verification/probes/capture_probe_baseline.json` 提交到 git，overall = PASS
- [ ] RP-4：`recall-agent-bench/SKILL.md` 含 capture-probe 触发条件 + Quick reference
- [ ] RP-4：`2026-05-23-screen-memory-end-to-end-handoff.md` Task 3-4 改写完
- [ ] RP-4：`verification/last_result.json` 新增 capture_probe 段
- [ ] §8 口子词扫描通过
- [ ] git status 干净（只有计划列出的文件改动）

---

## 11. Out of Scope（明确不做的事）

- 不改 OCR 准确率（PaddleOCR 默认 PP-OCRv5 + 中英文）
- 不改 bench 测试结构（bench 8 维不动）
- 不改 recall agent / curator / chat 前端
- 不补 fact_stream sampler（headless 测试不需要）
- 不改 ScreenMemoryWriter / FactStreamWriter 任何 SQL schema
- 不打包 PaddleOCR 模型到二进制（部署是独立 spec）
- 不优化 capture-probe 性能（90 秒已经够用）
- 不加 url_visits 维度（spec 里 URL 来源还没接，0 行是预期）

---

## 12. Glossary

- **capture-probe**：`cargo run --bin cozmio-eval -- capture-probe`，跑 90 秒 headless 屏幕采集 + 出 5 维 PASS/WARN/FAIL 报告
- **bench**：`cargo run --bin cozmio-eval -- bench`，跑 6 个 case 测 agent 行为，8 维报告
- **graceful_shutdown**：让 ffmpeg 写完 moov atom 再退出，对应 frag_keyframe + stdin 'q' 的标准 ffmpeg 关闭仪式
- **prewarm_ocr**：让 PaddleOCR Python daemon 提前加载模型，避免 30-60s 的初始化挤进采集时间
- **drain phase**：probe 主采集结束后多等最多 60 秒让 OCR 处理积压
- **数据层 / 采集层**：spec §3 定义的 4 子工程（video_recorder + ocr_runner + segment_builder + window_meta_linker）
- **headless 测试**：不开 Tauri webview / 不启动 desktop app，纯 CLI binary 跑 supervisor

---

## 13. Tier 锁定

本计划是 Tier 2（锁定计划）。理由：
- 多文件改动 (RP-1/3 各动 ≥3 文件)
- 跨进程时序（ffmpeg + Python daemon + supervisor 线程的优雅关闭）
- schema/protocol 改动（report 字段新增 ocr_warmup_secs / drain_secs）
- 桌面 UI 行为（无 — 这是 headless）
- 执行 trace 闭环：必填，RP-4 提交 baseline 报告

不允许跳过任何 RP。任何 RP 不通过 Done Criteria，整体计划不算完成。

---

## 14. 衔接

本计划锁定后：

- 执行者用 `subagent-driven-development` skill 派 RP-1 / RP-2 / RP-3 三个子 agent **并行**
- 每个 RP 完工时用 `verification-before-completion` skill 跑 §10 的对应 Done Criteria
- 三个 RP 全过后，**串行**做 RP-4（必须等前三个的 capture-probe 都 PASS 才能写 baseline）
- RP-4 完成后更新 `claude-progress.txt`：把这条移到 completed
- git commit + push（commit message 含 "capture-probe baseline" 和 "skill update"）
