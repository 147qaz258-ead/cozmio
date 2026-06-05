//! OCR runner: processes pending frames via a long-running PaddleOCR helper
//! (`scripts/paddle_ocr_daemon.py`) launched as a child Python process.
//!
//! OCR failure MUST NOT block frame writing — if PaddleOCR is unavailable
//! or a frame fails OCR, it is marked "failed" and the pipeline continues.
//!
//! ### Why a daemon rather than per-frame CLI?
//!
//! PaddleOCR's CLI loads the detection + recognition models on every
//! invocation (~30s on this machine). For 1 fps capture that is unusable.
//! The Rust runner instead spawns the helper script once, keeps stdin/stdout
//! piped, and exchanges one JSON line per frame:
//!
//! ```text
//! Rust  -> Python : {"frame_id":"...","image_path":"..."}
//! Python -> Rust  : {"frame_id":"...","ok":true,"hits":[...]}
//!                |  {"frame_id":"...","ok":false,"error":"..."}
//! ```
//!
//! Models load exactly once. A misbehaving frame produces `ok=false` but
//! does not kill the daemon. If the daemon process dies (crash, host
//! shutdown, between worker requests) the next call to `ensure_daemon`
//! notices via `try_wait` and respawns.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::screen_memory::storage::writer::WriteRequest;
use crate::screen_memory::types::{FrameFact, OcrHitFact};

/// How long to wait for the daemon to print `READY` after spawn.
///
/// First-run cold start is the worst case: paddleocr import + model load
/// + DLL search path + venv I/O on Windows can stack to ~120 s on slow disks.
/// We pick 180 s as the upper bound observed in field logs (audit
/// 2026-05-26: cozmio.log shows the 60 s ceiling tripping every minute on
/// the test machine, with no recovery). 180 s is a hardware-headroom
/// constant, not a semantic threshold — see WIRE-09 / mainline-wiring-fixes
/// design §3.6.
const DAEMON_READY_TIMEOUT: Duration = Duration::from_secs(180);

/// While waiting for `READY`, emit a heartbeat at this cadence so the log
/// captures whether the daemon is still alive but slow vs. silently stuck.
const DAEMON_READY_HEARTBEAT_INTERVAL: Duration = Duration::from_secs(5);

/// How long to wait for the daemon to respond to a single OCR request.
/// Caps tail latency so a stuck daemon never blocks the capture loop.
const DAEMON_RESPONSE_TIMEOUT: Duration = Duration::from_secs(120);

/// How long to wait for `python -c "import paddleocr"` during availability
/// probing. On some machines (Anaconda + PaddleOCR 3.5.0) the bare import
/// takes ~37s when run manually but can exceed 60s in a subprocess due to
/// DLL search path overhead. 120s provides safe headroom.
const PADDLEOCR_IMPORT_PROBE_TIMEOUT: Duration = Duration::from_secs(120);

/// Maximum pending OCR jobs held in memory. At 1 fps this gives roughly two
/// minutes of backlog before old jobs are skipped.
const OCR_QUEUE_CAPACITY: usize = 120;

/// When the pending queue exceeds this fraction of OCR_QUEUE_CAPACITY,
/// older pending frames are dropped to make room for the latest frame.
/// This ensures the OCR backlog represents current world state rather
/// than spending minutes processing stale frames. At 120 capacity,
/// threshold = 60 frames.
///
/// RP-4: Changed from "skip new frames" to "drop stale pending, keep latest".
const OCR_SKIP_THRESHOLD_NUM: usize = 1;
const OCR_SKIP_THRESHOLD_DEN: usize = 2; // 50% of capacity

/// When the freshness policy activates (queue >= threshold), drop older
/// pending frames until only this many remain before enqueueing the new
/// frame. This is a mechanical constant representing "keep the most
/// recent N frames" — not a content-based importance filter.
///
/// At 120 capacity: FRESH_WINDOW = 12. RP-4.
const OCR_FRESH_WINDOW_FRACTION_NUM: usize = 1;
const OCR_FRESH_WINDOW_FRACTION_DEN: usize = 10; // 10% of capacity

const OCR_WORKER_POLL_INTERVAL: Duration = Duration::from_millis(100);
const DAEMON_RESPONSE_POLL_INTERVAL: Duration = Duration::from_millis(100);
const DAEMON_STOP_GRACE: Duration = Duration::from_secs(2);
const DAEMON_ERROR_STOP_GRACE: Duration = Duration::from_millis(500);
const FFMPEG_EXTRACT_TIMEOUT: Duration = Duration::from_secs(10);
const OCR_RUNTIME_DIR_NAME: &str = "ocr-runtime";
const DAEMON_SCRIPT_NAME: &str = "paddle_ocr_daemon.py";

/// Startup grace window during which a "MP4 file not found" resolve error is
/// logged at trace level instead of warn.
///
/// Why: when capture starts in mp4 mode, the frame catalog gets populated on
/// every captured frame (~1 fps), but the first mp4 segment isn't finalized
/// until segment rotation rolls it over (~5 min default). During that
/// window, OCR pulling a frame_id whose owning segment is still being
/// recorded sees "MP4 file not found" and would emit one warn per second.
/// That is noise, not a bug — the segment just hasn't been written yet.
///
/// We pick 60 s because the first segment is by far the worst offender (the
/// .tmp fallback in `resolve_image_path` covers most steady-state cases).
/// After 60 s, any "MP4 file not found" again warns normally so a real
/// missing-file regression is still visible.
const OCR_STARTUP_GRACE: Duration = Duration::from_secs(60);

/// Mind: dHash itself stays — it is a 64-bit perceptual hash, a Bronze §2
/// mechanical derivation of pixel data. What we removed (WIRE-03,
/// mainline-wiring-fixes-design §3.3) is the threshold "≤ 5 bits ≈ same
/// frame" that decided what counts as a duplicate. Strict equality is the
/// only purely mechanical comparison we can apply here; any ε > 0 tolerance
/// is a semantic call and belongs to the model layer.

#[derive(Debug, Clone)]
struct OcrBackendConfig {
    backend_id: String,
    device: String,
    enable_mkldnn: bool,
    cpu_threads: Option<u32>,
    enable_hpi: bool,
    det_limit_side_len: u32,
}

#[derive(Debug, Clone)]
struct OcrBackendCandidate {
    python_path: PathBuf,
    script_path: PathBuf,
    backend_config: OcrBackendConfig,
    source: String,
}

#[derive(Debug)]
struct ProbeOutcome {
    status: Option<ExitStatus>,
    stdout: String,
    stderr: String,
    timed_out: bool,
    spawn_error: Option<String>,
}

impl OcrBackendConfig {
    fn cpu_safe() -> Self {
        Self {
            backend_id: "paddle_cpu_safe".to_string(),
            device: "cpu".to_string(),
            enable_mkldnn: false,
            cpu_threads: None,
            enable_hpi: false,
            det_limit_side_len: 960,
        }
    }

    fn gpu() -> Self {
        Self {
            backend_id: "paddle_gpu_736".to_string(),
            device: "gpu:0".to_string(),
            enable_mkldnn: false,
            cpu_threads: None,
            enable_hpi: false,
            det_limit_side_len: 736,
        }
    }

    fn daemon_args(&self) -> Vec<String> {
        let mut args = vec![
            "--backend-id".to_string(),
            self.backend_id.clone(),
            "--device".to_string(),
            self.device.clone(),
            "--enable-mkldnn".to_string(),
            self.enable_mkldnn.to_string(),
            "--enable-hpi".to_string(),
            self.enable_hpi.to_string(),
            "--det-limit-side-len".to_string(),
            self.det_limit_side_len.to_string(),
        ];
        if let Some(cpu_threads) = self.cpu_threads {
            args.push("--cpu-threads".to_string());
            args.push(cpu_threads.to_string());
        }
        args
    }
}

impl Default for OcrBackendConfig {
    fn default() -> Self {
        Self::cpu_safe()
    }
}

/// Runtime OCR device policy read from `COZMIO_OCR_DEVICE`.
///
/// - `auto` (default): try GPU candidate first when the GPU Python runtime
///   exists, fall back to CPU-safe on probe failure.
/// - `gpu`: explicitly select GPU; fail closed if GPU probe fails.
/// - `cpu`: explicitly select CPU-safe.
///
/// RP-2: replaces the compile-time `#[cfg(feature = "ocr_gpu")]` gate with
/// a runtime policy so release builds can use GPU OCR without rebuilding.
fn ocr_device_policy() -> &'static str {
    match std::env::var("COZMIO_OCR_DEVICE")
        .unwrap_or_else(|_| "auto".to_string())
        .to_lowercase()
        .as_str()
    {
        "gpu" => "gpu",
        "cpu" => "cpu",
        _ => "auto",
    }
}

fn repo_root_from_manifest() -> Option<PathBuf> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    Some(manifest_dir.parent()?.parent()?.to_path_buf())
}

fn runtime_python_path(runtime_dir: &Path) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let root_python = runtime_dir.join("python.exe");
        if root_python.exists() {
            return Some(root_python);
        }
        let venv_python = runtime_dir.join("Scripts").join("python.exe");
        return venv_python.exists().then_some(venv_python);
    }
    #[cfg(not(windows))]
    {
        let root_python = runtime_dir.join("python");
        if root_python.exists() {
            return Some(root_python);
        }
        let venv_python = runtime_dir.join("bin").join("python");
        venv_python.exists().then_some(venv_python)
    }
}

fn runtime_daemon_script_path(runtime_dir: &Path) -> Option<PathBuf> {
    let script = runtime_dir.join(DAEMON_SCRIPT_NAME);
    script.exists().then_some(script)
}

fn push_runtime_candidate(
    candidates: &mut Vec<OcrBackendCandidate>,
    runtime_dir: PathBuf,
    source: &str,
    backend_config: OcrBackendConfig,
) {
    let Some(python_path) = runtime_python_path(&runtime_dir) else {
        log::debug!(
            "[OcrRunner] OCR runtime candidate {source} ignored: python missing under {}",
            runtime_dir.display()
        );
        return;
    };
    let Some(script_path) = runtime_daemon_script_path(&runtime_dir) else {
        log::debug!(
            "[OcrRunner] OCR runtime candidate {source} ignored: {} missing under {}",
            DAEMON_SCRIPT_NAME,
            runtime_dir.display()
        );
        return;
    };

    candidates.push(OcrBackendCandidate {
        python_path,
        script_path,
        backend_config,
        source: source.to_string(),
    });
}

fn default_app_data_ocr_runtime_dir() -> Option<PathBuf> {
    Some(
        dirs::data_local_dir()?
            .join("cozmio")
            .join(OCR_RUNTIME_DIR_NAME),
    )
}

fn infer_near_exe_ocr_runtime_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let Ok(exe) = std::env::current_exe() else {
        return dirs;
    };
    let Some(exe_dir) = exe.parent() else {
        return dirs;
    };

    dirs.push(exe_dir.join(OCR_RUNTIME_DIR_NAME));
    dirs.push(exe_dir.join("resources").join(OCR_RUNTIME_DIR_NAME));
    dirs.push(exe_dir.join("_up_").join(OCR_RUNTIME_DIR_NAME));
    dirs
}

fn read_gpu_python_path_file() -> Option<PathBuf> {
    let path = repo_root_from_manifest()?
        .join("verification")
        .join("ocr_runtime")
        .join("gpu_python_path.txt");
    let raw = std::fs::read_to_string(path).ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(PathBuf::from(trimmed))
    }
}

fn default_uv_gpu_python_path() -> Option<PathBuf> {
    let python = repo_root_from_manifest()?
        .join("verification")
        .join("ocr_runtime")
        .join("venv-gpu")
        .join("Scripts")
        .join("python.exe");
    python.exists().then_some(python)
}

fn dev_daemon_script_path() -> Option<PathBuf> {
    let script = repo_root_from_manifest()?
        .join("scripts")
        .join(DAEMON_SCRIPT_NAME);
    script.exists().then_some(script)
}

/// Locate the Python interpreter that can host `paddle_ocr_daemon.py`.
///
/// The name is historical: it predates the CLI→daemon migration and now
/// returns "the Python interpreter to spawn the daemon with", not the
/// PaddleOCR CLI binary. The signature (`Option<PathBuf>`) is preserved
/// because it's the availability gate observed by `OcrRunner::is_available`.
///
/// Product search order:
/// 1. `COZMIO_OCR_RUNTIME_DIR` (directory containing embedded python + daemon)
/// 2. Tauri resource runtime (`COZMIO_BUNDLED_OCR_RUNTIME_DIR`, set by setup)
/// 3. `%LOCALAPPDATA%\cozmio\ocr-runtime` first-start/downloaded runtime
/// 4. Common near-exe packaged resource locations
/// 5. `COZMIO_OCR_PYTHON` + `COZMIO_OCR_DAEMON_SCRIPT`
/// 6. Development fallbacks under `verification/ocr_runtime` and repo scripts
/// 7. Legacy/system Python fallbacks (diagnostic only, not a product contract)
///
/// The candidate must additionally pass the daemon's factual `--probe`
/// within `PADDLEOCR_IMPORT_PROBE_TIMEOUT`; otherwise `None` is returned.
pub fn find_paddleocr() -> Option<PathBuf> {
    find_ocr_backend().map(|(python, _)| python)
}

fn find_ocr_backend() -> Option<(PathBuf, OcrBackendConfig)> {
    find_ocr_backend_candidate().map(|candidate| (candidate.python_path, candidate.backend_config))
}

/// Result of probing one OCR backend candidate.
struct CandidateProbeResult {
    candidate: OcrBackendCandidate,
    success: bool,
    error_excerpt: Option<String>,
    elapsed_ms: u64,
}

fn find_ocr_backend_candidate() -> Option<OcrBackendCandidate> {
    find_ocr_backend_candidate_with_probes(None)
}

/// Find the best OCR backend candidate, optionally collecting probe results.
/// If `probe_results` is Some, all candidate probe outcomes are appended.
fn find_ocr_backend_candidate_with_probes(
    mut probe_results: Option<&mut Vec<CandidateProbeResult>>,
) -> Option<OcrBackendCandidate> {
    let candidates = build_ocr_backend_candidates();
    // Dedup key includes backend_id so GPU and CPU variants of the same
    // python+script pair are both tried (RP-2 runtime policy).
    let mut seen = Vec::<(PathBuf, PathBuf, String)>::new();

    for candidate in candidates {
        let key = (
            candidate.python_path.clone(),
            candidate.script_path.clone(),
            candidate.backend_config.backend_id.clone(),
        );
        if seen.iter().any(|existing| existing == &key) {
            continue;
        }
        seen.push(key);

        let start = std::time::Instant::now();
        match probe_python_ocr_backend(&candidate) {
            Ok(()) => {
                let elapsed = start.elapsed().as_millis() as u64;
                log::info!(
                    "[OcrRunner] selected OCR backend source={} python={} script={} backend_id={} device={}",
                    candidate.source,
                    candidate.python_path.display(),
                    candidate.script_path.display(),
                    candidate.backend_config.backend_id,
                    candidate.backend_config.device
                );
                log::info!(
                    "[OcrRunner] OCR backend mode: device={} (policy={})",
                    candidate.backend_config.device,
                    ocr_device_policy()
                );
                if let Some(ref mut results) = probe_results {
                    results.push(CandidateProbeResult {
                        candidate: candidate.clone(),
                        success: true,
                        error_excerpt: None,
                        elapsed_ms: elapsed,
                    });
                }
                return Some(candidate);
            }
            Err(reason) => {
                let elapsed = start.elapsed().as_millis() as u64;
                if candidate.backend_config.device.starts_with("gpu") {
                    log::warn!(
                        "[OcrRunner] gpu_probe_failed source={} python={} script={} device={}: {}",
                        candidate.source,
                        candidate.python_path.display(),
                        candidate.script_path.display(),
                        candidate.backend_config.device,
                        reason
                    );
                } else {
                    log::warn!(
                        "[OcrRunner] OCR backend probe failed source={} python={} script={}: {}",
                        candidate.source,
                        candidate.python_path.display(),
                        candidate.script_path.display(),
                        reason
                    );
                }
                if let Some(ref mut results) = probe_results {
                    results.push(CandidateProbeResult {
                        candidate,
                        success: false,
                        error_excerpt: Some(truncate_str(&reason, 200)),
                        elapsed_ms: elapsed,
                    });
                }
            }
        }
    }

    None
}

fn truncate_str(s: &str, max_len: usize) -> String {
    if s.len() <= max_len {
        s.to_string()
    } else {
        format!("{}…", &s[..max_len])
    }
}

fn build_ocr_backend_candidates() -> Vec<OcrBackendCandidate> {
    let mut candidates = Vec::new();
    let policy = ocr_device_policy();
    log::info!("[OcrRunner] OCR device policy: COZMIO_OCR_DEVICE={}", policy);

    // RP-2: Runtime GPU OCR selection. For each runtime directory, add
    // candidates according to the policy:
    //   auto → GPU first, then CPU-safe fallback
    //   gpu  → GPU only
    //   cpu  → CPU-safe only
    //
    // The old `#[cfg(feature = "ocr_gpu")]` compile-time gate is preserved
    // as a secondary hint for dev environments, but the runtime policy
    // takes precedence: when COZMIO_OCR_DEVICE=auto, GPU candidates are
    // always added regardless of the feature flag.

    if let Ok(dir) = std::env::var("COZMIO_OCR_RUNTIME_DIR") {
        push_policy_candidates(&mut candidates, &dir.into(), "env:COZMIO_OCR_RUNTIME_DIR", policy);
    }

    if let Ok(dir) = std::env::var("COZMIO_BUNDLED_OCR_RUNTIME_DIR") {
        push_policy_candidates(&mut candidates, &dir.into(), "tauri-resource", policy);
    }

    if let Some(dir) = default_app_data_ocr_runtime_dir() {
        push_policy_candidates(&mut candidates, &dir, "app-data", policy);
    }

    for dir in infer_near_exe_ocr_runtime_dirs() {
        push_policy_candidates(&mut candidates, &dir, "near-exe", policy);
    }

    let dev_script = dev_daemon_script_path();
    if let Ok(python) = std::env::var("COZMIO_OCR_PYTHON") {
        if let Some(script) = std::env::var("COZMIO_OCR_DAEMON_SCRIPT")
            .ok()
            .map(PathBuf::from)
            .filter(|p| p.exists())
            .or_else(|| dev_script.clone())
        {
            candidates.push(OcrBackendCandidate {
                python_path: PathBuf::from(python),
                script_path: script,
                backend_config: OcrBackendConfig::cpu_safe(),
                source: "env:COZMIO_OCR_PYTHON".to_string(),
            });
        }
    }

    if let Some(script) = dev_script.clone() {
        if let Some(p) = read_gpu_python_path_file() {
            // dev:gpu_python_path_file is a GPU-specific path; add GPU
            // candidate when policy allows it, CPU candidate otherwise.
            if policy == "auto" || policy == "gpu" {
                candidates.push(OcrBackendCandidate {
                    python_path: p.clone(),
                    script_path: script.clone(),
                    backend_config: OcrBackendConfig::gpu(),
                    source: "dev:gpu_python_path_file".to_string(),
                });
            }
            if policy == "auto" || policy == "cpu" {
                candidates.push(OcrBackendCandidate {
                    python_path: p,
                    script_path: script.clone(),
                    backend_config: OcrBackendConfig::cpu_safe(),
                    source: "dev:gpu_python_path_file:cpu_fallback".to_string(),
                });
            }
        }

        if let Some(p) = default_uv_gpu_python_path() {
            if policy == "auto" || policy == "gpu" {
                candidates.push(OcrBackendCandidate {
                    python_path: p.clone(),
                    script_path: script.clone(),
                    backend_config: OcrBackendConfig::gpu(),
                    source: "dev:verification_venv_gpu".to_string(),
                });
            }
            if policy == "auto" || policy == "cpu" {
                candidates.push(OcrBackendCandidate {
                    python_path: p,
                    script_path: script.clone(),
                    backend_config: OcrBackendConfig::cpu_safe(),
                    source: "dev:verification_venv_gpu:cpu_fallback".to_string(),
                });
            }
        }

        if let Ok(p) = std::env::var("COZMIO_PADDLE_OCR_PYTHON") {
            candidates.push(OcrBackendCandidate {
                python_path: PathBuf::from(p),
                script_path: script.clone(),
                backend_config: OcrBackendConfig::cpu_safe(),
                source: "legacy-env:COZMIO_PADDLE_OCR_PYTHON".to_string(),
            });
        }

        candidates.push(OcrBackendCandidate {
            python_path: PathBuf::from(r"D:\app\Anaconda\python.exe"),
            script_path: script.clone(),
            backend_config: OcrBackendConfig::cpu_safe(),
            source: "legacy-system:D:\\app\\Anaconda".to_string(),
        });
        candidates.push(OcrBackendCandidate {
            python_path: PathBuf::from("python"),
            script_path: script.clone(),
            backend_config: OcrBackendConfig::cpu_safe(),
            source: "path:python".to_string(),
        });
        candidates.push(OcrBackendCandidate {
            python_path: PathBuf::from("python.exe"),
            script_path: script,
            backend_config: OcrBackendConfig::cpu_safe(),
            source: "path:python.exe".to_string(),
        });
    } else {
        log::warn!(
            "[OcrRunner] dev daemon script not found under repo scripts; \
             only packaged OCR runtime directories can be used"
        );
    }

    candidates
}

/// Push GPU and/or CPU candidates for a runtime directory according to
/// the device policy. RP-2 helper.
fn push_policy_candidates(
    candidates: &mut Vec<OcrBackendCandidate>,
    runtime_dir: &PathBuf,
    source: &str,
    policy: &str,
) {
    if policy == "auto" || policy == "gpu" {
        push_runtime_candidate(candidates, runtime_dir.clone(), source, OcrBackendConfig::gpu());
    }
    if policy == "auto" || policy == "cpu" {
        push_runtime_candidate(
            candidates,
            runtime_dir.clone(),
            &format!("{source}:cpu_fallback"),
            OcrBackendConfig::cpu_safe(),
        );
    }
}

/// Run the daemon's `--probe` mode and report whether it exits 0 within
/// `PADDLEOCR_IMPORT_PROBE_TIMEOUT`.
///
/// Probe output is intentionally captured and summarized. A missing DLL,
/// missing model cache, bad CUDA build, or timeout should not collapse into
/// the misleading product message "PaddleOCR is not installed".
fn probe_python_ocr_backend(candidate: &OcrBackendCandidate) -> Result<(), String> {
    let mut args = vec![
        "-u".to_string(),
        candidate.script_path.to_string_lossy().to_string(),
        "--probe".to_string(),
        "--json".to_string(),
    ];
    args.extend(candidate.backend_config.daemon_args());

    let outcome = run_probe_with_timeout(
        &candidate.python_path,
        &args,
        PADDLEOCR_IMPORT_PROBE_TIMEOUT,
    );

    if let Some(error) = outcome.spawn_error {
        return Err(format!("spawn failed: {error}"));
    }
    if outcome.timed_out {
        return Err(format!(
            "probe timed out after {}s stderr={} stdout={}",
            PADDLEOCR_IMPORT_PROBE_TIMEOUT.as_secs(),
            summarize_probe_text(&outcome.stderr),
            summarize_probe_text(&outcome.stdout)
        ));
    }

    match outcome.status {
        Some(status) if status.success() => Ok(()),
        Some(status) => Err(format!(
            "exit_status={} stderr={} stdout={}",
            status,
            summarize_probe_text(&outcome.stderr),
            summarize_probe_text(&outcome.stdout)
        )),
        None => Err(format!(
            "probe ended without exit status stderr={} stdout={}",
            summarize_probe_text(&outcome.stderr),
            summarize_probe_text(&outcome.stdout)
        )),
    }
}

fn run_probe_with_timeout(python: &Path, args: &[String], timeout: Duration) -> ProbeOutcome {
    let mut cmd = Command::new(python);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return ProbeOutcome {
                status: None,
                stdout: String::new(),
                stderr: String::new(),
                timed_out: false,
                spawn_error: Some(e.to_string()),
            }
        }
    };

    let stdout_handle = child.stdout.take().map(|mut stdout| {
        std::thread::spawn(move || {
            let mut buf = String::new();
            let _ = stdout.read_to_string(&mut buf);
            buf
        })
    });
    let stderr_handle = child.stderr.take().map(|mut stderr| {
        std::thread::spawn(move || {
            let mut buf = String::new();
            let _ = stderr.read_to_string(&mut buf);
            buf
        })
    });

    let start = Instant::now();
    let poll = Duration::from_millis(50);
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if start.elapsed() >= timeout {
                    timed_out = true;
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                std::thread::sleep(poll);
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };

    let stdout = stdout_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    let stderr = stderr_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();

    ProbeOutcome {
        status,
        stdout,
        stderr,
        timed_out,
        spawn_error: None,
    }
}

fn summarize_probe_text(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return "<empty>".to_string();
    }

    let tail: String = trimmed
        .chars()
        .rev()
        .take(800)
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    tail.replace('\r', "\\r").replace('\n', "\\n")
}

/// Best-effort `child.wait()` with a wall-clock timeout.
///
/// `std::process::Child::wait` does not support timeouts, so we poll
/// `try_wait` on a short interval. On timeout we kill the child and
/// return `None`.
fn wait_with_timeout(mut child: Child, timeout: Duration) -> Option<std::process::ExitStatus> {
    let start = std::time::Instant::now();
    let poll = Duration::from_millis(50);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(poll);
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

fn wait_for_child_or_kill(child: &mut Child, grace: Duration, reason: &str) -> bool {
    let start = Instant::now();
    let poll = Duration::from_millis(50);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                log::info!("[OcrRunner] child exited during shutdown ({reason}): {status}");
                return true;
            }
            Ok(None) => {
                if start.elapsed() >= grace {
                    log::warn!(
                        "[OcrRunner] killing child after {}ms grace ({reason})",
                        grace.as_millis()
                    );
                    if let Err(e) = child.kill() {
                        log::warn!("[OcrRunner] child kill after timeout failed ({reason}): {e}");
                    }
                    match child.wait() {
                        Ok(status) => {
                            log::info!("[OcrRunner] child reaped after kill ({reason}): {status}");
                        }
                        Err(e) => {
                            log::warn!("[OcrRunner] child wait after kill failed ({reason}): {e}");
                        }
                    }
                    return false;
                }
                std::thread::sleep(poll);
            }
            Err(e) => {
                log::warn!("[OcrRunner] child try_wait failed during shutdown ({reason}): {e}");
                if let Err(e) = child.kill() {
                    log::warn!(
                        "[OcrRunner] child kill after try_wait error failed ({reason}): {e}"
                    );
                }
                if let Err(e) = child.wait() {
                    log::warn!(
                        "[OcrRunner] child wait after try_wait error failed ({reason}): {e}"
                    );
                }
                return false;
            }
        }
    }
}

/// Live handle on the daemon child process. Owned by `OcrRunner`.
struct DaemonHandle {
    child: Child,
    stdin: ChildStdin,
    /// Lines produced on the child's stdout, fed by a background reader
    /// thread. We use a channel so the main thread can apply bounded
    /// polling for response reads — `ChildStdout` itself has no read
    /// timeout API.
    rx: mpsc::Receiver<String>,
}

impl DaemonHandle {
    fn shutdown(self, reason: &str, grace: Duration) -> bool {
        let DaemonHandle {
            mut child, stdin, ..
        } = self;
        log::info!("[OcrRunner] shutting down OCR daemon: {reason}");
        drop(stdin);
        wait_for_child_or_kill(&mut child, grace, reason)
    }

    /// Return the daemon process ID.
    fn pid(&self) -> u32 {
        self.child.id()
    }
}

#[derive(Debug, Clone, Default)]
pub struct OcrFrameTiming {
    pub image_prepare_ms: f64,
    pub predict_ms: f64,
    pub parse_ms: f64,
    pub total_ms: f64,
}

#[derive(Debug, Clone)]
pub struct OcrRunnerStatus {
    pub queue_length: usize,
    pub total_enqueued: u64,
    pub completed: u64,
    pub failed: u64,
    pub skipped: u64,
    pub dropped_due_queue_full: u64,
    pub last_success_at_ms: Option<i64>,
    pub last_error: Option<String>,
    pub worker_running: bool,
    pub backend_id: String,
    pub device: String,
    pub compiled_with_cuda: Option<bool>,
    pub enable_mkldnn: bool,
    pub cpu_threads: Option<u32>,
    pub latency_samples: Vec<OcrFrameTiming>,
    /// Total OCR hit rows written to DB (RP-3).
    pub ocr_hits_written: u64,
    /// Frame ID of last successful OCR (RP-3).
    pub last_success_frame_id: Option<String>,
    /// Daemon process ID, if running (RP-3).
    pub daemon_pid: Option<u32>,
}

impl Default for OcrRunnerStatus {
    fn default() -> Self {
        Self {
            queue_length: 0,
            total_enqueued: 0,
            completed: 0,
            failed: 0,
            skipped: 0,
            dropped_due_queue_full: 0,
            last_success_at_ms: None,
            last_error: None,
            worker_running: false,
            backend_id: String::new(),
            device: String::new(),
            compiled_with_cuda: None,
            enable_mkldnn: false,
            cpu_threads: None,
            latency_samples: Vec::new(),
            ocr_hits_written: 0,
            last_success_frame_id: None,
            daemon_pid: None,
        }
    }
}

impl OcrRunnerStatus {
    fn from_backend_config(config: &OcrBackendConfig) -> Self {
        let mut status = Self::default();
        status.backend_id = config.backend_id.clone();
        status.device = config.device.clone();
        status.enable_mkldnn = config.enable_mkldnn;
        status.cpu_threads = config.cpu_threads;
        status
    }
}

#[derive(Default)]
struct OcrQueueState {
    pending: VecDeque<OcrJob>,
    shutdown_requested: bool,
    shutdown_deadline: Option<Instant>,
}

#[derive(Default)]
struct OcrQueue {
    state: Mutex<OcrQueueState>,
    wake: Condvar,
}

struct OcrWorkerCore {
    videos_dir: PathBuf,
    writer_tx: mpsc::Sender<WriteRequest>,
    python_path: Option<PathBuf>,
    script_path: Option<PathBuf>,
    backend_config: OcrBackendConfig,
    daemon: Option<DaemonHandle>,
    /// Perceptual hash of the last frame that was actually OCR'd.
    /// Used for change detection: if the next frame's hash is similar enough,
    /// OCR is skipped and the frame is marked "done" without daemon interaction.
    prev_frame_hash: Option<u64>,
    /// Wall-clock instant when the worker thread started. Used by
    /// `is_mp4_not_found_grace_active` to demote "MP4 file not found"
    /// warnings to traces during the startup grace window — see
    /// `OCR_STARTUP_GRACE`.
    started_at: Instant,
}

#[derive(Debug, Clone)]
struct OcrJob {
    frame: FrameFact,
    image_path_override: Option<PathBuf>,
}

/// Runner that accepts OCR jobs and delegates slow OCR work to a background
/// worker thread.
pub struct OcrRunner {
    videos_dir: PathBuf,
    writer_tx: mpsc::Sender<WriteRequest>,
    /// Path to the Python interpreter to spawn the daemon with.
    /// `None` => OCR is unavailable; all frames are marked failed.
    python_path: Option<PathBuf>,
    /// Path to `paddle_ocr_daemon.py`. `None` (with `python_path = Some`)
    /// also disables OCR.
    script_path: Option<PathBuf>,
    backend_config: OcrBackendConfig,
    queue: Arc<OcrQueue>,
    status: Arc<Mutex<OcrRunnerStatus>>,
    worker: Option<JoinHandle<()>>,
    worker_done_rx: Option<mpsc::Receiver<()>>,
}

impl OcrRunner {
    /// Create a new OcrRunner.
    ///
    /// `videos_dir` is the root directory where video/segment files live.
    /// `writer_tx` is the channel to send completed OCR results back to
    /// the writer.
    pub fn new(videos_dir: PathBuf, writer_tx: mpsc::Sender<WriteRequest>) -> Self {
        // RP-1: Probe all candidates and collect results for the dependency report.
        let mut probe_results = Vec::new();
        let backend = find_ocr_backend_candidate_with_probes(Some(&mut probe_results));

        // RP-1: Write dependency matrix report.
        let report_path = videos_dir
            .parent()
            .map(|p| p.join("ocr_dependency_report.json"))
            .unwrap_or_else(|| videos_dir.join("ocr_dependency_report.json"));
        let report = crate::screen_memory::health::OcrDependencyReport {
            written_at: chrono::Utc::now().to_rfc3339(),
            device_policy: ocr_device_policy().to_string(),
            candidates: probe_results
                .iter()
                .map(|pr| crate::screen_memory::health::OcrDependencyCandidate {
                    candidate_id: pr.candidate.backend_config.backend_id.clone(),
                    python_path: pr.candidate.python_path.to_string_lossy().to_string(),
                    python_version: String::new(), // filled by probe if available
                    paddleocr_version: String::new(),
                    paddle_import_ok: pr.success,
                    daemon_script_path: pr.candidate.script_path.to_string_lossy().to_string(),
                    daemon_probe_ok: pr.success,
                    device: pr.candidate.backend_config.device.clone(),
                    mkldnn_requested: pr.candidate.backend_config.enable_mkldnn,
                    mkldnn_effective: pr.candidate.backend_config.enable_mkldnn,
                    failed_stage: if pr.success { None } else { Some("probe".into()) },
                    error_excerpt: pr.error_excerpt.clone(),
                    elapsed_ms: pr.elapsed_ms,
                })
                .collect(),
            selected_candidate_id: backend
                .as_ref()
                .map(|c| c.backend_config.backend_id.clone()),
            overall_status: if backend.is_some() { "usable" } else { "unavailable" }.into(),
        };
        if let Err(e) = crate::screen_memory::health::write_ocr_dependency_report(&report_path, &report) {
            log::warn!("[OcrRunner] failed to write dependency report: {}", e);
        }

        let (python_path, script_path, backend_config) = match backend {
            Some(candidate) => (
                Some(candidate.python_path),
                Some(candidate.script_path),
                candidate.backend_config,
            ),
            None => (None, None, OcrBackendConfig::default()),
        };

        if python_path.is_none() {
            log::warn!(
                "[OcrRunner] No usable OCR runtime found. Expected an embedded \
                 runtime under app resources/app data, or a development fallback; \
                 all frames will be marked ocr_status=\"failed\""
            );
        }
        if script_path.is_none() {
            log::warn!(
                "[OcrRunner] {} not found in any OCR runtime; OCR disabled",
                DAEMON_SCRIPT_NAME
            );
        }

        let status = OcrRunnerStatus::from_backend_config(&backend_config);
        Self {
            videos_dir,
            writer_tx,
            python_path,
            script_path,
            backend_config,
            queue: Arc::new(OcrQueue::default()),
            status: Arc::new(Mutex::new(status)),
            worker: None,
            worker_done_rx: None,
        }
    }

    /// Returns true if both the Python interpreter and the daemon script
    /// were located. Does not guarantee the daemon has started yet —
    /// startup is lazy on the first frame.
    pub fn is_available(&self) -> bool {
        self.python_path.is_some() && self.script_path.is_some()
    }

    /// Start the background OCR worker. Calling this more than once is safe.
    /// Kill any orphaned paddle_ocr_daemon processes from previous runs.
    /// Should be called once at startup before `start_worker`.
    pub fn kill_orphan_daemons(&self) {
        kill_orphan_daemons_globally();
    }

    pub fn start_worker(&mut self) -> bool {
        if !self.is_available() {
            return false;
        }

        if matches!(self.worker.as_ref(), Some(worker) if !worker.is_finished()) {
            return true;
        }

        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }

        {
            let mut state = self.queue.state.lock().unwrap();
            state.shutdown_requested = false;
            state.shutdown_deadline = None;
        }

        {
            let mut status = self.status.lock().unwrap();
            status.worker_running = true;
            status.queue_length = self.pending_count();
            status.backend_id = self.backend_config.backend_id.clone();
            status.device = self.backend_config.device.clone();
            status.enable_mkldnn = self.backend_config.enable_mkldnn;
            status.cpu_threads = self.backend_config.cpu_threads;
        }

        let queue = Arc::clone(&self.queue);
        let status = Arc::clone(&self.status);
        let videos_dir = self.videos_dir.clone();
        let writer_tx = self.writer_tx.clone();
        let python_path = self.python_path.clone();
        let script_path = self.script_path.clone();
        let backend_config = self.backend_config.clone();
        let (done_tx, done_rx) = mpsc::channel();

        self.worker = Some(std::thread::spawn(move || {
            let mut core = OcrWorkerCore {
                videos_dir,
                writer_tx,
                python_path,
                script_path,
                backend_config,
                daemon: None,
                prev_frame_hash: None,
                started_at: Instant::now(),
            };
            run_worker_loop(&mut core, queue, Arc::clone(&status));
            if let Ok(mut s) = status.lock() {
                s.worker_running = false;
            }
            let _ = done_tx.send(());
        }));
        self.worker_done_rx = Some(done_rx);
        true
    }

    /// Enqueue a frame for OCR processing.
    ///
    /// If OCR is unavailable, immediately marks the frame as "failed" and
    /// sends the updated frame via the writer channel.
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

        let skip_threshold = OCR_QUEUE_CAPACITY * OCR_SKIP_THRESHOLD_NUM / OCR_SKIP_THRESHOLD_DEN;
        let fresh_window =
            OCR_QUEUE_CAPACITY * OCR_FRESH_WINDOW_FRACTION_NUM / OCR_FRESH_WINDOW_FRACTION_DEN;

        let image_path_override = if frame.storage_kind == "mp4" {
            match capture_live_screenshot_to_temp(&frame) {
                Ok(path) => Some(path),
                Err(e) => {
                    log::warn!(
                        "[OcrRunner] live OCR image capture failed for frame {}; falling back to recorded media: {}",
                        frame.frame_id,
                        e
                    );
                    None
                }
            }
        } else {
            None
        };
        let job = OcrJob {
            frame,
            image_path_override,
        };

        let frame_id_for_log = job.frame.frame_id.clone();
        let mut dropped_frames: Vec<FrameFact> = Vec::new();
        let queue_len = {
            let mut state = self.queue.state.lock().unwrap();
            if state.shutdown_requested {
                let mut dropped = job.frame;
                dropped.ocr_status = "failed".to_string();
                dropped_frames.push(dropped);
                state.pending.len()
            } else if state.pending.len() >= skip_threshold {
                // RP-4: Queue is building up (OCR throughput < capture rate).
                // Drop older pending frames to keep only the most recent
                // `fresh_window` frames, then enqueue the new (latest) frame.
                // This ensures the OCR backlog represents current world state.
                let drop_count = state.pending.len().saturating_sub(fresh_window);
                for _ in 0..drop_count {
                    if let Some(old_job) = state.pending.pop_front() {
                        let mut old_frame = old_job.frame;
                        old_frame.ocr_status = "skipped".to_string();
                        dropped_frames.push(old_frame);
                    }
                }
                state.pending.push_back(job);
                let len = state.pending.len();
                self.queue.wake.notify_one();
                log::info!(
                    "[OcrRunner] freshness policy: dropped {} stale pending, \
                     enqueued frame {}, queue_len={}",
                    drop_count,
                    frame_id_for_log,
                    len
                );
                len
            } else {
                if state.pending.len() >= OCR_QUEUE_CAPACITY {
                    let old = state.pending.pop_front();
                    if let Some(job) = old {
                        let f = job.frame;
                        dropped_frames.push(f);
                    }
                }
                state.pending.push_back(job);
                let len = state.pending.len();
                self.queue.wake.notify_one();
                log::debug!(
                    "[OcrRunner] frame {} enqueued, queue_len={}",
                    frame_id_for_log,
                    len
                );
                len
            }
        };

        let dropped_count = dropped_frames.len() as u64;
        for mut dropped_frame in dropped_frames {
            dropped_frame.ocr_status = "failed".to_string();
            log::warn!(
                "[OcrRunner] dropping pending OCR job for frame {}: {}",
                dropped_frame.frame_id,
                if dropped_count > 1 {
                    "freshness policy drop"
                } else {
                    "queue full or shutting down"
                }
            );
            let _ = self
                .writer_tx
                .send(WriteRequest::AppendFrames(vec![dropped_frame]));
        }
        if dropped_count > 0 {
            if let Ok(mut status) = self.status.lock() {
                status.failed += dropped_count;
                status.dropped_due_queue_full += dropped_count;
                status.queue_length = queue_len;
            }
        }

        if let Ok(mut status) = self.status.lock() {
            status.total_enqueued += 1;
            status.queue_length = queue_len;
        }
    }

    /// Legacy synchronous drain surface. The capture supervisor must not call
    /// this; OCR work is now owned by the background worker.
    pub fn process_pending(&mut self) {
        self.start_worker();
    }

    /// Number of frames waiting to be processed.
    pub fn pending_count(&self) -> usize {
        self.queue.state.lock().unwrap().pending.len()
    }

    pub fn status(&self) -> OcrRunnerStatus {
        let queue_length = self.pending_count();
        let mut status = self.status.lock().unwrap().clone();
        status.queue_length = queue_length;
        if status.backend_id.is_empty() {
            status.backend_id = self.backend_config.backend_id.clone();
        }
        if status.device.is_empty() {
            status.device = self.backend_config.device.clone();
        }
        status.enable_mkldnn = self.backend_config.enable_mkldnn;
        status.cpu_threads = self.backend_config.cpu_threads;
        status
    }

    /// Request the worker to drain pending jobs for at most `timeout`.
    /// Returns `true` if the worker exited before the timeout.
    pub fn flush_on_shutdown(&mut self, timeout: Duration) -> bool {
        {
            let mut state = self.queue.state.lock().unwrap();
            state.shutdown_requested = true;
            state.shutdown_deadline = Some(Instant::now() + timeout);
            self.queue.wake.notify_all();
        }

        let Some(done_rx) = self.worker_done_rx.as_ref() else {
            return true;
        };

        match done_rx.recv_timeout(timeout) {
            Ok(()) => {
                if let Some(worker) = self.worker.take() {
                    let _ = worker.join();
                }
                self.worker_done_rx = None;
                true
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                log::warn!(
                    "[OcrRunner] OCR worker did not stop within {}s; shutdown continues",
                    timeout.as_secs()
                );
                false
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => true,
        }
    }

    /// Legacy parser for the old PaddleOCR CLI stdout format
    /// (`[ [quad, [text, conf]], ... ]`).
    ///
    /// Kept for backward compatibility with tests and any external caller;
    /// the daemon path no longer uses it.
    pub fn parse_paddleocr_output(
        frame_id: &str,
        json_str: &str,
    ) -> Result<Vec<OcrHitFact>, String> {
        parse_paddleocr_cli_output(frame_id, json_str)
    }
}

/// RP-3: Daemon ownership record persisted to disk so orphaned daemons
/// from previous Cozmio processes can be detected and cleaned up.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct DaemonOwnerRecord {
    cozmio_pid: u32,
    daemon_pid: u32,
    backend_id: String,
    device: String,
    started_at: String,
    command_line_hash: String,
}

fn daemon_owner_path() -> Option<PathBuf> {
    Some(dirs::data_local_dir()?.join("cozmio").join("ocr-runtime").join("daemon_owner.json"))
}

fn read_daemon_owner() -> Option<DaemonOwnerRecord> {
    let path = daemon_owner_path()?;
    let data = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&data).ok()
}

fn write_daemon_owner(record: &DaemonOwnerRecord) {
    let Some(path) = daemon_owner_path() else { return };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(record) {
        let _ = std::fs::write(&path, json);
    }
}

#[allow(dead_code)]
fn clear_daemon_owner() {
    let Some(path) = daemon_owner_path() else { return };
    let _ = std::fs::remove_file(&path);
}

/// Check if a process with the given PID is still alive.
///
/// Uses `tasklist` on Windows (no additional crate dependency) or
/// `kill(pid, 0)` on Unix. Returns false on any error.
fn is_process_alive(pid: u32) -> bool {
    #[cfg(windows)]
    {
        // `tasklist /FI "PID eq <pid>" /NH` returns one line if the process
        // exists, or "INFO: No tasks are running..." if not.
        match std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH"])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            Ok(out) => {
                let text = String::from_utf8_lossy(&out.stdout);
                // The output contains the PID if the process exists.
                text.contains(&pid.to_string())
            }
            Err(_) => false,
        }
    }
    #[cfg(not(windows))]
    {
        // SAFETY: kill with signal 0 checks process existence without sending a signal.
        unsafe { libc::kill(pid as i32, 0) == 0 }
    }
}

/// Terminate a process by PID. Used to clean up orphaned OCR daemons.
///
/// Uses `taskkill` on Windows or `SIGTERM` on Unix.
fn terminate_process(pid: u32) -> bool {
    #[cfg(windows)]
    {
        match std::process::Command::new("taskkill")
            .args(["/F", "/PID", &pid.to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status()
        {
            Ok(status) => status.success(),
            Err(_) => false,
        }
    }
    #[cfg(not(windows))]
    {
        unsafe { libc::kill(pid as i32, libc::SIGTERM) == 0 }
    }
}

/// Scan for ALL `paddle_ocr_daemon.py` processes on the system and kill
/// any that aren't tracked by the current daemon_owner.json.
///
/// This handles the case where a previous Cozmio was force-killed and its
/// daemon became orphaned, but the owner file became stale (PID reuse, etc.).
/// Called before every daemon spawn to guarantee at most one daemon exists.
fn kill_orphan_daemons_globally() {
    log::info!("[ocr_daemon] orphan scan: starting global daemon scan");
    #[cfg(windows)]
    {
        // Use `wmic` to find all python processes — `tasklist` output is
        // locale-dependent and breaks CSV parsing on non-English Windows.
        // Search for ALL python* processes — the daemon might be spawned by
        // any Python interpreter (python.exe, python3.exe, python3.12.exe, etc.)
        let output = match std::process::Command::new("wmic")
            .args([
                "process",
                "where",
                "CommandLine like '%paddle_ocr_daemon%'",
                "get",
                "ProcessId,CommandLine",
                "/format:csv",
            ])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            Ok(o) => o,
            Err(e) => {
                log::warn!("[ocr_daemon] orphan scan: wmic failed: {e}");
                return;
            }
        };
        // wmic outputs UTF-16LE — decode properly.
        let text = if output.stdout.len() >= 2 && output.stdout[0] == 0xFF && output.stdout[1] == 0xFE {
            // UTF-16LE BOM detected
            let utf16: Vec<u16> = output.stdout[2..]
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16_lossy(&utf16)
        } else {
            String::from_utf8_lossy(&output.stdout).to_string()
        };
        log::info!("[ocr_daemon] orphan scan: wmic output: {} lines, content={:?}", text.lines().count(), text);

        // Read the owner file to know which daemon PID is "ours".
        let owned_daemon_pid = read_daemon_owner().map(|r| r.daemon_pid);
        let current_pid = std::process::id();
        log::info!("[ocr_daemon] orphan scan: owned_daemon_pid={:?}, current_pid={}", owned_daemon_pid, current_pid);

        // wmic CSV format: Node,CommandLine,ProcessId
        // Lines may be empty or have encoding artifacts (UTF-16 BOM, etc.)
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with("Node") {
                continue; // skip header or empty lines
            }

            // The wmic query itself contains "paddle_ocr_daemon" so wmic
            // will match its own process. Skip the wmic process.
            if line.contains("wmic") && line.contains("paddle_ocr_daemon") {
                continue;
            }

            // wmic CSV: comma-separated, but CommandLine may contain spaces.
            // Format: <Node>,<CommandLine>,<ProcessId>
            // We need the last field as PID and check CommandLine for paddle_ocr_daemon.
            let has_daemon = line.contains("paddle_ocr_daemon");
            if !has_daemon {
                continue;
            }

            // Extract PID — it's the last comma-separated field.
            let pid_str = line.rsplit(',').next().unwrap_or("").trim();
            let pid: u32 = match pid_str.parse() {
                Ok(p) => p,
                Err(e) => {
                    log::warn!("[ocr_daemon] orphan scan: failed to parse pid from {:?}: {}", pid_str, e);
                    continue;
                }
            };

            // Skip our tracked daemon.
            if Some(pid) == owned_daemon_pid {
                log::info!("[ocr_daemon] orphan scan: pid={} is our tracked daemon, skipping", pid);
                continue;
            }

            log::warn!(
                "[ocr_daemon] orphan scan: found untracked paddle_ocr_daemon pid={}; terminating",
                pid
            );
            if terminate_process(pid) {
                log::info!("[ocr_daemon] orphan scan: terminated pid={}", pid);
            } else {
                log::warn!("[ocr_daemon] orphan scan: failed to terminate pid={}", pid);
            }
        }
    }
}

/// RP-3: Check for orphaned OCR daemons from previous Cozmio processes
/// and clean them up. Returns Ok(()) if it's safe to spawn a new daemon,
/// or Err if another live Cozmio process owns the daemon.
fn check_and_clean_daemon_ownership(_backend_config: &OcrBackendConfig) -> Result<(), String> {
    let Some(existing) = read_daemon_owner() else {
        return Ok(()); // No owner file → first spawn
    };

    let current_pid = std::process::id();

    // Case 1: Same Cozmio process re-spawning (e.g. after daemon crash)
    if existing.cozmio_pid == current_pid {
        if is_process_alive(existing.daemon_pid) {
            // Daemon is alive and we own it. This shouldn't happen
            // (ensure_daemon checks try_wait first), but handle gracefully.
            log::info!(
                "[ocr_daemon] ownership: daemon pid={} alive and owned by current process {}",
                existing.daemon_pid, current_pid
            );
            return Ok(());
        }
        // Daemon dead, we own it → safe to respawn.
        log::info!(
            "[ocr_daemon] ownership: daemon pid={} dead, owned by current process {}; respawning",
            existing.daemon_pid, current_pid
        );
        return Ok(());
    }

    // Case 2: Different Cozmio process owns the daemon
    if is_process_alive(existing.cozmio_pid) {
        if is_process_alive(existing.daemon_pid) {
            return Err(format!(
                "another Cozmio process (pid={}) owns live OCR daemon (pid={}, backend={}, device={}); \
                 refusing to spawn duplicate",
                existing.cozmio_pid, existing.daemon_pid, existing.backend_id, existing.device
            ));
        }
        // Owner alive but daemon dead → stale record, safe to proceed.
        log::info!(
            "[ocr_daemon] ownership: owner pid={} alive but daemon pid={} dead; clearing stale record",
            existing.cozmio_pid, existing.daemon_pid
        );
        return Ok(());
    }

    // Case 3: Owner process is dead → orphaned daemon
    if is_process_alive(existing.daemon_pid) {
        log::warn!(
            "[ocr_daemon] orphan detected: owner pid={} dead, daemon pid={} alive (backend={}, device={}); terminating orphan",
            existing.cozmio_pid, existing.daemon_pid, existing.backend_id, existing.device
        );
        if terminate_process(existing.daemon_pid) {
            log::info!(
                "[ocr_daemon] orphan terminated: daemon pid={}",
                existing.daemon_pid
            );
        } else {
            log::warn!(
                "[ocr_daemon] orphan termination failed for daemon pid={}; proceeding anyway",
                existing.daemon_pid
            );
        }
    } else {
        log::info!(
            "[ocr_daemon] ownership: both owner pid={} and daemon pid={} dead; clearing stale record",
            existing.cozmio_pid, existing.daemon_pid
        );
    }

    Ok(())
}

impl OcrWorkerCore {
    /// Ensure a live daemon is available; (re)spawn one if not.
    ///
    /// On every call we check `child.try_wait()`:
    /// - `Ok(None)` → still running, reuse.
    /// - `Ok(Some(_))` or `Err(_)` → dead/unknown, drop and respawn.
    ///
    /// Spawn writes models to disk on first run, so we wait up to
    /// `DAEMON_READY_TIMEOUT` for the daemon's "READY" line on stdout.
    ///
    /// RP-3: Before spawning, checks daemon_owner.json for orphaned
    /// daemons from previous Cozmio processes and cleans them up.
    fn stop_daemon(&mut self, reason: &str, grace: Duration) {
        if let Some(daemon) = self.daemon.take() {
            let _ = daemon.shutdown(reason, grace);
        }
    }

    pub(crate) fn ensure_daemon(&mut self) -> Result<(), String> {
        if let Some(d) = self.daemon.as_mut() {
            let stale_reason = match d.child.try_wait() {
                Ok(None) => return Ok(()), // still alive
                Ok(Some(status)) => Some(format!("daemon already exited ({status}); respawning")),
                Err(e) => Some(format!("daemon try_wait failed ({e}); respawning")),
            };

            if let Some(reason) = stale_reason {
                self.stop_daemon(&reason, DAEMON_ERROR_STOP_GRACE);
            }
        }

        // RP-3: Kill any orphaned paddle_ocr_daemon processes globally
        // before checking ownership. This handles the case where a previous
        // Cozmio was force-killed and its daemon became orphaned.
        kill_orphan_daemons_globally();

        // RP-3: Check for orphaned daemons before spawning.
        check_and_clean_daemon_ownership(&self.backend_config)?;

        let python = self
            .python_path
            .as_ref()
            .ok_or_else(|| "no python interpreter available".to_string())?;
        let script = self
            .script_path
            .as_ref()
            .ok_or_else(|| "paddle_ocr_daemon.py not found".to_string())?;

        log::info!(
            "[ocr_daemon] spawning python={} script={}",
            python.display(),
            script.display()
        );

        let mut cmd = Command::new(python);
        cmd.arg("-u") // unbuffered stdio so READY appears promptly
            .arg(script)
            .args(self.backend_config.daemon_args())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("failed to spawn paddle_ocr_daemon: {e}"))?;

        let spawn_at = Instant::now();
        log::info!(
            "[ocr_daemon] spawned pid={}, waiting for READY (timeout={}s)",
            child.id(),
            DAEMON_READY_TIMEOUT.as_secs()
        );

        let stdin = match child.stdin.take() {
            Some(stdin) => stdin,
            None => {
                let reason = "daemon stdin handle missing";
                let _ = wait_for_child_or_kill(&mut child, DAEMON_ERROR_STOP_GRACE, reason);
                return Err(reason.to_string());
            }
        };
        let stdout = match child.stdout.take() {
            Some(stdout) => stdout,
            None => {
                let reason = "daemon stdout handle missing";
                drop(stdin);
                let _ = wait_for_child_or_kill(&mut child, DAEMON_ERROR_STOP_GRACE, reason);
                return Err(reason.to_string());
            }
        };
        let stderr = match child.stderr.take() {
            Some(stderr) => stderr,
            None => {
                let reason = "daemon stderr handle missing";
                drop(stdin);
                let _ = wait_for_child_or_kill(&mut child, DAEMON_ERROR_STOP_GRACE, reason);
                return Err(reason.to_string());
            }
        };

        let (tx, rx) = mpsc::channel::<String>();

        // Background thread: forward stdout lines into the channel + log
        // each line at INFO so cold-start diagnostics survive the default
        // RUST_LOG=info filter.
        std::thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines() {
                match line {
                    Ok(l) => {
                        log::info!("[ocr_daemon stdout] {}", l.trim_end());
                        if tx.send(l).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        });

        // Background thread: drain stderr to log so it never fills the
        // pipe buffer and blocks the daemon. Promoted to INFO so DLL /
        // import errors are visible in production cozmio.log.
        std::thread::spawn(move || {
            let reader = BufReader::new(stderr);
            for line in reader.lines() {
                if let Ok(l) = line {
                    log::info!("[ocr_daemon stderr] {}", l.trim_end());
                }
            }
        });

        // Wait for "READY" on stdout. Use a heartbeat loop so the log shows
        // whether the daemon is still alive but slow, vs. silently stuck.
        loop {
            let elapsed = spawn_at.elapsed();
            if elapsed >= DAEMON_READY_TIMEOUT {
                let reason = format!(
                    "daemon did not become READY within {}s",
                    DAEMON_READY_TIMEOUT.as_secs()
                );
                log::error!("[ocr_daemon] {} — falling through to availability=false", reason);
                drop(stdin);
                let _ = wait_for_child_or_kill(&mut child, DAEMON_ERROR_STOP_GRACE, &reason);
                return Err(reason);
            }

            let remaining = DAEMON_READY_TIMEOUT.saturating_sub(elapsed);
            let wait = remaining.min(DAEMON_READY_HEARTBEAT_INTERVAL);

            match rx.recv_timeout(wait) {
                Ok(line) if line.trim() == "READY" => {
                    log::info!(
                        "[ocr_daemon] READY after {:.1}s",
                        spawn_at.elapsed().as_secs_f32()
                    );

                    // RP-3: Write daemon ownership record.
                    let daemon_pid = child.id();
                    let cmd_hash = format!("{:?}", self.backend_config.daemon_args());
                    write_daemon_owner(&DaemonOwnerRecord {
                        cozmio_pid: std::process::id(),
                        daemon_pid,
                        backend_id: self.backend_config.backend_id.clone(),
                        device: self.backend_config.device.clone(),
                        started_at: chrono::Utc::now().to_rfc3339(),
                        command_line_hash: format!("{:x}", {
                            use std::hash::{Hash, Hasher};
                            let mut h = std::collections::hash_map::DefaultHasher::new();
                            cmd_hash.hash(&mut h);
                            h.finish()
                        }),
                    });
                    log::info!(
                        "[ocr_daemon] ownership recorded: cozmio_pid={} daemon_pid={}",
                        std::process::id(),
                        daemon_pid
                    );

                    self.daemon = Some(DaemonHandle { child, stdin, rx });
                    return Ok(());
                }
                Ok(other) => {
                    let reason = format!("expected READY from daemon, got: {}", other.trim());
                    log::error!("[ocr_daemon] {}", reason);
                    drop(stdin);
                    let _ = wait_for_child_or_kill(&mut child, DAEMON_ERROR_STOP_GRACE, &reason);
                    return Err(reason);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    log::info!(
                        "[ocr_daemon] still waiting, elapsed={}s",
                        spawn_at.elapsed().as_secs()
                    );
                    // continue heartbeat loop
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    let reason = "daemon stdout closed before READY".to_string();
                    log::error!("[ocr_daemon] {}", reason);
                    drop(stdin);
                    let _ = wait_for_child_or_kill(&mut child, DAEMON_ERROR_STOP_GRACE, &reason);
                    return Err(reason);
                }
            }
        }
    }

    /// Resolve the image file path for a frame and run PaddleOCR on it
    /// via the daemon.
    fn run_ocr_on_image(
        &mut self,
        frame: &FrameFact,
        image_path: &Path,
        shutdown_deadline: Option<Instant>,
    ) -> Result<Vec<OcrHitFact>, String> {
        if let Some(deadline) = shutdown_deadline {
            if Instant::now() >= deadline {
                self.stop_daemon("shutdown deadline before OCR", DAEMON_ERROR_STOP_GRACE);
                return Err("ocr worker shutdown deadline reached".to_string());
            }
        }

        self.ensure_daemon()?;

        let req = serde_json::json!({
            "frame_id": frame.frame_id,
            "image_path": image_path.to_string_lossy(),
        });
        let line = format!(
            "{}\n",
            serde_json::to_string(&req)
                .map_err(|e| format!("failed to serialize OCR request: {e}"))?
        );

        // Borrow the daemon only for individual operations so shutdown can
        // take ownership immediately when the global shutdown deadline fires.
        let write_result = {
            let d = self
                .daemon
                .as_mut()
                .ok_or_else(|| "daemon unexpectedly missing".to_string())?;
            d.stdin
                .write_all(line.as_bytes())
                .and_then(|_| d.stdin.flush())
        };
        if let Err(e) = write_result {
            self.stop_daemon("daemon stdin write/flush failed", DAEMON_ERROR_STOP_GRACE);
            return Err(format!("write to daemon stdin failed: {e}"));
        }

        let response_start = Instant::now();
        let response_line = loop {
            if let Some(deadline) = shutdown_deadline {
                if Instant::now() >= deadline {
                    self.stop_daemon(
                        "shutdown deadline while waiting for OCR response",
                        DAEMON_ERROR_STOP_GRACE,
                    );
                    return Err("ocr worker shutdown deadline reached".to_string());
                }
            }

            if response_start.elapsed() >= DAEMON_RESPONSE_TIMEOUT {
                self.stop_daemon("daemon response timeout", DAEMON_ERROR_STOP_GRACE);
                return Err(format!(
                    "daemon response timed out after {}s",
                    DAEMON_RESPONSE_TIMEOUT.as_secs()
                ));
            }

            let recv_result = {
                let d = self
                    .daemon
                    .as_mut()
                    .ok_or_else(|| "daemon unexpectedly missing".to_string())?;
                d.rx.recv_timeout(DAEMON_RESPONSE_POLL_INTERVAL)
            };

            match recv_result {
                Ok(line) => break line,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    self.stop_daemon("daemon stdout disconnected", DAEMON_ERROR_STOP_GRACE);
                    return Err("daemon stdout closed".to_string());
                }
            }
        };

        match parse_daemon_response(&frame.frame_id, &response_line) {
            Ok(hits) => Ok(hits),
            Err(e) if is_daemon_protocol_error(&e) => {
                self.stop_daemon("unexpected daemon protocol", DAEMON_ERROR_STOP_GRACE);
                Err(e)
            }
            Err(e) => Err(e),
        }
    }

    /// Resolve the actual image file path for a frame.
    fn resolve_image_path(&self, frame: &FrameFact) -> Result<PathBuf, String> {
        match frame.storage_kind.as_str() {
            "jpeg_sequence" => {
                // video_path is like "YYYY-MM-DD/HHMMSS/"
                // Frame index is derived from offset_ms (each frame ~1000ms apart)
                let frame_index = (frame.offset_ms / 1000) as u32 + 1; // 1-based
                let filename = format!("{:06}.jpg", frame_index);
                let path = self.videos_dir.join(&frame.video_path).join(&filename);
                if path.exists() {
                    Ok(path)
                } else {
                    Err(format!("JPEG frame not found: {}", path.display()))
                }
            }
            "mp4" => {
                // Extract a single frame from the MP4 at the given offset.
                // During recording, ffmpeg writes to a .tmp file; the final
                // .mp4 only exists after finalize_mp4 renames it. Try the
                // .tmp variant as a fallback so OCR can run mid-capture.
                let mp4_path = self.videos_dir.join(&frame.video_path);
                let mp4_path = if mp4_path.exists() {
                    mp4_path
                } else {
                    let tmp_path = mp4_path.with_extension("mp4.tmp");
                    if tmp_path.exists() {
                        tmp_path
                    } else {
                        return Err(format!("MP4 file not found: {}", mp4_path.display()));
                    }
                };

                let tmp_dir = std::env::temp_dir().join("cozmio_ocr");
                let _ = std::fs::create_dir_all(&tmp_dir);
                let tmp_path = tmp_dir.join(format!("{}.jpg", frame.frame_id));

                let offset_secs = frame.offset_ms as f64 / 1000.0;
                let mut ffmpeg_cmd = Command::new("ffmpeg");
                ffmpeg_cmd
                    .args([
                        "-y",
                        "-ss",
                        &offset_secs.to_string(),
                        "-i",
                        mp4_path.to_str().unwrap_or(""),
                        "-frames:v",
                        "1",
                        "-q:v",
                        "2",
                        tmp_path.to_str().unwrap_or(""),
                    ])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null());
                #[cfg(windows)]
                ffmpeg_cmd.creation_flags(CREATE_NO_WINDOW);
                let child = ffmpeg_cmd.spawn()
                    .map_err(|e| format!("ffmpeg failed to spawn: {e}"))?;

                let status = wait_with_timeout(child, FFMPEG_EXTRACT_TIMEOUT);
                let Some(status) = status else {
                    log::warn!(
                        "[OcrRunner] ffmpeg frame extraction timed out after {}s for frame {}",
                        FFMPEG_EXTRACT_TIMEOUT.as_secs(),
                        frame.frame_id
                    );
                    return capture_live_screenshot_to_temp(frame);
                };

                if !status.success() || !tmp_path.exists() {
                    // ffmpeg can't seek into a fragmented mp4 that's still
                    // being written. Fall back to a live screenshot.
                    return capture_live_screenshot_to_temp(frame);
                }

                Ok(tmp_path)
            }
            other => Err(format!("unknown storage_kind: {other}")),
        }
    }

}

impl Drop for OcrWorkerCore {
    fn drop(&mut self) {
        self.stop_daemon("worker core drop", Duration::from_millis(500));
    }
}

impl Drop for OcrRunner {
    fn drop(&mut self) {
        if self.worker.is_some() {
            let _ = self.flush_on_shutdown(DAEMON_STOP_GRACE);
        }
    }
}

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

        let job = match pop_next_worker_job(&queue, &status, &core.writer_tx) {
            Some(job) => job,
            None => {
                log::info!(
                    "[OcrRunner] worker thread exiting (shutdown requested or queue closed), processed={} frames total",
                    processed_count
                );
                return;
            }
        };

        processed_count += 1;
        let frame = job.frame;

        // ── Change detection: skip OCR if screen content hasn't changed ──
        let image_path = match job
            .image_path_override
            .clone()
            .map(Ok)
            .unwrap_or_else(|| core.resolve_image_path(&frame))
        {
            Ok(p) => p,
            Err(e) => {
                let runner_age = core.started_at.elapsed();
                if should_suppress_resolve_warn(&e, runner_age, OCR_STARTUP_GRACE) {
                    // First-segment race: capture started but the owning mp4
                    // segment hasn't been finalized yet. The frame_id will
                    // get re-attempted on a later capture tick once the
                    // segment rotates. Demote to trace so we don't spam
                    // one warn per second for the first ~60 s of every run.
                    log::trace!(
                        "[OcrRunner] image resolve deferred for {} during startup grace ({:.1}s elapsed): {e}",
                        frame.frame_id,
                        runner_age.as_secs_f64()
                    );
                } else {
                    log::warn!(
                        "[OcrRunner] image resolve failed for {}: {e}",
                        frame.frame_id
                    );
                }
                mark_frame_failed(&core.writer_tx, frame);
                if let Ok(mut s) = status.lock() {
                    s.failed += 1;
                    s.last_error = Some(e);
                }
                continue;
            }
        };

        let current_hash = compute_image_hash(&image_path);
        let is_duplicate = match (current_hash, core.prev_frame_hash) {
            (Some(cur), Some(prev)) => cur == prev,
            _ => false,
        };

        if is_duplicate {
            // Screen content unchanged — skip daemon call entirely.
            let mut done_frame = frame;
            done_frame.ocr_status = "done".to_string();
            let _ = core
                .writer_tx
                .send(WriteRequest::AppendFrames(vec![done_frame]));
            if let Ok(mut s) = status.lock() {
                s.skipped += 1;
            }
            continue;
        }

        // ── Content changed (or first frame) — run OCR via daemon ──
        let shutdown_deadline = queue.state.lock().unwrap().shutdown_deadline;
        // RP-3: Update daemon_pid in status after ensure_daemon runs inside run_ocr_on_image.
        // We peek at the daemon PID before the call so the health report reflects current state.
        if let Some(ref daemon) = core.daemon {
            if let Ok(mut s) = status.lock() {
                s.daemon_pid = Some(daemon.pid());
            }
        }
        match core.run_ocr_on_image(&frame, &image_path, shutdown_deadline) {
            Ok(hits) => {
                // Update hash only on successful OCR so a failed frame
                // doesn't poison the "last good" reference.
                core.prev_frame_hash = current_hash;
                let frame_id_for_log = frame.frame_id.clone();
                let hits_count = hits.len();
                let mut done_frame = frame;
                done_frame.ocr_status = "done".to_string();
                if let Err(e) = core
                    .writer_tx
                    .send(WriteRequest::AppendFrames(vec![done_frame]))
                {
                    log::warn!(
                        "[OcrRunner] AppendFrames(done) send failed for {}: {}",
                        frame_id_for_log,
                        e
                    );
                }
                if hits_count == 0 {
                    log::info!(
                        "[OcrRunner] hits empty for frame {} (OCR returned 0 boxes)",
                        frame_id_for_log
                    );
                } else if let Err(e) = core.writer_tx.send(WriteRequest::AppendOcrHits(hits)) {
                    log::warn!(
                        "[OcrRunner] AppendOcrHits send failed for frame {} ({} hits dropped): {}",
                        frame_id_for_log,
                        hits_count,
                        e
                    );
                } else {
                    log::debug!(
                        "[OcrRunner] AppendOcrHits sent for frame {} ({} hits)",
                        frame_id_for_log,
                        hits_count
                    );
                }
                if let Ok(mut s) = status.lock() {
                    s.completed += 1;
                    s.last_success_at_ms = Some(now_ms());
                    s.last_success_frame_id = Some(frame_id_for_log.clone());
                    s.ocr_hits_written += hits_count as u64;
                }
            }
            Err(e) => {
                let frame_id = frame.frame_id.clone();
                log::warn!("[OcrRunner] OCR failed for frame {frame_id}: {e}");
                mark_frame_failed(&core.writer_tx, frame);
                if let Ok(mut s) = status.lock() {
                    s.failed += 1;
                    s.last_error = Some(e);
                }
            }
        }
    }
}

fn pop_next_worker_job(
    queue: &Arc<OcrQueue>,
    status: &Arc<Mutex<OcrRunnerStatus>>,
    writer_tx: &mpsc::Sender<WriteRequest>,
) -> Option<OcrJob> {
    let mut state = queue.state.lock().unwrap();
    loop {
        if let Some(deadline) = state.shutdown_deadline {
            if Instant::now() >= deadline {
                let remaining: Vec<_> = state.pending.drain(..).collect();
                let remaining_count = remaining.len() as u64;
                if let Ok(mut s) = status.lock() {
                    s.queue_length = 0;
                    s.failed += remaining_count;
                    s.last_error = Some("ocr worker shutdown drain deadline reached".to_string());
                }
                drop(state);
                for job in remaining {
                    let frame = job.frame;
                    log::warn!(
                        "[OcrRunner] OCR skipped for frame {}: shutdown drain deadline reached",
                        frame.frame_id
                    );
                    mark_frame_failed(writer_tx, frame);
                }
                return None;
            }
        }

        if let Some(job) = state.pending.pop_front() {
            let queue_length = state.pending.len();
            if let Ok(mut s) = status.lock() {
                s.queue_length = queue_length;
            }
            return Some(job);
        }

        if state.shutdown_requested {
            return None;
        }

        state = queue
            .wake
            .wait_timeout(state, OCR_WORKER_POLL_INTERVAL)
            .unwrap()
            .0;
    }
}

/// Capture the current screen into an OCR-only temporary JPEG. This is used
/// at enqueue time for MP4-backed frames so OCR is not coupled to a segment
/// file that may still be in `.mp4.tmp` form.
fn capture_live_screenshot_to_temp(frame: &FrameFact) -> Result<PathBuf, String> {
    let tmp_dir = std::env::temp_dir().join("cozmio_ocr");
    let _ = std::fs::create_dir_all(&tmp_dir);
    let tmp_path = tmp_dir.join(format!("{}.jpg", frame.frame_id));

    let captured = cozmio_core::Screenshot::capture(0)
        .map_err(|e| format!("screenshot capture failed: {e:?}"))?;

    use base64::Engine;
    let png_bytes = base64::engine::general_purpose::STANDARD
        .decode(&captured.image_base64)
        .map_err(|e| format!("base64 decode failed: {e}"))?;

    let img = image::load_from_memory(&png_bytes).map_err(|e| format!("image decode: {e}"))?;
    let rgb = img.to_rgb8();

    let mut buf = std::io::BufWriter::new(
        std::fs::File::create(&tmp_path).map_err(|e| format!("file create: {e}"))?,
    );
    rgb.write_to(&mut buf, image::ImageFormat::Jpeg)
        .map_err(|e| format!("jpeg encode: {e}"))?;

    Ok(tmp_path)
}

/// Compute a 64-bit average hash of an image file for change detection.
///
/// Algorithm: resize to 8×8 grayscale → compute mean pixel value →
/// each bit = 1 if pixel > mean, 0 otherwise. Fast (~0.5ms for a 1080p JPEG)
/// and robust to JPEG compression noise.
fn compute_image_hash(path: &Path) -> Option<u64> {
    let img = image::open(path).ok()?;
    let gray = img
        .resize_exact(8, 8, image::imageops::FilterType::Nearest)
        .to_luma8();
    let pixels: Vec<u8> = gray.pixels().map(|p| p[0]).collect();
    let mean = pixels.iter().map(|&v| v as u64).sum::<u64>() / 64;
    let mut hash: u64 = 0;
    for (i, &px) in pixels.iter().enumerate() {
        if px as u64 > mean {
            hash |= 1u64 << i;
        }
    }
    Some(hash)
}

fn is_daemon_protocol_error(error: &str) -> bool {
    error.starts_with("daemon response not JSON") || error.starts_with("daemon protocol")
}

/// Pure predicate: is the resolve error a "MP4 file not found" produced by
/// `resolve_image_path` for an mp4-storage frame? Used by the worker loop
/// to decide whether the startup grace window should demote the message
/// to trace.
///
/// The error is constructed in `resolve_image_path` via
/// `format!("MP4 file not found: {}", ...)` so a `starts_with` check is
/// stable and exact.
fn is_mp4_not_found_error(error: &str) -> bool {
    error.starts_with("MP4 file not found")
}

/// Pure predicate: should the resolve-failure warning be demoted to trace?
///
/// Only demotes when both conditions hold:
///   - the runner has been up for less than `grace`
///   - the error is the specific "MP4 file not found" message
///
/// Any other resolve error (JPEG missing, unknown storage_kind, …) still
/// warns immediately because those are not racing the segment rotation.
fn should_suppress_resolve_warn(error: &str, runner_age: Duration, grace: Duration) -> bool {
    runner_age < grace && is_mp4_not_found_error(error)
}

fn mark_frame_failed(writer_tx: &mpsc::Sender<WriteRequest>, mut frame: FrameFact) {
    frame.ocr_status = "failed".to_string();
    let _ = writer_tx.send(WriteRequest::AppendFrames(vec![frame]));
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn parse_paddleocr_cli_output(frame_id: &str, json_str: &str) -> Result<Vec<OcrHitFact>, String> {
    let trimmed = json_str.trim();
    if trimmed.is_empty() || trimmed == "null" || trimmed == "[]" {
        return Ok(Vec::new());
    }

    let entries: Vec<serde_json::Value> =
        serde_json::from_str(trimmed).map_err(|e| format!("JSON parse error: {e}"))?;

    let mut hits = Vec::new();
    for val in entries {
        let arr = match val.as_array() {
            Some(a) if a.len() >= 2 => a,
            _ => continue,
        };
        let quad_val = match arr[0].as_array() {
            Some(q) if q.len() >= 4 => q,
            _ => continue,
        };
        let mut quad = [[0i32; 2]; 4];
        let mut quad_ok = true;
        for (i, point) in quad_val.iter().enumerate().take(4) {
            let pt = match point.as_array() {
                Some(p) if p.len() >= 2 => p,
                _ => {
                    quad_ok = false;
                    break;
                }
            };
            let x = match pt[0].as_f64() {
                Some(v) => v,
                None => {
                    quad_ok = false;
                    break;
                }
            };
            let y = match pt[1].as_f64() {
                Some(v) => v,
                None => {
                    quad_ok = false;
                    break;
                }
            };
            quad[i] = [x.round() as i32, y.round() as i32];
        }
        if !quad_ok {
            continue;
        }
        let text_conf = match arr[1].as_array() {
            Some(tc) if tc.len() >= 2 => tc,
            _ => continue,
        };
        let text = match text_conf[0].as_str() {
            Some(s) => s.to_string(),
            None => continue,
        };
        let confidence = match text_conf[1].as_f64() {
            Some(c) => c,
            None => continue,
        };
        let (l, t, r, b) = polys_to_bbox(&quad);
        hits.push(OcrHitFact {
            frame_id: frame_id.to_string(),
            text,
            bbox_x1: l,
            bbox_y1: t,
            bbox_x2: r,
            bbox_y2: b,
            confidence,
        });
    }
    Ok(hits)
}

/// Parse a single line of daemon stdout into `Vec<OcrHitFact>`.
///
/// Expected shape:
/// ```json
/// {"frame_id":"...","ok":true,"hits":[
///   {"text":"...","score":0.95,"poly":[[x,y],[x,y],[x,y],[x,y]]},
///   ...
/// ]}
/// ```
/// Or on per-frame failure:
/// ```json
/// {"frame_id":"...","ok":false,"error":"..."}
/// ```
fn parse_daemon_response(frame_id: &str, line: &str) -> Result<Vec<OcrHitFact>, String> {
    let v: serde_json::Value = serde_json::from_str(line.trim())
        .map_err(|e| format!("daemon response not JSON ({e}): {line}"))?;

    if let Some(response_frame_id) = v.get("frame_id").and_then(|x| x.as_str()) {
        if response_frame_id != frame_id {
            return Err(format!(
                "daemon protocol frame_id mismatch: expected {frame_id}, got {response_frame_id}"
            ));
        }
    }

    let ok = v.get("ok").and_then(|x| x.as_bool()).unwrap_or(false);
    if !ok {
        let err = v
            .get("error")
            .and_then(|x| x.as_str())
            .unwrap_or("unknown daemon error");
        return Err(format!("daemon: {err}"));
    }

    let hits_val = match v.get("hits").and_then(|x| x.as_array()) {
        Some(a) => a,
        None => return Ok(Vec::new()),
    };

    let mut hits = Vec::with_capacity(hits_val.len());
    for h in hits_val {
        let text = match h.get("text").and_then(|x| x.as_str()) {
            Some(s) => s.to_string(),
            None => continue,
        };
        let score = match h.get("score").and_then(|x| x.as_f64()) {
            Some(s) => s,
            None => continue,
        };
        let poly_val = match h.get("poly").and_then(|x| x.as_array()) {
            Some(p) if p.len() >= 4 => p,
            _ => continue,
        };
        let mut poly = [[0i32; 2]; 4];
        let mut poly_ok = true;
        for (i, pt) in poly_val.iter().enumerate().take(4) {
            let arr = match pt.as_array() {
                Some(a) if a.len() >= 2 => a,
                _ => {
                    poly_ok = false;
                    break;
                }
            };
            let x = match arr[0].as_f64() {
                Some(v) => v,
                None => {
                    poly_ok = false;
                    break;
                }
            };
            let y = match arr[1].as_f64() {
                Some(v) => v,
                None => {
                    poly_ok = false;
                    break;
                }
            };
            poly[i] = [x.round() as i32, y.round() as i32];
        }
        if !poly_ok {
            continue;
        }
        let (l, t, r, b) = polys_to_bbox(&poly);
        hits.push(OcrHitFact {
            frame_id: frame_id.to_string(),
            text,
            bbox_x1: l,
            bbox_y1: t,
            bbox_x2: r,
            bbox_y2: b,
            confidence: score,
        });
    }
    Ok(hits)
}

/// Convert a 4-corner polygon to its axis-aligned tight bounding box.
///
/// Returns `(left, top, right, bottom)`.
///
/// Operates on the daemon's `[[x,y]*4]` shape. Identical math to the
/// legacy CLI's quad→bbox conversion.
fn polys_to_bbox(poly: &[[i32; 2]; 4]) -> (i32, i32, i32, i32) {
    let mut min_x = i32::MAX;
    let mut min_y = i32::MAX;
    let mut max_x = i32::MIN;
    let mut max_y = i32::MIN;
    for [x, y] in poly {
        if *x < min_x {
            min_x = *x;
        }
        if *y < min_y {
            min_y = *y;
        }
        if *x > max_x {
            max_x = *x;
        }
        if *y > max_y {
            max_y = *y;
        }
    }
    (min_x, min_y, max_x, max_y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen_memory::types::FrameFact;

    fn make_test_frame(storage_kind: &str, video_path: &str, offset_ms: i64) -> FrameFact {
        make_test_frame_with_id("test_frame_001", storage_kind, video_path, offset_ms)
    }

    fn make_test_frame_with_id(
        frame_id: &str,
        storage_kind: &str,
        video_path: &str,
        offset_ms: i64,
    ) -> FrameFact {
        FrameFact {
            frame_id: frame_id.to_string(),
            timestamp_ms: 1000,
            video_path: video_path.to_string(),
            offset_ms,
            segment_id: "seg_000".to_string(),
            window_event_id: None,
            ocr_status: "pending".to_string(),
            storage_kind: storage_kind.to_string(),
        }
    }

    fn runner_for_test(
        videos_dir: PathBuf,
        writer_tx: mpsc::Sender<WriteRequest>,
        available: bool,
    ) -> OcrRunner {
        OcrRunner {
            videos_dir,
            writer_tx,
            python_path: available.then(|| PathBuf::from("/fake/python")),
            script_path: available.then(|| PathBuf::from("/fake/paddle_ocr_daemon.py")),
            backend_config: OcrBackendConfig::default(),
            queue: Arc::new(OcrQueue::default()),
            status: Arc::new(Mutex::new(OcrRunnerStatus::from_backend_config(
                &OcrBackendConfig::default(),
            ))),
            worker: None,
            worker_done_rx: None,
        }
    }

    #[test]
    fn enqueue_marks_frame_failed_when_ocr_unavailable() {
        let (tx, rx) = crate::screen_memory::storage::writer::create_writer_channel();
        let tmp = tempfile::tempdir().unwrap();

        let mut runner = runner_for_test(tmp.path().to_path_buf(), tx, false);

        let frame = make_test_frame("jpeg_sequence", "2026-05-21/120000/", 5000);
        runner.enqueue(frame);

        // Should not be in pending
        assert_eq!(runner.pending_count(), 0);

        // Should have sent a "failed" frame via the writer
        drop(runner); // Drop runner to close sender
        let msg = rx.recv().unwrap();
        match msg {
            WriteRequest::AppendFrames(frames) => {
                assert_eq!(frames.len(), 1);
                assert_eq!(frames[0].ocr_status, "failed");
            }
            _ => panic!("expected AppendFrames"),
        }
    }

    #[test]
    fn enqueue_defers_frame_when_ocr_available() {
        let (tx, _rx) = crate::screen_memory::storage::writer::create_writer_channel();
        let tmp = tempfile::tempdir().unwrap();

        let mut runner = runner_for_test(tmp.path().to_path_buf(), tx, true);

        let frame = make_test_frame("jpeg_sequence", "2026-05-21/120000/", 5000);
        runner.enqueue(frame);

        assert_eq!(runner.pending_count(), 1);
    }

    #[test]
    fn enqueue_drops_oldest_when_queue_is_full() {
        let (tx, rx) = crate::screen_memory::storage::writer::create_writer_channel();
        let tmp = tempfile::tempdir().unwrap();
        let mut runner = runner_for_test(tmp.path().to_path_buf(), tx, true);

        for i in 0..=OCR_QUEUE_CAPACITY {
            runner.enqueue(make_test_frame_with_id(
                &format!("frame_{i:03}"),
                "jpeg_sequence",
                "2026-05-21/120000/",
                i as i64 * 1000,
            ));
        }

        assert_eq!(runner.pending_count(), OCR_QUEUE_CAPACITY);
        let status = runner.status();
        assert_eq!(status.total_enqueued, (OCR_QUEUE_CAPACITY + 1) as u64);
        assert_eq!(status.dropped_due_queue_full, 1);
        assert_eq!(status.failed, 1);

        let msg = rx.recv().unwrap();
        match msg {
            WriteRequest::AppendFrames(frames) => {
                assert_eq!(frames.len(), 1);
                assert_eq!(frames[0].frame_id, "frame_000");
                assert_eq!(frames[0].ocr_status, "failed");
            }
            _ => panic!("expected AppendFrames"),
        }
    }

    #[test]
    fn enqueue_stays_non_blocking_with_full_queue() {
        let (tx, _rx) = crate::screen_memory::storage::writer::create_writer_channel();
        let tmp = tempfile::tempdir().unwrap();
        let mut runner = runner_for_test(tmp.path().to_path_buf(), tx, true);

        let start = Instant::now();
        for i in 0..500 {
            runner.enqueue(make_test_frame_with_id(
                &format!("frame_{i:03}"),
                "jpeg_sequence",
                "2026-05-21/120000/",
                i as i64 * 1000,
            ));
        }

        assert!(
            start.elapsed() < Duration::from_millis(100),
            "enqueue should only push/drop queue entries, not run OCR"
        );
        assert_eq!(runner.pending_count(), OCR_QUEUE_CAPACITY);
    }

    #[test]
    fn poly_to_bbox_axis_aligned() {
        // Quad with rotation; bbox must be the axis-aligned tight rectangle.
        let poly = [[100, 50], [200, 60], [195, 90], [95, 80]];
        let (l, t, r, b) = polys_to_bbox(&poly);
        assert_eq!(l, 95);
        assert_eq!(t, 50);
        assert_eq!(r, 200);
        assert_eq!(b, 90);
    }

    #[test]
    fn parse_daemon_response_ok_with_hits() {
        let line = r#"{"frame_id":"f1","ok":true,"hits":[
            {"text":"Hello","score":0.95,"poly":[[10,20],[200,20],[200,50],[10,50]]},
            {"text":"World","score":0.88,"poly":[[10,60],[300,60],[300,90],[10,90]]}
        ]}"#;
        let hits = parse_daemon_response("f1", line).unwrap();
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].frame_id, "f1");
        assert_eq!(hits[0].text, "Hello");
        assert_eq!(hits[0].bbox_x1, 10);
        assert_eq!(hits[0].bbox_y1, 20);
        assert_eq!(hits[0].bbox_x2, 200);
        assert_eq!(hits[0].bbox_y2, 50);
        assert!((hits[0].confidence - 0.95).abs() < 1e-6);

        assert_eq!(hits[1].text, "World");
        assert_eq!(hits[1].bbox_x1, 10);
        assert_eq!(hits[1].bbox_y2, 90);
    }

    #[test]
    fn parse_daemon_response_ok_empty_hits() {
        let line = r#"{"frame_id":"f1","ok":true,"hits":[]}"#;
        let hits = parse_daemon_response("f1", line).unwrap();
        assert!(hits.is_empty());
    }

    #[test]
    fn parse_daemon_response_error_propagates() {
        let line = r#"{"frame_id":"f1","ok":false,"error":"boom"}"#;
        let err = parse_daemon_response("f1", line).unwrap_err();
        assert!(err.contains("boom"));
    }

    #[cfg(windows)]
    fn spawn_long_running_child() -> Child {
        Command::new("cmd")
            .args(["/C", "ping -n 6 127.0.0.1 >NUL"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    }

    #[cfg(not(windows))]
    fn spawn_long_running_child() -> Child {
        Command::new("sh")
            .args(["-c", "sleep 5"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    }

    #[test]
    fn wait_with_timeout_kills_long_running_child() {
        let start = Instant::now();
        let status = wait_with_timeout(spawn_long_running_child(), Duration::from_millis(100));

        assert!(status.is_none());
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "wait_with_timeout should kill and wait promptly"
        );
    }
    #[test]
    fn daemon_shutdown_kills_and_reaps_long_running_child() {
        let mut child = spawn_long_running_child();
        let stdin = child.stdin.take().unwrap();
        let (_tx, rx) = mpsc::channel();
        let daemon = DaemonHandle { child, stdin, rx };

        let start = Instant::now();
        let exited_gracefully = daemon.shutdown("test timeout", Duration::from_millis(100));

        assert!(!exited_gracefully);
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "daemon shutdown helper should kill and wait promptly"
        );
    }

    #[test]
    fn parse_daemon_response_rejects_mismatched_frame_id() {
        let line = r#"{"frame_id":"other","ok":true,"hits":[]}"#;
        let err = parse_daemon_response("expected", line).unwrap_err();
        assert!(err.contains("frame_id mismatch"));
        assert!(is_daemon_protocol_error(&err));
    }

    #[test]
    fn find_paddleocr_does_not_panic() {
        // Whether paddleocr is on this machine or not, the probe must
        // never panic. Result is non-deterministic across machines.
        let _ = find_paddleocr();
    }

    #[test]
    fn runtime_candidate_requires_python_and_daemon_script() {
        let tmp = tempfile::tempdir().unwrap();
        let runtime_dir = tmp.path().join(OCR_RUNTIME_DIR_NAME);
        std::fs::create_dir_all(&runtime_dir).unwrap();

        let mut candidates = Vec::new();
        push_runtime_candidate(
            &mut candidates,
            runtime_dir.clone(),
            "test-runtime",
            OcrBackendConfig::gpu(),
        );
        assert!(candidates.is_empty());

        #[cfg(windows)]
        let python = runtime_dir.join("python.exe");
        #[cfg(not(windows))]
        let python = runtime_dir.join("bin").join("python");
        if let Some(parent) = python.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&python, "").unwrap();
        std::fs::write(runtime_dir.join(DAEMON_SCRIPT_NAME), "").unwrap();

        push_runtime_candidate(
            &mut candidates,
            runtime_dir,
            "test-runtime",
            OcrBackendConfig::gpu(),
        );
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].source, "test-runtime");
    }

    #[test]
    fn is_mp4_not_found_error_matches_resolve_format() {
        // Must match the exact prefix produced by resolve_image_path so the
        // grace gate doesn't accidentally swallow other errors.
        assert!(is_mp4_not_found_error(
            "MP4 file not found: D:/data/videos/2026-05-25/013829.mp4"
        ));
        assert!(!is_mp4_not_found_error(
            "JPEG frame not found: D:/data/videos/2026-05-21/120000/000005.jpg"
        ));
        assert!(!is_mp4_not_found_error("unknown storage_kind: weird"));
    }

    #[test]
    fn should_suppress_resolve_warn_demotes_mp4_during_grace() {
        // Within the grace window, MP4-not-found is the expected race
        // condition (capture started, first segment still recording).
        assert!(should_suppress_resolve_warn(
            "MP4 file not found: D:/data/videos/2026-05-25/013829.mp4",
            Duration::from_secs(5),
            OCR_STARTUP_GRACE,
        ));
        // Same error after the grace window MUST warn — this is the
        // "real regression" signal we want to keep.
        assert!(!should_suppress_resolve_warn(
            "MP4 file not found: D:/data/videos/2026-05-25/013829.mp4",
            OCR_STARTUP_GRACE + Duration::from_secs(1),
            OCR_STARTUP_GRACE,
        ));
        // Exactly at the boundary the warn fires (closed upper bound).
        assert!(!should_suppress_resolve_warn(
            "MP4 file not found: anywhere",
            OCR_STARTUP_GRACE,
            OCR_STARTUP_GRACE,
        ));
    }

    #[test]
    fn should_suppress_resolve_warn_does_not_swallow_other_errors() {
        // JPEG-not-found and unknown-storage_kind are NOT segment-rotation
        // races. They MUST still warn even during the grace window so a
        // real bug surfaces immediately.
        assert!(!should_suppress_resolve_warn(
            "JPEG frame not found: D:/data/videos/2026-05-21/120000/000005.jpg",
            Duration::from_secs(5),
            OCR_STARTUP_GRACE,
        ));
        assert!(!should_suppress_resolve_warn(
            "unknown storage_kind: weird",
            Duration::from_secs(5),
            OCR_STARTUP_GRACE,
        ));
    }
}
