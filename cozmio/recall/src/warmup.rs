//! Startup hooks for the recall agent.
//!
//! These functions are used by src-tauri during service startup.
//! They were originally in `session.rs` but are extracted here so they
//! can compile without the full session infrastructure.
//!
//! The Ollama lifecycle is managed here:
//!   1. Probe: HTTP ping to check if Ollama is already running
//!   2. Start: spawn the Ollama process if not running
//!   3. Wait: poll until Ollama responds (with timeout)
//!   4. Warmup: send a lightweight request to force model loading

use cozmio_context::config::Config;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Maximum time to wait for Ollama to become responsive after starting.
const OLLAMA_STARTUP_TIMEOUT_SECS: u64 = 120;

/// Interval between readiness probes while waiting for Ollama.
const OLLAMA_PROBE_INTERVAL_SECS: u64 = 3;

/// Maximum time to wait for a single HTTP probe response.
const OLLAMA_PROBE_TIMEOUT_SECS: u64 = 5;

/// Probe Ollama by pinging the `/api/tags` endpoint.
///
/// Returns `Ok(())` if Ollama is responding, `Err` with a description
/// if it is not.
async fn probe_ollama(endpoint: &str) -> Result<(), String> {
    let url = format!("{}/api/tags", endpoint.trim_end_matches('/'));
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(OLLAMA_PROBE_TIMEOUT_SECS))
        .build()
        .map_err(|e| format!("http client build failed: {e}"))?;
    let resp = client.get(&url).send().await;
    match resp {
        Ok(r) if r.status().is_success() => Ok(()),
        Ok(r) => Err(format!("ollama returned status {}", r.status())),
        Err(e) => Err(format!("ollama probe failed: {e}")),
    }
}

/// Find the Ollama executable on the system.
///
/// Checks `COZMIO_OLLAMA_EXECUTABLE` env var first, then searches PATH
/// for `ollama` / `ollama.exe`.
fn find_ollama_executable() -> Option<PathBuf> {
    // 1. Explicit path via env var
    if let Ok(path) = std::env::var("COZMIO_OLLAMA_EXECUTABLE") {
        let p = PathBuf::from(&path);
        if p.exists() {
            log::info!("[ollama_lifecycle] using COZMIO_OLLAMA_EXECUTABLE={}", path);
            return Some(p);
        }
    }
    // 2. Search PATH
    let names = if cfg!(windows) {
        vec!["ollama.exe", "ollama.cmd", "ollama"]
    } else {
        vec!["ollama"]
    };
    if let Ok(path_var) = std::env::var("PATH") {
        let separator = if cfg!(windows) { ';' } else { ':' };
        for dir in path_var.split(separator) {
            for name in &names {
                let candidate = PathBuf::from(dir).join(name);
                if candidate.exists() {
                    return Some(candidate);
                }
            }
        }
    }
    // 3. Windows-specific: check default install location
    if cfg!(windows) {
        let default = PathBuf::from(
            std::env::var("LOCALAPPDATA")
                .unwrap_or_else(|_| String::from("C:\\Users\\Default\\AppData\\Local")),
        )
        .join("Programs")
        .join("Ollama");
        for name in &names {
            let candidate = default.join(name);
            if candidate.exists() {
                log::info!(
                    "[ollama_lifecycle] found ollama at default install: {}",
                    candidate.display()
                );
                return Some(candidate);
            }
        }
        // Also check for ollama app binary in lib/ subdirectory
        let lib_bin = default.join("lib").join("ollama");
        if lib_bin.exists() {
            log::info!(
                "[ollama_lifecycle] found ollama lib runner: {}",
                lib_bin.display()
            );
            return Some(lib_bin);
        }
    }
    None
}

/// Start Ollama process if it is not already running.
///
/// This is a controlled launch — the process is spawned with
/// `CREATE_NO_WINDOW` on Windows, and we log the PID for tracking.
/// Unlike the old `summon()` which detached the child immediately,
/// this function waits for the process to become responsive before
/// returning.
pub async fn ensure_ollama_running(endpoint: &str) -> Result<(), String> {
    // Step 1: Check if already running
    match probe_ollama(endpoint).await {
        Ok(()) => {
            log::info!("[ollama_lifecycle] ollama already running at {}", endpoint);
            return Ok(());
        }
        Err(e) => {
            log::info!(
                "[ollama_lifecycle] ollama not responding ({}), will attempt to start",
                e
            );
        }
    }

    // Step 2: Find executable
    let executable = find_ollama_executable().ok_or_else(|| {
        String::from(
            "ollama endpoint not responding and executable not found in PATH \
             or COZMIO_OLLAMA_EXECUTABLE",
        )
    })?;

    // Step 3: Spawn process
    log::info!(
        "[ollama_lifecycle] starting ollama from: {}",
        executable.display()
    );
    let mut cmd = Command::new(&executable);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let child = cmd.spawn().map_err(|e| {
        format!(
            "failed to spawn ollama executable {}: {e}",
            executable.display()
        )
    })?;
    let pid = child.id();
    log::info!("[ollama_lifecycle] ollama process spawned (pid={pid})");

    // Intentionally detach — we do NOT hold the Child handle because:
    // - Ollama daemonizes itself (forks a background runner)
    // - Holding the handle would prevent this process from exiting cleanly
    // - We track liveness via HTTP probes instead
    drop(child);

    // Step 4: Wait for Ollama to become responsive
    let start = Instant::now();
    let timeout = Duration::from_secs(OLLAMA_STARTUP_TIMEOUT_SECS);
    let probe_interval = Duration::from_secs(OLLAMA_PROBE_INTERVAL_SECS);

    loop {
        match probe_ollama(endpoint).await {
            Ok(()) => {
                let elapsed = start.elapsed();
                log::info!(
                    "[ollama_lifecycle] ollama ready after {:.1}s (pid={pid})",
                    elapsed.as_secs_f64(),
                );
                return Ok(());
            }
            Err(e) => {
                let elapsed = start.elapsed();
                if elapsed >= timeout {
                    return Err(format!(
                        "ollama did not become responsive within {}s \
                         (last probe: {e}, pid={pid})",
                        OLLAMA_STARTUP_TIMEOUT_SECS,
                    ));
                }
                log::debug!(
                    "[ollama_lifecycle] waiting for ollama... ({:.0}s elapsed, last: {e})",
                    elapsed.as_secs_f64(),
                );
                tokio::time::sleep(probe_interval).await;
            }
        }
    }
}

/// Warmup ollama by sending a lightweight request to force model loading.
///
/// Does not create a session, does not write trace JSONL, does not touch
/// the global SESSIONS map. It pokes the provider directly.
///
/// Before warming up, ensures Ollama is actually running. If Ollama
/// is not responding, attempts to start it and waits for readiness.
pub async fn warmup_ollama(config: Config) {
    let router = match cozmio_context::model_router::AgentModelRouter::new(&config) {
        Ok(r) => r,
        Err(e) => {
            log::warn!("[recall_agent::warmup] route validation failed: {}", e);
            return;
        }
    };
    let snapshot = match router.resolve("recall_agent") {
        Some(s) => s.clone(),
        None => {
            log::warn!("[recall_agent::warmup] no route found for recall_agent");
            return;
        }
    };
    if snapshot.provider_type != "ollama" {
        log::info!(
            "[recall_agent::warmup] skipping warmup for provider_type={}",
            snapshot.provider_type
        );
        return;
    }

    // Ensure Ollama is running before attempting warmup
    if let Err(e) = ensure_ollama_running(&snapshot.endpoint).await {
        log::warn!(
            "[recall_agent::warmup] ollama not available, skipping warmup: {}",
            e
        );
        return;
    }

    let coordinator = cozmio_context::model_coordinator::model_call_coordinator();
    let class = cozmio_context::model_coordinator::classify_request_source("warmup", false);

    log::info!(
        "[recall_agent::warmup] acquiring model slot for warmup: model={} endpoint={}",
        snapshot.model,
        snapshot.endpoint
    );
    let _wait_start = chrono::Utc::now();
    let wait_start_instant = std::time::Instant::now();
    let _permit = match coordinator.acquire(class) {
        Ok(p) => p,
        Err(e) => {
            log::warn!("[recall_agent::warmup] coordinator acquire failed: {}", e);
            return;
        }
    };
    let wait_ms = wait_start_instant.elapsed().as_millis() as u64;
    log::info!(
        "[recall_agent::warmup] model_slot_acquired wait_ms={}",
        wait_ms
    );

    let warmup_timeout = std::cmp::min(snapshot.timeout_secs, 120);

    let warmup_req = serde_json::json!({
        "model": snapshot.model,
        "messages": [{"role": "user", "content": "warmup"}],
        "stream": true,
        "tools": [],
        "options": {
            "temperature": 0.1,
            "num_predict": 16,
            "num_ctx": 4096
        }
    });

    let http_client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(warmup_timeout))
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            log::warn!("[recall_agent::warmup] http client build failed: {}", e);
            return;
        }
    };

    let warmup_url = format!("{}/api/chat", snapshot.endpoint.trim_end_matches('/'));
    log::info!(
        "[recall_agent::warmup] sending warmup request to {} model={}",
        warmup_url,
        snapshot.model
    );

    let resp = http_client.post(&warmup_url).json(&warmup_req).send().await;

    match resp {
        Ok(r) => {
            log::info!(
                "[recall_agent::warmup] warmup complete: status={} model={}",
                r.status(),
                snapshot.model
            );
        }
        Err(e) => {
            log::warn!("[recall_agent::warmup] warmup request failed: {}", e);
        }
    }
}

/// Start the idle extraction scheduler.
///
/// The full extraction scheduler depends on the session infrastructure
/// (RecallSession, SESSIONS global). This stub logs a notice so the
/// startup path compiles; the real scheduler activates when the session
/// module is migrated from the `untranslated` feature gate.
pub fn start_extraction_scheduler() {
    log::info!(
        "[extraction_scheduler] stub: full scheduler requires session module (untranslated)"
    );
}
