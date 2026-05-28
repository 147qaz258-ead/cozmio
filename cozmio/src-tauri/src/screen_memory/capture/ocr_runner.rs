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

/// When the pending queue exceeds this fraction of OCR_QUEUE_CAPACITY, new
/// frames are skipped immediately instead of enqueueing. This prevents
/// unbounded queue growth when OCR throughput < capture rate (e.g. 1080p at
/// ~0.55 Hz vs 1 Hz capture). At 120 capacity, threshold = 60 frames.
const OCR_SKIP_THRESHOLD_NUM: usize = 1;
const OCR_SKIP_THRESHOLD_DEN: usize = 2; // 50% of capacity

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

fn find_ocr_backend_candidate() -> Option<OcrBackendCandidate> {
    let candidates = build_ocr_backend_candidates();
    let mut seen = Vec::<(PathBuf, PathBuf)>::new();

    for candidate in candidates {
        let key = (candidate.python_path.clone(), candidate.script_path.clone());
        if seen.iter().any(|existing| existing == &key) {
            continue;
        }
        seen.push(key);

        match probe_python_ocr_backend(&candidate) {
            Ok(()) => {
                log::info!(
                    "[OcrRunner] selected OCR backend source={} python={} script={} backend_id={} device={}",
                    candidate.source,
                    candidate.python_path.display(),
                    candidate.script_path.display(),
                    candidate.backend_config.backend_id,
                    candidate.backend_config.device
                );
                log::info!(
                    "[OcrRunner] OCR backend mode: device={} (single-GPU policy: enable --features ocr_gpu only on >=8 GiB VRAM hardware)",
                    candidate.backend_config.device
                );
                return Some(candidate);
            }
            Err(reason) => {
                log::warn!(
                    "[OcrRunner] OCR backend probe failed source={} python={} script={}: {}",
                    candidate.source,
                    candidate.python_path.display(),
                    candidate.script_path.display(),
                    reason
                );
            }
        }
    }

    None
}

fn build_ocr_backend_candidates() -> Vec<OcrBackendCandidate> {
    let mut candidates = Vec::new();

    if let Ok(dir) = std::env::var("COZMIO_OCR_RUNTIME_DIR") {
        push_runtime_candidate(
            &mut candidates,
            PathBuf::from(dir),
            "env:COZMIO_OCR_RUNTIME_DIR",
            {
                #[cfg(feature = "ocr_gpu")]
                {
                    OcrBackendConfig::gpu()
                }
                #[cfg(not(feature = "ocr_gpu"))]
                {
                    OcrBackendConfig::cpu_safe()
                }
            },
        );
    }

    if let Ok(dir) = std::env::var("COZMIO_BUNDLED_OCR_RUNTIME_DIR") {
        push_runtime_candidate(
            &mut candidates,
            PathBuf::from(dir),
            "tauri-resource",
            {
                #[cfg(feature = "ocr_gpu")]
                {
                    OcrBackendConfig::gpu()
                }
                #[cfg(not(feature = "ocr_gpu"))]
                {
                    OcrBackendConfig::cpu_safe()
                }
            },
        );
    }

    if let Some(dir) = default_app_data_ocr_runtime_dir() {
        push_runtime_candidate(&mut candidates, dir, "app-data", {
            #[cfg(feature = "ocr_gpu")]
            {
                OcrBackendConfig::gpu()
            }
            #[cfg(not(feature = "ocr_gpu"))]
            {
                OcrBackendConfig::cpu_safe()
            }
        });
    }

    for dir in infer_near_exe_ocr_runtime_dirs() {
        push_runtime_candidate(&mut candidates, dir, "near-exe", {
            #[cfg(feature = "ocr_gpu")]
            {
                OcrBackendConfig::gpu()
            }
            #[cfg(not(feature = "ocr_gpu"))]
            {
                OcrBackendConfig::cpu_safe()
            }
        });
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
            candidates.push(OcrBackendCandidate {
                python_path: p,
                script_path: script.clone(),
                backend_config: {
                    #[cfg(feature = "ocr_gpu")]
                    {
                        OcrBackendConfig::gpu()
                    }
                    #[cfg(not(feature = "ocr_gpu"))]
                    {
                        OcrBackendConfig::cpu_safe()
                    }
                },
                source: "dev:gpu_python_path_file".to_string(),
            });
        }

        if let Some(p) = default_uv_gpu_python_path() {
            candidates.push(OcrBackendCandidate {
                python_path: p,
                script_path: script.clone(),
                backend_config: {
                    #[cfg(feature = "ocr_gpu")]
                    {
                        OcrBackendConfig::gpu()
                    }
                    #[cfg(not(feature = "ocr_gpu"))]
                    {
                        OcrBackendConfig::cpu_safe()
                    }
                },
                source: "dev:verification_venv_gpu".to_string(),
            });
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
        }
    }
}

#[derive(Default)]
struct OcrQueueState {
    pending: VecDeque<FrameFact>,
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
        let backend = find_ocr_backend_candidate();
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

        Self {
            videos_dir,
            writer_tx,
            python_path,
            script_path,
            backend_config,
            queue: Arc::new(OcrQueue::default()),
            status: Arc::new(Mutex::new(OcrRunnerStatus::default())),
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

        let frame_id_for_log = frame.frame_id.clone();
        let mut dropped = None;
        let queue_len = {
            let mut state = self.queue.state.lock().unwrap();
            if state.shutdown_requested {
                frame.ocr_status = "failed".to_string();
                dropped = Some(frame);
                state.pending.len()
            } else if state.pending.len() >= skip_threshold {
                // Queue is building up (OCR throughput < capture rate).
                // Skip this frame immediately to avoid unbounded backlog.
                frame.ocr_status = "skipped".to_string();
                let _ = self.writer_tx.send(WriteRequest::AppendFrames(vec![frame]));
                if let Ok(mut s) = self.status.lock() {
                    s.skipped += 1;
                    s.queue_length = state.pending.len();
                }
                state.pending.len()
            } else {
                if state.pending.len() >= OCR_QUEUE_CAPACITY {
                    dropped = state.pending.pop_front();
                }
                state.pending.push_back(frame);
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

        if let Some(mut dropped_frame) = dropped {
            dropped_frame.ocr_status = "failed".to_string();
            log::warn!(
                "[OcrRunner] dropping pending OCR job for frame {}: queue full or shutting down",
                dropped_frame.frame_id
            );
            let _ = self
                .writer_tx
                .send(WriteRequest::AppendFrames(vec![dropped_frame]));
            if let Ok(mut status) = self.status.lock() {
                status.failed += 1;
                status.dropped_due_queue_full += 1;
                status.last_error = Some("pending OCR queue full; dropped oldest job".to_string());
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

impl OcrWorkerCore {
    /// Ensure a live daemon is available; (re)spawn one if not.
    ///
    /// On every call we check `child.try_wait()`:
    /// - `Ok(None)` → still running, reuse.
    /// - `Ok(Some(_))` or `Err(_)` → dead/unknown, drop and respawn.
    ///
    /// Spawn writes models to disk on first run, so we wait up to
    /// `DAEMON_READY_TIMEOUT` for the daemon's "READY" line on stdout.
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
    fn run_ocr_on_frame(
        &mut self,
        frame: &FrameFact,
        shutdown_deadline: Option<Instant>,
    ) -> Result<Vec<OcrHitFact>, String> {
        if let Some(deadline) = shutdown_deadline {
            if Instant::now() >= deadline {
                self.stop_daemon("shutdown deadline before OCR", DAEMON_ERROR_STOP_GRACE);
                return Err("ocr worker shutdown deadline reached".to_string());
            }
        }

        self.ensure_daemon()?;
        let image_path = self.resolve_image_path(frame)?;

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
                    return self.capture_live_screenshot(frame);
                };

                if !status.success() || !tmp_path.exists() {
                    // ffmpeg can't seek into a fragmented mp4 that's still
                    // being written. Fall back to a live screenshot.
                    return self.capture_live_screenshot(frame);
                }

                Ok(tmp_path)
            }
            other => Err(format!("unknown storage_kind: {other}")),
        }
    }

    /// Fallback: take a live screenshot and save as JPEG for OCR.
    /// Used when ffmpeg can't extract from a fragmented mp4 mid-recording.
    fn capture_live_screenshot(&self, frame: &FrameFact) -> Result<PathBuf, String> {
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
        let image_path = match core.resolve_image_path(&frame) {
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
        match core.run_ocr_on_frame(&frame, shutdown_deadline) {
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

fn pop_next_worker_frame(
    queue: &Arc<OcrQueue>,
    status: &Arc<Mutex<OcrRunnerStatus>>,
    writer_tx: &mpsc::Sender<WriteRequest>,
) -> Option<FrameFact> {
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
                for frame in remaining {
                    log::warn!(
                        "[OcrRunner] OCR skipped for frame {}: shutdown drain deadline reached",
                        frame.frame_id
                    );
                    mark_frame_failed(writer_tx, frame);
                }
                return None;
            }
        }

        if let Some(frame) = state.pending.pop_front() {
            let queue_length = state.pending.len();
            if let Ok(mut s) = status.lock() {
                s.queue_length = queue_length;
            }
            return Some(frame);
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
            status: Arc::new(Mutex::new(OcrRunnerStatus::default())),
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
