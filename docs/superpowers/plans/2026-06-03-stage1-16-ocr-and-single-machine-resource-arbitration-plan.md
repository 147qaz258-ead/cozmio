# Stage 1 Plan 16: OCR GPU Runtime And Single-Machine Resource Arbitration

## Status

- State: `decision_complete_ready_for_execution`
- Date: 2026-06-03
- Scope: Cozmio desktop runtime resource scheduling for OCR, Ollama model calls, warmup, world compression, and Recall responsiveness.
- Input evidence:
  - User-visible symptom: chat panel waits without final reply while Task Manager shows high CPU/memory and NVIDIA RTX 3060 unused.
  - Runtime command line: two `paddle_ocr_daemon.py` processes are running with `--backend-id paddle_cpu_safe --device cpu --enable-mkldnn false --det-limit-side-len 960`.
  - Runtime GPU evidence: `nvidia-smi` shows RTX 3060 at 0%, no Ollama model loaded; `ollama ps` empty.
  - Runtime OCR evidence: `cozmio.log` shows `predict_ms` around 76s to 108s and `queue_len=60`.
  - Code evidence: `cozmio/src-tauri/Cargo.toml` defaults to CPU OCR and only flips to GPU under `ocr_gpu`.
  - Code evidence: `memory_runtime/scheduler.rs::call_model_for_gold` acquires the model slot before retry/backoff and holds the permit across retry sleep.

## Product Principle

Do not disable OCR. OCR is the visual input layer of the world. The fix is resource arbitration and backend selection, not removing the visual layer.

This plan treats resources as physical facts:

- device selected
- process count
- queue length
- frame age
- model slot holder
- request source
- wait duration
- retry/backoff state
- OCR timing

The plan must not introduce semantic labels about what the user is doing.

## Current Truth

### OCR Runtime

- File: `cozmio/src-tauri/src/screen_memory/capture/ocr_runner.rs`
- Current backend configs:
  - `OcrBackendConfig::cpu_safe()` uses `backend_id=paddle_cpu_safe`, `device=cpu`, `enable_mkldnn=false`, `det_limit_side_len=960`.
  - `OcrBackendConfig::gpu()` uses `backend_id=paddle_gpu_736`, `device=gpu:0`, `det_limit_side_len=736`.
- Current backend candidate selection uses `#[cfg(feature = "ocr_gpu")]` to choose GPU. Default build does not select GPU.
- Current queue policy:
  - `OCR_QUEUE_CAPACITY=120`
  - skip threshold is 50%, so queue reports `queue_len=60`
  - when queue is above threshold, new frames are skipped while old pending frames stay pending.
- Current optimized parts still exist:
  - long-running PaddleOCR daemon
  - one JSON request per OCR frame
  - dHash exact duplicate skip
  - queue cap and skip counters

### Model Runtime

- File: `cozmio/src-tauri/src/model_call_coordinator.rs`
- Current classes:
  - `recall_agent`: Critical, `allow_wait=true`
  - `world_compression`: Low, `allow_wait=true`
  - `world_compression_finalize`: Low, `allow_wait=true`
  - `warmup`: Low, `allow_wait=true`
  - `memory_curator`: Low, `allow_wait=false`
- File: `cozmio/src-tauri/src/recall_agent/provider.rs`
  - Recall `/api/chat` goes through `model_call_coordinator`.
  - It uses stream=true, `num_predict=32768`, `num_ctx=8192`.
- File: `cozmio/src-tauri/src/recall_agent/session.rs`
  - warmup goes through coordinator.
  - warmup currently calls the normal chat provider path.
- File: `cozmio/src-tauri/src/memory_runtime/scheduler.rs`
  - `call_model_for_gold` goes through coordinator, then holds the permit while retrying and sleeping on 502/busy responses.

### Dirty Tree Warning

The current worktree contains many user/agent changes, including Stage 15 tool registry and write tool changes. Execution must not revert unrelated files.

## Success Picture

1. On a machine with RTX 3060 and usable PaddleOCR GPU runtime, Cozmio selects GPU OCR by default or records a concrete GPU probe failure before falling back.
2. Only one live OCR daemon belongs to the current Cozmio process. Orphaned stale daemons are detected with evidence.
3. OCR backlog represents current world state. It must not spend minutes processing old frames while newer frames are skipped.
4. User-visible Recall requests are not blocked by background world compression retry sleep, warmup, or memory jobs.
5. Runtime logs make resource arbitration auditable without guessing.
6. Verification proves improvement on the same product path: OCR produces fresh hits, GPU is used, Recall returns, and background compression does not hold the model slot during backoff.

## Acceptance Evidence

### Static Evidence

- Command:
  ```powershell
  cd D:\C_Projects\Agent\cozmio\cozmio
  cargo check -p cozmio --lib
  cargo check -p cozmio --bin cozmio
  ```
- Expected: both exit 0.

- Command:
  ```powershell
  cd D:\C_Projects\Agent\cozmio
  powershell -NoProfile -ExecutionPolicy Bypass -File verification/scan_stage1_no_field_protocols.ps1
  ```
- Expected: exit 0.

### New Verification Scripts

The implementation must add these scripts:

```text
verification/stage1/verify_ocr_gpu_backend_selection.ps1
verification/stage1/verify_ocr_single_daemon_and_fresh_queue.ps1
verification/stage1/verify_model_slot_retry_backoff_release.ps1
verification/stage1/verify_single_machine_resource_arbitration.ps1
```

Each script must write a JSON result file under:

```text
verification/stage1/runtime_resource/
```

### Runtime Evidence

After restarting `cozmio.exe`, the following evidence must be collected:

- `cozmio.log` contains:
  - `[OcrRunner] selected OCR backend ... device=gpu:0`
  - or `[OcrRunner] gpu_probe_failed ...` followed by concrete failure text and fallback device.
- `nvidia-smi` during OCR shows a Python or PaddleOCR process using the NVIDIA GPU, unless the script records a concrete GPU probe failure.
- `Get-CimInstance Win32_Process` shows at most one current Cozmio-owned `paddle_ocr_daemon.py`.
- `cozmio.log` OCR heartbeat shows queue length does not stay at 60 across a full verification window.
- OCR result timing excludes daemon cold start and records steady-state `predict_ms`. It must be far below the observed 76s-108s failure range on the same machine.
- A chat question through Recall produces a trace with:
  - `RunStart`
  - at least one provider/model chunk or `ModelStepEnd`
  - `FinalAnswer` or explicit provider error
  - no indefinite "only SessionStart/UserMessage/ContextBudgetSnapshot" trace.
- During a forced or fixture 502/busy world-compression response:
  - model slot is released before retry sleep
  - a later Critical `recall_agent` request can acquire the model slot.

## RP-1: Runtime Resource Probe First

**Current Truth**

- There is no single report that says: OCR selected device, OCR daemon count, Ollama loaded model, model slot holder, OCR queue length, and recent OCR latency.
- Existing evidence is scattered across `cozmio.log`, `nvidia-smi`, `ollama ps`, process list, and trace JSONL.

**Implementation Shape**

Add a mechanical resource probe module or command that records:

```text
created_at
cozmio_pid
ocr_daemon_processes[]
ocr_selected_backend
ocr_selected_device
ocr_compiled_with_cuda
ocr_gpu_probe_status
ocr_queue_length
ocr_recent_predict_ms[]
ollama_ps_raw
nvidia_smi_raw
model_slot_snapshot
```

Allowed output path:

```text
verification/stage1/runtime_resource/latest.json
```

Do not infer semantic state such as task, focus, intent, or user activity.

**Key Path Tracing**

```text
cozmio runtime + external process facts
  -> resource probe command/script
  -> verification/stage1/runtime_resource/latest.json
  -> Stage 16 verification scripts
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Probe hides the actual command line | JSON lacks `command_line` for OCR daemon process |
| Probe invents semantic diagnosis | Gate-0 scan or manual check finds semantic fields |
| Probe only works when app is closed | Script run with app open fails |

**Acceptance Evidence**

- `verify_single_machine_resource_arbitration.ps1` writes `latest.json`.
- `latest.json` contains raw command lines for OCR daemons.
- `latest.json` contains raw `ollama ps` and `nvidia-smi` text or parsed rows plus raw text.

## RP-2: Runtime GPU OCR Selection

**Current Truth**

- GPU OCR code exists but is gated by `ocr_gpu`.
- Default release path selects CPU-safe backend even when `verification/ocr_runtime/venv-gpu` exists.
- The running daemon proves this default selected CPU.

**Implementation Shape**

Replace feature-only production selection with runtime policy:

```text
COZMIO_OCR_DEVICE=auto | gpu | cpu
default: auto
```

Policy:

1. `auto` tries GPU candidate first when the GPU Python runtime exists.
2. GPU candidate must run daemon `--probe --json --probe-init` with `device=gpu:0`.
3. If probe succeeds, select `paddle_gpu_736`.
4. If probe fails, log and store concrete failure, then try CPU-safe fallback.
5. `cpu` explicitly selects CPU-safe.
6. `gpu` explicitly selects GPU and fails closed if GPU probe fails.

This is a physical backend policy. It must not classify user activity or OCR content.

**Key Path Tracing**

```text
OcrRunner::new
  -> find_ocr_backend_candidate
  -> build candidates according to COZMIO_OCR_DEVICE
  -> probe gpu candidate
  -> select backend
  -> daemon spawn args
  -> cozmio.log backend line
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| GPU runtime exists but CPU still selected silently | `verify_ocr_gpu_backend_selection.ps1` fails |
| GPU probe failure text is lost | report lacks `gpu_probe_status.reason` |
| Release still depends on `ocr_gpu` feature | script inspects Cargo feature/default path and fails if auto path cannot request GPU |

**Acceptance Evidence**

- `verify_ocr_gpu_backend_selection.ps1` passes on this machine by observing `device=gpu:0`, or records a concrete GPU probe failure that can be reproduced.
- `cozmio.log` includes selected backend and selected device.
- The old comment that says CPU is default so Ollama owns GPU is removed or rewritten to match runtime auto policy.

## RP-3: OCR Daemon Singleton And Orphan Detection

**Current Truth**

- Runtime evidence showed two `paddle_ocr_daemon.py` processes.
- `OcrRunner::start_worker` prevents two worker threads inside one runner, but does not prove there is only one daemon process across app restarts or stale processes.

**Implementation Shape**

Add an OCR daemon ownership record under app data:

```text
<data_dir>/ocr-runtime/daemon_owner.json
```

Contents:

```text
cozmio_pid
daemon_pid
backend_id
device
started_at
command_line_hash
```

On spawn:

1. Read existing owner file.
2. If existing daemon pid is alive and owned by current `cozmio_pid`, reuse or report it.
3. If existing daemon pid is alive but parent/current owner is not alive, mark it orphaned and terminate only that orphaned daemon command line matching `paddle_ocr_daemon.py`.
4. If another live Cozmio process owns it, fail with diagnostic instead of spawning a second daemon.

**Key Path Tracing**

```text
ensure_daemon
  -> read daemon_owner.json
  -> process liveness check
  -> spawn or reject duplicate
  -> write daemon_owner.json
  -> verification process list
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Current valid OCR daemon is killed | verification checks `cozmio_pid` before cleanup |
| Duplicate daemon still appears | process list count > 1 fails |
| Owner file becomes stale | restart verification checks owner pid and daemon pid |

**Acceptance Evidence**

- `verify_ocr_single_daemon_and_fresh_queue.ps1` proves at most one current Cozmio-owned daemon.
- If a stale daemon fixture is created, script proves it is marked orphaned and removed with command-line evidence.

## RP-4: Fresh-Frame OCR Queue Policy

**Current Truth**

- Current queue policy keeps old pending frames and skips newer frames once queue reaches the 60-frame threshold.
- For a world model, stale OCR is worse than no OCR for that frame, because it makes the agent inspect old screen facts.

**Implementation Shape**

Change queue policy from "keep old pending jobs, skip new frames" to "keep latest world evidence":

```text
if queue is below threshold:
  push frame
if queue reaches threshold:
  drop older pending frames until only a small latest window remains
  enqueue latest frame
  record dropped_stale_pending count
```

The latest window must be a mechanical constant and must only represent freshness, not content importance.

Do not filter by OCR text, window title, app name, or user activity.

**Key Path Tracing**

```text
capture frame
  -> OcrRunner::enqueue
  -> queue freshness policy
  -> daemon processes newest available frame
  -> writer stores OCR hits with fresh frame_id/timestamp
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Queue stays pinned at 60 | heartbeat fails fresh queue script |
| Old frames processed after newer skipped frames | script compares frame timestamps |
| Dropped count hides data loss | status includes `dropped_stale_pending` |

**Acceptance Evidence**

- `verify_ocr_single_daemon_and_fresh_queue.ps1` simulates slow OCR or reads runtime heartbeat and proves:
  - queue does not remain at 60
  - processed frame timestamps move forward
  - dropped stale count is visible

## RP-5: Model Slot Permit Must Not Be Held During Backoff

**Current Truth**

- `memory_runtime/scheduler.rs::call_model_for_gold` acquires model slot before the retry loop.
- On 502/busy it sleeps 60/120/180 seconds while holding `_permit`.
- That can block Critical Recall even though the background job is only waiting.

**Implementation Shape**

Move model slot acquisition inside each request attempt:

```text
for attempt in attempts:
  acquire permit
  send one model request
  release permit immediately after response/error
  if retry needed:
    write retry/backoff record
    sleep without permit
```

On 502/busy:

- status is `busy_or_502`
- permit is dropped before backoff
- retry record includes `released_slot_before_backoff=true`

**Key Path Tracing**

```text
world_compression job
  -> attempt N acquire model slot
  -> HTTP 502/busy
  -> release model slot
  -> write retry record
  -> backoff sleep without model slot
  -> Critical recall_agent can acquire slot
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Permit still held during sleep | fixture test queues recall during backoff and fails if blocked |
| Retry record lacks evidence | `verify_model_slot_retry_backoff_release.ps1` fails |
| Background job floods retries | retry records show attempts without slot-hold |

**Acceptance Evidence**

- `verify_model_slot_retry_backoff_release.ps1` uses a fixture or mock endpoint that returns 502, then proves Critical Recall can acquire model slot during backoff.
- `cozmio.log` contains `[world_compression] released model slot before backoff`.

## RP-6: Warmup Must Use A Warmup-Specific Request Profile

**Current Truth**

- Warmup is routed through the coordinator.
- Warmup currently calls the normal provider path that is configured for full chat loops.
- Normal Recall path uses `num_predict=32768`, which is not a warmup-specific physical load probe.

**Implementation Shape**

Warmup remains enabled, but it must use a request profile whose physical purpose is model load verification:

```text
source=warmup
stream=true
no tools
small output budget
no multi-round loop budget
record wait_ms/run_ms/model/endpoint
release slot after the request
```

Warmup must not call the normal Recall tool-loop profile.

**Key Path Tracing**

```text
main.rs startup
  -> warmup_ollama
  -> coordinator source=warmup
  -> warmup-specific request profile
  -> warmup run record
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Warmup still uses full Recall profile | test inspects request options |
| Warmup blocks user chat | runtime script queues Recall while warmup exists |
| Warmup failure is silent | warmup run record missing |

**Acceptance Evidence**

- Unit test proves warmup options are not equal to Recall full-loop options.
- Runtime report includes warmup wait/run timing and source.

## RP-7: Local Model Call Source Audit

**Current Truth**

- Several files call `/api/chat`, `/api/generate`, or OpenAI-compatible endpoints.
- Some local calls go through coordinator; some cloud calls intentionally do not.
- There is no single verification proving every local Ollama call source is classified.

**Implementation Shape**

Add a static scan script:

```text
verification/stage1/verify_local_model_call_sources.ps1
```

Rules:

1. Any local Ollama `/api/chat` or `/api/generate` call must have adjacent coordinator acquire or be explicitly documented as non-local/cloud-only.
2. Any source label must appear in `classify_request_source`.
3. Background sources must not be Critical.
4. Background retry sleeps must not hold a model permit.

**Key Path Tracing**

```text
source scan
  -> local model call sites
  -> coordinator usage
  -> source classification
  -> report
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| New direct Ollama caller bypasses queue | scan fails |
| Unknown source defaults to Medium and queues unexpectedly | scan fails |
| Cloud path falsely flagged | allowlist requires file+line+reason |

**Acceptance Evidence**

- `verify_local_model_call_sources.ps1` passes and is included in `verify_single_machine_resource_arbitration.ps1`.

## RP-8: UI And Log Visibility For Resource State

**Current Truth**

- User currently has to open Task Manager and inspect logs manually.
- Cozmio UI does not clearly state OCR backend/device/queue or model slot holder.

**Implementation Shape**

Expose mechanical status only:

```text
OCR: backend_id, device, queue_len, last_predict_ms, daemon_pid
Model: active_source, queued_sources, last_busy_reason
Compression: current_job_id, status, backoff_until
```

No semantic interpretation of user activity.

UI can show a small diagnostic panel or status tooltip. It must not hide the raw status behind prose.

**Key Path Tracing**

```text
resource status snapshot
  -> Tauri command/event
  -> UI diagnostic surface
  -> user can see CPU/GPU/queue/model-source state
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| UI says online while OCR is CPU-stalled | status includes device and queue |
| UI exposes semantic labels | Gate-0 scan |
| UI stale after restart | M3 report checks fresh timestamp |

**Acceptance Evidence**

- Runtime screenshot or log proves UI/status command reports selected OCR device and queue length.
- `verification/stage1/runtime_resource/latest.json` and UI values agree.

## RP-9: Full Runtime Verification Gate

**Implementation Shape**

Create a combined script:

```text
verification/stage1/verify_single_machine_resource_arbitration.ps1
```

It must run:

```text
verify_ocr_gpu_backend_selection.ps1
verify_ocr_single_daemon_and_fresh_queue.ps1
verify_model_slot_retry_backoff_release.ps1
verify_local_model_call_sources.ps1
```

Then it must write:

```text
verification/stage1/runtime_resource/report.json
verification/stage1/runtime_resource/report.md
```

Required report dimensions:

```text
ocr_backend_selection
ocr_daemon_singleton
ocr_queue_freshness
model_slot_backoff_release
warmup_profile
local_model_call_source_audit
recall_user_path
```

**Acceptance Evidence**

- `verify_single_machine_resource_arbitration.ps1` exits 0 only if all required dimensions pass.
- The report includes a failure section with exact process/log/file evidence when a dimension fails.

## Out Of Scope

- Do not redesign OCR recognition models.
- Do not remove OCR.
- Do not remove world compression.
- Do not change memory semantics.
- Do not introduce semantic routing labels.
- Do not solve long-term skill generation in this plan.

## Required Final Verification Command Set

```powershell
cd D:\C_Projects\Agent\cozmio\cozmio
cargo check -p cozmio --lib
cargo check -p cozmio --bin cozmio

cd D:\C_Projects\Agent\cozmio
powershell -NoProfile -ExecutionPolicy Bypass -File verification/scan_stage1_no_field_protocols.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_local_model_call_sources.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_ocr_gpu_backend_selection.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_ocr_single_daemon_and_fresh_queue.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_model_slot_retry_backoff_release.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_single_machine_resource_arbitration.ps1
```

## M1 / M2 / M3 Requirements

- M1: implementation commit exists on the working branch/master path requested by the project owner.
- M2:
  - OCR runtime policy is used by default runtime path, not only a disabled feature.
  - model slot retry release is used by `world_compression`.
  - warmup-specific request profile is used by startup warmup.
- M3:
  - Fresh `cozmio.log` lines prove OCR selected backend/device.
  - Fresh process report proves daemon singleton.
  - Fresh OCR timing report proves the 76s-108s failure is gone or explains a concrete GPU probe failure.
  - Fresh Recall trace proves user-visible chat does not stop at only `SessionStart/UserMessage/ContextBudgetSnapshot`.

## A-F Self Audit

- A. Spec input: this plan is based on the observed runtime incident and Stage 1 resource scheduling principles; no semantic memory redesign is included.
- B. Current Truth: every current-state claim above is tied to inspected code or runtime evidence.
- C. Data flow: each RP traces input to output.
- D. Risk mapping: each known failure mode has a detection path.
- E. Open-ended language: implementation decisions are locked; fallback paths require concrete evidence.
- F. Verification: every success path has commands, logs, process evidence, or report files.

