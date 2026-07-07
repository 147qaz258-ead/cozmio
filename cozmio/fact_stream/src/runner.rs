//! Standalone fact_stream sampler loop.
//!
//! Decouples `Sampler` from the retired popup loop so the
//! information-acquisition layer (AGENTS.md "信息获取层") runs unconditionally
//! in default builds. Without this module, the v0 wiring left fact_stream's
//! 1 Hz sampler pinned inside the old popup loop, which was gated
//! behind a feature flag — so default cozmio.exe wrote
//! zero rows to `fact_stream/<day>/snapshots.jsonl` for ~35 hours at a time.
//!
//! Anchors:
//! - `docs/superpowers/specs/2026-05-26-mainline-wiring-anchor.md` §3.1 WIRE-01
//! - `docs/superpowers/specs/2026-05-26-mainline-wiring-fixes-design.md` §3.1
//! - `docs/superpowers/plans/2026-05-26-mainline-wiring-fixes-plan.md` RP-3
//!
//! Behavior locked by the original fact_stream design:
//! - 1 Hz capture of foreground-window metadata via `cozmio_core::capture_all`.
//! - Sampler.process_capture() decides Bootstrap / WindowChange / Heartbeat;
//!   only WindowChange writes a screenshot.
//! - 30 s heartbeat: even if nothing changed, write one snapshot row so
//!   downstream consumers can prove "we were alive at T".
//!
//! Fault model:
//! - Inner `capture_all` Err → log::warn + skip tick (do not panic;
//!   capture failures are common when the desktop is locked).
//! - Sampler.process_capture Err → log::warn + skip tick.
//! - Outer task panic → caller (main.rs) is responsible for catching and
//!   respawning. The runner itself does not unwrap.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use cozmio_core::capture_all;

use crate::compressor::FactStreamCompressor;
use crate::sampler::Sampler;
use crate::schema::ScreenRect;
use crate::storage::FactStreamStorage;
use crate::writer::FactStreamWriter;

static RUNNING_FLAG: AtomicBool = AtomicBool::new(false);

const TICK_INTERVAL: Duration = Duration::from_secs(1);
const COMPRESSOR_INTERVAL: Duration = Duration::from_secs(86400);
const COMPRESSOR_STARTUP_DELAY: Duration = Duration::from_secs(30);

/// Check if the application is running. This is provided as an external
/// dependency because fact_stream should not depend on src-tauri.
pub fn is_app_running() -> bool {
    RUNNING_FLAG.load(Ordering::SeqCst)
}

/// Set the application running state. Called by the Tauri main thread.
pub fn set_app_running(running: bool) {
    RUNNING_FLAG.store(running, Ordering::SeqCst);
}

/// Spawn the standalone fact_stream sampler loop.
///
/// The returned `JoinHandle` is not awaited — main.rs detaches it as a
/// daemon. The loop terminates only on process exit, matching the
/// screen_memory supervisor pattern.
///
/// Uses `tauri::async_runtime::spawn` rather than `tokio::spawn` because
/// main.rs's setup block is synchronous and there is no entered Tokio
/// runtime; tauri's async runtime is the multi-thread executor that the
/// rest of the app (curator trigger loop, warmup) already uses.
pub fn spawn_sampler_loop(data_dir: &Path) -> tauri::async_runtime::JoinHandle<()> {
    let data_dir = data_dir.to_path_buf();
    tauri::async_runtime::spawn(async move {
        // Build storage / writer / sampler in the task so any I/O failure
        // here is logged (not bubbled to the caller during setup).
        let storage = FactStreamStorage::new(&data_dir);
        let writer = FactStreamWriter::new(storage);
        let mut sampler = Sampler::new(writer);

        log::info!(
            "[fact_stream::runner] standalone sampler loop started, data_dir={}",
            data_dir.display()
        );

        let mut tick = tokio::time::interval(TICK_INTERVAL);
        // Pace screen-capture cost off the 1 Hz cadence; do not pile ticks
        // up at t=0 if the loop temporarily falls behind.
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

        loop {
            tick.tick().await;
            if !is_app_running() {
                continue;
            }
            // capture_all is blocking (OS-level GDI / window enumeration).
            // Move it onto a blocking thread so the tokio scheduler keeps
            // working other tasks.
            let result = tokio::task::spawn_blocking(|| capture_all(1)).await;
            match result {
                Ok(Ok(captured)) => run_one_tick(&mut sampler, captured),
                Ok(Err(e)) => {
                    log::warn!("[fact_stream::runner] capture failed: {}", e);
                }
                Err(e) => {
                    log::warn!("[fact_stream::runner] blocking task panicked: {}", e);
                }
            }
        }
    })
}

/// Single-tick worker. Hand the captured metadata + optional screenshot
/// to the sampler, and let the sampler decide whether to append a row.
fn run_one_tick(sampler: &mut Sampler, captured: cozmio_core::CaptureAllResult) {
    let window_info = match captured.foreground_window {
        Some(w) => w,
        None => {
            // Locked desktop / fast-user-switch / no foreground window —
            // not an error, just nothing to sample this tick.
            return;
        }
    };

    let rect = ScreenRect {
        x: window_info.rect.x,
        y: window_info.rect.y,
        width: window_info.rect.width,
        height: window_info.rect.height,
    };

    let screenshot_bytes = captured
        .screenshot
        .as_ref()
        .and_then(|s| decode_screenshot_base64(&s.image_base64));

    if let Err(e) = sampler.process_capture(
        &window_info.title,
        &window_info.process_name,
        window_info.process_id,
        None,
        rect,
        screenshot_bytes,
        Instant::now(),
    ) {
        log::warn!("[fact_stream::runner] append snapshot failed: {}", e);
    }
}

fn decode_screenshot_base64(encoded: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .ok()
}

/// Spawn the background PNG → JPEG compressor loop.
///
/// Runs once shortly after startup and then once per day. Current-day
/// snapshots are not touched; older date buckets are converted with an
/// audit trail and a compression health report.
pub fn spawn_compressor_loop(data_dir: &Path) -> tauri::async_runtime::JoinHandle<()> {
    let data_dir = data_dir.to_path_buf();
    tauri::async_runtime::spawn(async move {
        let storage = FactStreamStorage::new(&data_dir);
        let compressor = FactStreamCompressor::new(storage);

        log::info!(
            "[fact_stream::compressor] compressor loop started, data_dir={}",
            data_dir.display()
        );

        tokio::time::sleep(COMPRESSOR_STARTUP_DELAY).await;
        if is_app_running() {
            run_compressor_pass(&compressor, "startup");
        }

        let mut interval = tokio::time::interval(COMPRESSOR_INTERVAL);
        interval.tick().await;
        loop {
            interval.tick().await;
            if !is_app_running() {
                continue;
            }
            run_compressor_pass(&compressor, "daily");
        }
    })
}

fn run_compressor_pass(compressor: &FactStreamCompressor, run_kind: &str) {
    log::info!("[fact_stream::compressor] {} pass started", run_kind);
    match compressor.compress_old(run_kind) {
        Ok(stats) => {
            if stats.png_converted > 0 {
                let saved_mb = (stats.bytes_before as f64 - stats.bytes_after as f64) / 1_048_576.0;
                log::info!(
                    "[fact_stream::compressor] {} pass compressed {} PNGs across {} days, saved {:.1} MB",
                    run_kind,
                    stats.png_converted,
                    stats.days_processed,
                    saved_mb
                );
            } else {
                log::info!(
                    "[fact_stream::compressor] {} pass completed with no PNG conversions",
                    run_kind
                );
            }
            if let Err(e) = compressor.write_health(run_kind, "ok", &stats, &[]) {
                log::warn!("[fact_stream::compressor] health write failed: {}", e);
            }
        }
        Err(e) => {
            let error = e.to_string();
            log::warn!(
                "[fact_stream::compressor] {} pass failed: {}",
                run_kind,
                error
            );
            let stats = Default::default();
            if let Err(health_error) = compressor.write_health(run_kind, "failed", &stats, &[error])
            {
                log::warn!(
                    "[fact_stream::compressor] failed health write failed: {}",
                    health_error
                );
            }
        }
    }
}
