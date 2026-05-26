//! Standalone fact_stream sampler loop.
//!
//! Decouples `Sampler` from the `legacy_popup_loop` feature so the
//! information-acquisition layer (AGENTS.md "信息获取层") runs unconditionally
//! in default builds. Without this module, the v0 wiring left fact_stream's
//! 1 Hz sampler pinned inside `main_loop::start_main_loop`, which is gated
//! behind a feature flag that defaults OFF — so default cozmio.exe wrote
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
use std::time::{Duration, Instant};

use cozmio_core::capture_all;

use crate::fact_stream::sampler::Sampler;
use crate::fact_stream::schema::ScreenRect;
use crate::fact_stream::storage::FactStreamStorage;
use crate::fact_stream::writer::FactStreamWriter;

const TICK_INTERVAL: Duration = Duration::from_secs(1);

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
