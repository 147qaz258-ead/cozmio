# OCR Runtime Acceleration Locked Plan

Date: 2026-05-24
Status: Implementation in progress; execution ledger below is source-of-truth for this slice
Type: Bugfix + performance infrastructure
Scope: `screen_memory` OCR runtime only; no recall-agent prompt/model behavior changes

---

## Execution Ledger — 2026-05-24 Evening

This section anchors the current implementation work to the RP list below. Do not treat the OCR runtime slice as complete unless the relevant RP is marked `DONE`.

| RP | Status | Evidence |
|---|---|---|
| RP-1 Benchmark harness | DONE | `scripts/ocr_benchmark.py`; `verification/ocr_runtime/bench_current_cpu.json`; `verification/ocr_runtime/bench_cpu_matrix.json`; `verification/ocr_runtime/bench_gpu.json`; `verification/ocr_runtime/bench_gpu_736.json` |
| RP-2 Runtime capability probe | DONE | `scripts/paddle_ocr_daemon.py --probe --json --backend-id paddle_gpu_736 --device gpu:0 --det-limit-side-len 736` reports `compiled_with_cuda=true`, `cuda_device_count=1`, `ocr_init_ok=true`; Rust backend discovery now uses daemon probe rather than bare import |
| RP-3 GPU isolated env | DONE_WITH_CAVEAT | `verification/ocr_runtime/venv-gpu/Scripts/python.exe` is Python 3.12.13 with `paddlepaddle-gpu 3.2.2` and `paddleocr 3.5.0`; `gpu_python_path.txt` points to it; `paddle_gpu_736` benchmark passes latency gate. Caveat: `scripts/setup_ocr_gpu_env.ps1 -VerifyOnly` still uses a fragile `paddle.utils.run_check()` verification path and must be switched to daemon probe once Windows mapped-file lock releases. |
| RP-4 CPU optimized matrix | DONE_FAIL | `verification/ocr_runtime/bench_cpu_matrix.json` records all CPU candidates failing at `import_paddleocr` in base Anaconda, rooted in broken base PaddleOCR/Paddle DLL environment. This is evidence to avoid base Anaconda for runtime selection, not evidence to delete PaddleOCR. |
| RP-5 Remove supervisor blocking | DONE | `capture_probe_ocr_runtime_after_encoding_fix.json`: 90s capture wrote 89 frames and 1 segment while OCR ran in background; MP4 sample decodable. OCR no longer blocks frame capture. |
| RP-6 Remove per-frame MP4 extraction | NOT_STARTED | Current live MP4 path still falls back to temp JPEG/live screenshot for OCR; sidecar image stream is still the next concrete task. |
| RP-7 Capture-probe latency gate | PARTIAL | `capture_probe_ocr_runtime_after_encoding_fix.json` proves OCR progress (`48` done frames, `4415` `ocr_text` rows), but report still lacks structured `ocr_backend` and `ocr_latency` fields. `bench_gpu_736.json` contains the latency evidence for now: `predict_ms.p50=1614.98`, `total_ms.p95=2124.72`. |
| RP-8 Flywheel docs update | IN_PROGRESS | Must update `verification/last_result.json`, `feature_list.json`, and `claude-progress.txt` after final verification. |

Current selected backend:

```text
Selected OCR backend: paddle_gpu_736
Reason: isolated GPU env is reliable enough for daemon init and fixture benchmark; 736 detection side length is the first measured candidate with p95 total latency below 3000ms.
GPU result: PASS on benchmark (`total_ms.p95=2124.72`); PASS on capture-probe progress (`48` done frames, `4415` OCR rows); live 1080p throughput still below 1Hz.
Best CPU result: FAIL in base Anaconda (`import_paddleocr` failure across CPU matrix).
Capture-probe result: PASS for OCR progress, frames, segments, and MP4 decodability; PARTIAL for latency gate because structured latency fields are not in `capture_probe.rs` yet.
Next step: implement RP-6 OCR sidecar image stream and RP-7 structured latency fields, then rerun capture-probe.
```

## 0. Goal

Make Screen Memory OCR usable on this machine and defensible on other machines.

The previous conclusion "replace PaddleOCR" is not accepted as a starting point. The correct problem statement is:

> Cozmio currently runs PaddleOCR through an unoptimized CPU path and blocks the capture supervisor while doing OCR. We must prove whether PaddleOCR can meet the product latency target with GPU and/or optimized CPU before choosing a replacement engine.

Target product latency:

- Preferred: median OCR latency per 1080p frame <= 1.5s
- Acceptable: p95 <= 3.0s for sampled OCR frames
- Hard fail: p50 > 5.0s after GPU and CPU optimization attempts

The target is measured on real screenshots from the user's desktop, not synthetic empty images.

---

## 1. Current Truth

Flywheel context is present:

- `claude-progress.txt`: current focus is OCR Pipeline Performance Investigation; it records PaddleOCR server model at 353s/frame and mobile model at 23-42s/frame on current CPU path.
- `feature_list.json`: `SCREEN-MEMORY-E2E` and `CAPTURE-PROBE` are `partial_pass`; blocker is OCR.
- `verification/last_result.json`: records `compiled` capture-probe partial pass and explicitly says current PaddleOCR CPU path is too slow.
- Working tree is dirty with many unrelated changes; implementation must touch only files named in this plan.

Machine facts gathered on 2026-05-24:

- GPU exists: NVIDIA GeForce RTX 3060 Laptop GPU.
- `nvidia-smi` works; driver version is 591.44.
- Current Python: `D:/app/Anaconda/python.exe`, Python 3.13.5.
- Current Paddle: `paddlepaddle 3.3.1`, `paddle.device.is_compiled_with_cuda() == False`, `cuda_device_count == 0`, `device == cpu`.
- `paddlepaddle-gpu` is not installed.
- CPU exists: Intel i7-10875H, 8 cores / 16 logical processors.
- `tesseract` is not on PATH; do not switch to Tesseract as a shortcut in this plan.

Code facts:

- `scripts/paddle_ocr_daemon.py:35-42` initializes `PaddleOCR(...)` with `enable_mkldnn=False`.
- `scripts/paddle_ocr_daemon.py:68` calls `ocr.predict(input=image_path)` but does not time the call or print device/backend info.
- `ocr_runner.rs:67` `find_paddleocr()` only checks whether `import paddleocr` succeeds; it does not detect GPU, MKLDNN, thread count, device, or installed package class.
- `ocr_runner.rs:246` `process_pending()` drains all queued frames sequentially.
- `supervisor.rs:158-159` calls `self.ocr_runner.process_pending()` inside the 1 Hz capture supervisor tick. A slow OCR frame therefore blocks video frame cataloging, segment building, and window-meta import.
- `ocr_runner.rs:451-519` resolves MP4 frames by spawning `ffmpeg` per frame and falls back to a live screenshot if fragmented MP4 seeking fails. This can add latency and can OCR a different visual moment than the frame metadata claims.

Design-doc drift:

- `docs/superpowers/specs/2026-05-21-screen-memory-design.md` assumed PaddleOCR CPU inference around 200ms/frame.
- Current implementation and environment do not satisfy the assumptions required for that estimate: CPU acceleration is disabled, GPU package is absent, and OCR blocks the supervisor.

External primary-source facts:

- PaddleOCR 3.x exposes runtime knobs including `device`, `enable_hpi`, `enable_mkldnn`, and `cpu_threads` in its official pipeline parameter docs.
- PaddlePaddle publishes separate installation paths/packages for GPU runtime; having an NVIDIA GPU and driver is not enough if installed Paddle is CPU-only.

Sources:

- https://www.paddleocr.ai/latest/en/version3.x/pipeline_usage/OCR.html
- https://www.paddlepaddle.org.cn/documentation/docs/en/install/index_en.html

---

## 2. Non-Negotiable Boundaries

- Do not introduce semantic labels into captured data.
- Do not change `ocr_text` into summaries, topics, importance, tasks, or inferred user intent.
- Do not modify recall-agent prompt behavior in this plan.
- Do not change the five Screen Memory tools except for exposing factual health/latency fields through existing health/probe reporting.
- Do not delete PaddleOCR before GPU and optimized CPU paths are measured.
- Do not install or uninstall packages in base Anaconda during implementation. Use a named isolated env or explicit env path.

---

## 3. Decision

Use a backend-selection architecture with three factual PaddleOCR candidates:

1. `paddle_gpu`: isolated Python env with GPU Paddle, explicit device `gpu:0`.
2. `paddle_cpu_mkldnn`: CPU Paddle with MKLDNN enabled and tuned `cpu_threads`.
3. `paddle_cpu_safe`: current compatibility path with `enable_mkldnn=False`, only as fallback.

The selected backend must be recorded as factual runtime metadata:

- `backend_id`
- `python_path`
- `paddle_version`
- `paddleocr_version`
- `compiled_with_cuda`
- `cuda_device_count`
- `device`
- `enable_mkldnn`
- `cpu_threads`
- `model_names`
- `det_limit_side_len`
- per-frame timings: `image_prepare_ms`, `predict_ms`, `parse_ms`, `total_ms`

These are facts about the runtime, not semantic interpretation.

---

## 4. RP List

| RP | Name | Primary files | Verification |
|---|---|---|---|
| RP-1 | OCR benchmark harness and fixtures | `scripts/ocr_benchmark.py`, `verification/ocr_runtime/` | produces JSON comparing current CPU path |
| RP-2 | Runtime capability probe | `scripts/paddle_ocr_daemon.py`, `ocr_runner.rs` | logs/report show CPU/GPU/MKLDNN/thread facts |
| RP-3 | GPU Paddle isolated env support | `scripts/setup_ocr_gpu_env.ps1`, `ocr_runner.rs` | `compiled_with_cuda=true`, benchmark run |
| RP-4 | CPU optimized backend support | `scripts/paddle_ocr_daemon.py` | MKLDNN/thread matrix benchmark |
| RP-5 | Remove supervisor blocking | `supervisor.rs`, `ocr_runner.rs` | capture rate remains healthy when OCR is slow |
| RP-6 | Remove per-frame MP4 extraction from hot path | `ocr_runner.rs`, optional `video_recorder.rs` | image preparation latency measured separately and reduced |
| RP-7 | Capture-probe latency gate | `capture_probe.rs`, `verification/last_result.json` | ocr p50/p95 included and thresholded |
| RP-8 | Flywheel docs update | `claude-progress.txt`, `feature_list.json`, `verification/last_result.json` | records selected backend and remaining risk |

---

## RP-1: OCR Benchmark Harness And Fixtures

### Goal

Create a repeatable benchmark that separates:

- image preparation time
- PaddleOCR `predict()` time
- result parsing time
- total wall-clock time

### Implementation Shape

Add `scripts/ocr_benchmark.py`.

Inputs:

```powershell
python scripts/ocr_benchmark.py `
  --images verification/ocr_runtime/fixtures `
  --backend paddle_cpu_safe `
  --out verification/ocr_runtime/bench_current_cpu.json
```

Required behavior:

- Accept a directory of `.jpg`/`.png` images.
- Run warmup once, then benchmark each image at least 3 times.
- Emit JSON with per-image and aggregate p50/p95.
- Include runtime metadata listed in section 3.
- If no fixtures exist, capture 10 desktop screenshots into `verification/ocr_runtime/fixtures/` using the existing screenshot mechanism or a small Python/Powershell helper. The screenshots must show real text windows.

Backends for RP-1:

- `paddle_cpu_safe`: current settings, mobile models, `enable_mkldnn=False`.

### Acceptance

- `verification/ocr_runtime/bench_current_cpu.json` exists.
- It includes `predict_ms`, `total_ms`, and runtime metadata.
- The report reproduces the slow baseline without invoking capture-probe.

---

## RP-2: Runtime Capability Probe

### Goal

Stop treating "can import paddleocr" as equivalent to "OCR backend is usable".

### Implementation Shape

In `scripts/paddle_ocr_daemon.py`:

- Add a `--probe` mode that prints JSON and exits.
- Add normal startup diagnostics to stderr before `READY`.
- Report:
  - Python executable and version
  - Paddle version
  - PaddleOCR version
  - `paddle.device.is_compiled_with_cuda()`
  - CUDA device count
  - selected device
  - MKLDNN enabled/disabled
  - CPU thread count
  - model names

In `ocr_runner.rs`:

- Replace `probe_python_has_paddleocr()` with `probe_python_ocr_backend()`.
- It must execute `python scripts/paddle_ocr_daemon.py --probe --json`.
- Store the probe result in an `OcrBackendInfo` struct.
- `is_available()` means a backend probe succeeded, not just import success.

### Acceptance

- On current env, probe reports:
  - backend available
  - `compiled_with_cuda=false`
  - `device=cpu`
  - `enable_mkldnn=false` for safe backend
- capture-probe JSON includes OCR backend info.

---

## RP-3: GPU Paddle Isolated Env Support

### Goal

Measure PaddleOCR GPU properly on the RTX 3060 instead of assuming CPU results generalize.

### Implementation Shape

Add `scripts/setup_ocr_gpu_env.ps1`.

Required constraints:

- Create or update an isolated environment named `cozmio-ocr-gpu`.
- Do not mutate base Anaconda.
- Install GPU Paddle according to official PaddlePaddle installation guidance compatible with Windows and the installed driver.
- Install PaddleOCR.
- Write the resolved Python path into `verification/ocr_runtime/gpu_python_path.txt`.

Update `ocr_runner.rs` search order:

1. `COZMIO_OCR_PYTHON`
2. `verification/ocr_runtime/gpu_python_path.txt` if present and probe says GPU works
3. `COZMIO_PADDLE_OCR_PYTHON`
4. current Anaconda path
5. PATH python

Backend acceptance:

- `python -c "import paddle; print(paddle.device.is_compiled_with_cuda())"` returns `True` inside the isolated env.
- Daemon probe reports `cuda_device_count >= 1`.
- `scripts/ocr_benchmark.py --backend paddle_gpu` writes `bench_gpu.json`.

Fallback rule:

- If official GPU install fails due Python 3.13 / CUDA wheel incompatibility, create a second isolated env with the supported Python version required by Paddle's official wheel. Record the exact reason in `verification/ocr_runtime/gpu_install_result.json`.
- Do not hand-edit DLL paths blindly.

---

## RP-4: CPU Optimized Backend Support

### Goal

Give CPU path a fair attempt before declaring it unusable.

### Implementation Shape

In `scripts/paddle_ocr_daemon.py`, add CLI/env-configurable runtime options:

```text
--device cpu
--enable-mkldnn true|false
--cpu-threads N
--enable-hpi true|false
--det-limit-side-len N
--text-recognition-batch-size N
```

Default CPU candidate matrix:

| backend_id | enable_mkldnn | cpu_threads | enable_hpi | det_limit_side_len |
|---|---:|---:|---:|---:|
| cpu_safe | false | unset | false | 960 |
| cpu_mkldnn_8 | true | 8 | false | 960 |
| cpu_mkldnn_12 | true | 12 | false | 960 |
| cpu_mkldnn_16 | true | 16 | false | 960 |
| cpu_hpi_8 | true | 8 | true | 960 |
| cpu_mkldnn_8_736 | true | 8 | false | 736 |

The matrix is executed by `scripts/ocr_benchmark.py --matrix cpu`.

If MKLDNN crashes on Python 3.13, do not disable it globally. Mark that candidate failed with the exception text, then continue other candidates. The compatibility workaround must be backend-specific.

### Acceptance

- `verification/ocr_runtime/bench_cpu_matrix.json` exists.
- At least one optimized CPU candidate is measured.
- If all optimized candidates fail, the report states whether the failure is import/init/predict/runtime crash.

---

## RP-5: Remove Supervisor Blocking

### Goal

OCR latency must not reduce frame capture, segment building, or window metadata import.

### Current Problem

`supervisor.rs:158-159` calls `process_pending()` synchronously inside `tick()`. `process_pending()` drains all pending frames. If one OCR request takes 35 seconds, the supervisor tick blocks for 35 seconds.

### Implementation Shape

Refactor `OcrRunner` into a background worker:

- `OcrRunner::enqueue(frame)` remains non-blocking.
- `OcrRunner::start_worker()` spawns a thread that owns the daemon and drains a bounded queue.
- Queue capacity: 120 frames.
- Overflow policy: drop oldest pending OCR job and mark that frame `ocr_status='failed'` with a factual failure reason in logs only. Do not add semantic DB fields.
- Supervisor `tick()` never calls OCR predict directly.
- Supervisor `flush_on_shutdown()` asks OCR worker to drain for at most 5 seconds, then exits.

Status metrics exposed in health/probe:

- queue length
- total enqueued
- total completed
- total failed
- total dropped_due_queue_full
- last_success_at_ms
- last_error

### Acceptance

- A fake slow OCR backend test proves `tick()` returns in <100ms while OCR worker sleeps.
- capture-probe `frames_growing` passes even when OCR backend is deliberately slow.

---

## RP-6: Remove Per-Frame MP4 Extraction From OCR Hot Path

### Goal

Stop spawning `ffmpeg` per OCR frame during normal capture.

### Current Problem

`ocr_runner.rs:451-519` extracts each frame from MP4 with a new `ffmpeg` process. If fragmented MP4 seeking fails, it captures a live screenshot, which can mismatch the frame timestamp.

### Decision

Add an OCR sidecar image stream:

- Video MP4 remains the archival visual record.
- OCR worker receives a sidecar JPEG path captured at the same supervisor tick.
- Sidecar images live under `screen_memory/ocr_frames/YYYY-MM-DD/<frame_id>.jpg`.
- Sidecar image path is mechanically derived from `frame_id`, so no schema migration is required.
- Keep MP4 extraction only as a fallback for old frames that have no sidecar image.

### Implementation Shape

Add `OcrImageProvider`:

```rust
pub trait OcrImageProvider {
    fn prepare_ocr_image(&self, frame: &FrameFact) -> Result<PathBuf, String>;
}
```

Default provider:

1. If sidecar image exists, use it.
2. Else if storage is `jpeg_sequence`, use existing JPEG frame.
3. Else fall back to MP4 extraction.

In live capture:

- At or near `VideoRecorder::tick_mp4()`, capture a JPEG sidecar for OCR.
- The sidecar capture failure must not fail frame recording.
- Record sidecar prepare latency in benchmark/probe.

### Acceptance

- For new MP4-mode frames, OCR uses sidecar image and does not spawn `ffmpeg`.
- Benchmark reports `image_prepare_ms` separately and shows it below 300ms p95 for sidecar path.

---

## RP-7: Capture-Probe Latency Gate

### Goal

Make capture-probe prove OCR is usable, not merely alive.

### Implementation Shape

Extend `capture_probe.rs` report:

```json
"ocr_backend": {
  "backend_id": "...",
  "device": "gpu:0|cpu",
  "compiled_with_cuda": true,
  "enable_mkldnn": true,
  "cpu_threads": 8
},
"ocr_latency": {
  "frames_completed": 12,
  "p50_total_ms": 850,
  "p95_total_ms": 2100,
  "p50_predict_ms": 700,
  "p95_predict_ms": 1800
}
```

Verdict rules:

- PASS: `frames_done >= 1` and `p95_total_ms <= 3000`
- WARN: `frames_done >= 1` and `3000 < p95_total_ms <= 5000`
- FAIL: `frames_done == 0` while backend available, or `p95_total_ms > 5000`
- SKIP: no backend available

### Acceptance

- `cargo run --release --bin cozmio-eval -- capture-probe --secs 90 --out verification/probes/capture_probe_ocr_runtime.json`
- Report includes backend and latency.
- Overall PASS requires OCR latency gate PASS or SKIP only if no backend is installed.

---

## RP-8: Flywheel Docs Update

### Goal

End the session with a clear product decision based on evidence.

### Implementation Shape

Update:

- `verification/last_result.json`
- `feature_list.json`
- `claude-progress.txt`

Required conclusion format:

```text
Selected OCR backend: <backend_id>
Reason: <latency evidence + install reliability>
GPU result: <PASS/WARN/FAIL/SKIP>
Best CPU result: <PASS/WARN/FAIL>
Capture-probe result: <PASS/WARN/FAIL>
Next step: <one concrete next task>
```

### Acceptance

- Flywheel files do not say "PaddleOCR CPU is fundamentally wrong" unless both GPU and optimized CPU benchmark results support that statement.
- Any replacement recommendation must cite benchmark evidence.

---

## 5. Key Path Tracing

Current broken path:

```text
CaptureSupervisor.tick()
  -> VideoRecorder.tick()
  -> writer AppendFrames
  -> OcrRunner.enqueue(frame)
  -> every 5s: OcrRunner.process_pending()
       -> for every pending frame
          -> resolve image by ffmpeg extraction or live screenshot fallback
          -> ensure PaddleOCR daemon
          -> predict()
          -> wait up to 120s
  -> supervisor tick blocked until OCR queue drains
```

Target path:

```text
CaptureSupervisor.start()
  -> OcrRunner.start_worker(selected_backend)

CaptureSupervisor.tick()
  -> VideoRecorder.tick()
  -> prepare sidecar OCR image best-effort
  -> writer AppendFrames
  -> OcrRunner.enqueue(frame, sidecar_path)
  -> SegmentBuilder.feed_frame()
  -> WindowMetaLinker.import_new() on schedule
  -> return quickly

OcrWorker thread
  -> probe backend facts
  -> ensure daemon
  -> process bounded queue
  -> write done/failed frame status
  -> write OCR hits
  -> record latency facts for probe
```

---

## 6. Risk To Detection

| Risk | Detection |
|---|---|
| GPU install fails because current Python 3.13 has no compatible wheel | `gpu_install_result.json` records exact pip error and supported fallback env |
| CUDA visible to driver but unavailable to Paddle | daemon `--probe` reports `compiled_with_cuda=false` or `cuda_device_count=0` |
| MKLDNN crashes on this Python/Paddle build | CPU matrix marks candidate failed without disabling all CPU optimization |
| OCR worker queue grows unbounded | bounded queue metrics and dropped count in capture-probe |
| OCR sidecar screenshot increases capture overhead | `image_prepare_ms` p95 gate |
| Sidecar image timestamp differs from MP4 frame | sidecar is captured in the same tick and named by `frame_id`; probe samples screenshot + OCR text |
| Optimizing CPU lowers OCR accuracy too far | later OCR accuracy bench; not in this plan unless latency passes |

---

## 7. Verification Commands

Minimum after implementation:

```powershell
cd D:\C_Projects\Agent\cozmio\cozmio\src-tauri
cargo test -p cozmio screen_memory::capture
cargo test -p cozmio screen_memory::storage
cargo run --release --bin cozmio-eval -- capture-probe --secs 90 --out D:\C_Projects\Agent\cozmio\verification\probes\capture_probe_ocr_runtime.json
```

Benchmark commands:

```powershell
cd D:\C_Projects\Agent\cozmio
& D:\app\Anaconda\python.exe scripts\ocr_benchmark.py --backend paddle_cpu_safe --out verification\ocr_runtime\bench_current_cpu.json
& D:\app\Anaconda\python.exe scripts\ocr_benchmark.py --matrix cpu --out verification\ocr_runtime\bench_cpu_matrix.json
powershell -ExecutionPolicy Bypass -File scripts\setup_ocr_gpu_env.ps1
$gpuPython = Get-Content verification\ocr_runtime\gpu_python_path.txt
& $gpuPython scripts\ocr_benchmark.py --backend paddle_gpu --out verification\ocr_runtime\bench_gpu.json
```

---

## 8. Scope Guard

Allowed files:

- `scripts/paddle_ocr_daemon.py`
- `scripts/ocr_benchmark.py`
- `scripts/setup_ocr_gpu_env.ps1`
- `cozmio/src-tauri/src/screen_memory/capture/ocr_runner.rs`
- `cozmio/src-tauri/src/screen_memory/capture/supervisor.rs`
- `cozmio/src-tauri/src/screen_memory/capture/video_recorder.rs` only for OCR sidecar image capture
- `cozmio/src-tauri/src/bin/capture_probe.rs`
- `verification/ocr_runtime/**`
- `verification/probes/**`
- flywheel files

Out of scope:

- recall agent prompts
- memory curator
- web app
- frontend UI
- replacing PaddleOCR with Tesseract or Windows OCR
- adding semantic fields

---

## 9. Self Review

- A. Each RP has a concrete artifact and verification command.
- B. The plan does not assume GPU works; it requires proof.
- C. The plan does not assume CPU is doomed; it measures optimized CPU candidates.
- D. The plan fixes architecture-level blocking, not just package installation.
- E. All persisted OCR data remains factual text/bbox/confidence/frame refs.
- F. The final decision is evidence-gated through benchmark JSON and capture-probe.
