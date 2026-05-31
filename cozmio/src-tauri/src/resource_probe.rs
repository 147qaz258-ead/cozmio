//! Cheap GPU resource probe — runs `nvidia-smi` once and writes a fact-only
//! snapshot to cozmio.log.
//!
//! Why this exists:
//! On a single 6 GiB GPU the same physical memory is shared between (a) the
//! ollama model weights + KV cache, (b) the paddle OCR daemon (when GPU
//! mode is on), and (c) the WebView2 GPU compositor. When total demand
//! exceeds VRAM the CUDA UVM driver swaps pages over PCIe and inference
//! latency explodes (observed: 281 s for the first chat token). Without
//! visibility into who holds how much memory, we cannot tell whether a
//! "thinking forever" symptom is the model genuinely working hard or the
//! system silently swapping.
//!
//! What this module does:
//! Calls `nvidia-smi` twice — once on startup, once after warmup — and logs
//! the raw CSV output to cozmio.log under the `[resource_probe]` tag. No
//! parsing, no thresholds, no "looks tight" / "ok" judgments — pure facts
//! per AGENTS.md `语义边界原则`. If `nvidia-smi` is absent (no NVIDIA GPU,
//! AMD/Intel host, missing driver) the probe logs `n/a` and never fails.
//!
//! Cost: 2 process spawns total per app launch. Bounded by a 5-second wait
//! per call so a wedged `nvidia-smi.exe` cannot stall startup.

use std::process::Command;
use std::time::Duration;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

/// Maximum time we wait for `nvidia-smi` to return. The tool normally
/// returns in <100 ms; 5 s is generous enough that a transient driver
/// hiccup is tolerated, while still preventing a hung subprocess from
/// blocking app startup.
const NVIDIA_SMI_TIMEOUT: Duration = Duration::from_secs(5);

/// Run `nvidia-smi` with the given args, returning trimmed stdout on success.
///
/// Implements a poll-based timeout because `std::process::Command` itself
/// has no built-in timeout. We spawn with stdout/stderr piped, then poll
/// `try_wait` every 50 ms until either the child exits or the timeout
/// elapses. On timeout we kill the child to release resources.
fn run_nvidia_smi(args: &[&str]) -> Option<String> {
    use std::io::Read;
    use std::process::Stdio;
    use std::time::Instant;

    let mut cmd = Command::new("nvidia-smi");
    cmd.args(args).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let mut child = cmd.spawn().ok()?;

    let start = Instant::now();
    let poll = Duration::from_millis(50);
    let exit_status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if start.elapsed() >= NVIDIA_SMI_TIMEOUT {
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
    };

    if !exit_status.success() {
        return None;
    }

    let mut buf = String::new();
    if let Some(mut out) = child.stdout.take() {
        let _ = out.read_to_string(&mut buf);
    }
    Some(buf.trim().to_string())
}

/// Log a one-shot GPU snapshot to cozmio.log with the given label.
///
/// `label` should be a short, factual marker — e.g. `"startup"` or
/// `"post_warmup"` — describing **when** the probe was taken, not a
/// semantic judgment. Two log lines are emitted per call:
///
/// - `[resource_probe] {label} gpu: ...` with memory/utilization
/// - `[resource_probe] {label} gpu_procs: ...` with per-process breakdown
///
/// Both lines tolerate missing `nvidia-smi` and degrade to `n/a`.
pub fn log_gpu_snapshot(label: &'static str) {
    match run_nvidia_smi(&[
        "--query-gpu=memory.used,memory.free,memory.total,utilization.gpu",
        "--format=csv,noheader,nounits",
    ]) {
        Some(csv) if !csv.is_empty() => {
            log::info!("[resource_probe] {label} gpu: {csv} (used,free,total MiB; util %)");
        }
        _ => {
            log::info!("[resource_probe] {label} gpu: n/a (no nvidia-smi or no NVIDIA GPU)");
        }
    }

    match run_nvidia_smi(&[
        "--query-compute-apps=pid,process_name,used_memory",
        "--format=csv,noheader",
    ]) {
        Some(csv) if !csv.is_empty() => {
            // CSV may contain multiple lines (one per process); collapse
            // them onto a single log line so log readers don't get
            // confused by interleaved entries.
            let one_line = csv.replace('\n', " | ");
            log::info!("[resource_probe] {label} gpu_procs: {one_line}");
        }
        Some(_) => {
            log::info!("[resource_probe] {label} gpu_procs: (none)");
        }
        None => {
            log::info!("[resource_probe] {label} gpu_procs: n/a");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `log_gpu_snapshot` must never panic, even on hosts that lack
    /// `nvidia-smi` entirely. We can't assert on the log output here
    /// without a logger fixture, but we can assert that the call
    /// returns without unwinding.
    #[test]
    fn log_gpu_snapshot_never_panics() {
        // If the test host happens to have nvidia-smi, this exercises the
        // happy path; otherwise it exercises the n/a fallback. Both
        // branches must complete without panicking.
        log_gpu_snapshot("test_probe");
    }

    /// `run_nvidia_smi` must return None (not panic) when given a binary
    /// that does not exist. We can't override PATH safely in a unit test,
    /// so we instead probe with bogus args that cause real `nvidia-smi`
    /// to exit non-zero, exercising the same `None` return path.
    #[test]
    fn run_nvidia_smi_returns_none_on_invalid_args() {
        let result = run_nvidia_smi(&["--this-flag-does-not-exist"]);
        // On a host with nvidia-smi, exit status will be non-zero → None.
        // On a host without nvidia-smi, spawn() fails → None via `?`.
        // Either way, we MUST get None back, never a panic.
        assert!(result.is_none() || result.as_deref() == Some(""));
    }
}
