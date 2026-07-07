//! World Daemon — spawns and monitors the Python LatentWorld subprocess.
//!
//! Protocol:
//! - Rust writes raw OCR + window signals to `<data_dir>/world/signal_queue.jsonl`
//! - Python daemon reads, encodes, injects, ticks, saves state_snapshot.json
//! - Rust reads state_snapshot.json for worldbench API
//! - If the Python process crashes 3 times consecutively, writes DAEMON_STOPPED
//!   and refuses to restart until human intervention

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;

const CRASH_LIMIT: u32 = 3;
const SIGNAL_QUEUE: &str = "signal_queue.jsonl";
const STATE_SNAPSHOT: &str = "state_snapshot.json";
const DAEMON_STOPPED: &str = "DAEMON_STOPPED";
const CRASH_DIR: &str = "crash_records";
const TICK_INTERVAL_MS: u64 = 1000;
const SIGNAL_HEARTBEAT_INTERVAL_SECS: u64 = 30;
const TERRAIN_PACKET_JSON: &str = "terrain_packet.json";
const TERRAIN_PACKET_TXT: &str = "terrain_packet.txt";
const RECONSOLIDATION_SIGNAL: &str = "reconsolidation_signal.json";

/// Ensures the world directory and signal queue file exist.
fn ensure_world_dir(world_dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(world_dir)?;
    fs::create_dir_all(world_dir.join(CRASH_DIR))?;
    let queue = world_dir.join(SIGNAL_QUEUE);
    if !queue.exists() {
        fs::File::create(&queue)?;
    }
    Ok(())
}

/// Appends one raw signal line to the signal queue.
/// Zero filtering — empty OCR → inject empty string, same window → inject anyway.
pub fn write_signal(
    world_dir: &Path,
    text: &str,
    source_type: &str,
    source_ref: &str,
    event_type: &str,
    app_name: &str,
    window_title: &str,
    time_gap_ms: Option<u64>,
) {
    let queue_path = world_dir.join(SIGNAL_QUEUE);
    let mut file = match fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&queue_path)
    {
        Ok(f) => f,
        Err(e) => {
            log::warn!("[world_daemon] failed to open signal queue: {}", e);
            return;
        }
    };

    let signal = serde_json::json!({
        "signal_id": format!("sig-{}", chrono::Utc::now().timestamp_millis()),
        "timestamp": chrono::Utc::now().to_rfc3339(),
        "source_type": source_type,
        "source_ref": source_ref,
        "text": text,
        "event_type": event_type,
        "app_name": app_name,
        "window_title": window_title,
        "time_gap_ms": time_gap_ms,
    });

    if let Err(e) = writeln!(file, "{}", signal) {
        log::warn!("[world_daemon] failed to write signal: {}", e);
    }
}

/// Reads the latest state snapshot written by the Python daemon.
/// Returns None if the file doesn't exist or is invalid JSON.
pub fn read_state_snapshot(world_dir: &Path) -> Option<Value> {
    let path = world_dir.join(STATE_SNAPSHOT);
    if !path.exists() {
        return None;
    }
    let data = fs::read_to_string(&path).ok()?;
    serde_json::from_str(&data).ok()
}

/// Reads the Python daemon's terrain_packet.json (Gold layer — structured).
/// Returns None if the file doesn't exist or is invalid JSON.
pub fn read_terrain_packet(world_dir: &Path) -> Option<Value> {
    let path = world_dir.join(TERRAIN_PACKET_JSON);
    if !path.exists() {
        return None;
    }
    let data = fs::read_to_string(&path).ok()?;
    serde_json::from_str(&data).ok()
}

/// Reads the Python daemon's terrain_packet.txt (Gold layer — LLM-consumable text, ≤4KB).
/// Returns None if the file doesn't exist.
pub fn read_terrain_text(world_dir: &Path) -> Option<String> {
    let path = world_dir.join(TERRAIN_PACKET_TXT);
    if !path.exists() {
        return None;
    }
    fs::read_to_string(&path).ok()
}

/// Extracts mechanical metadata from terrain_packet.json (pure mechanical fields, no semantics).
/// Returns a list of "key=value" strings suitable for ContextEntry.mechanical_metadata.
pub fn read_terrain_metadata(world_dir: &Path) -> Vec<String> {
    let Some(data) = read_terrain_packet(world_dir) else {
        return Vec::new();
    };
    let mut meta = Vec::new();
    if let Some(ts) = data.get("generated_at").and_then(|v| v.as_str()) {
        meta.push(format!("terrain_generated_at={}", ts));
    }
    let focus_n = data
        .get("current_focus")
        .and_then(|v| v.as_array())
        .map(|a| a.len())
        .unwrap_or(0);
    let pattern_n = data
        .get("detected_patterns")
        .and_then(|v| v.as_array())
        .map(|a| a.len())
        .unwrap_or(0);
    let pred_n = data
        .get("predictions_errors")
        .and_then(|v| v.as_array())
        .map(|a| a.len())
        .unwrap_or(0);
    meta.push(format!(
        "terrain_layers={}/{}/{}",
        focus_n, pattern_n, pred_n
    ));
    if let Some(cov) = data.get("evidence_coverage").and_then(|v| v.as_f64()) {
        meta.push(format!("terrain_evidence_coverage={:.2}", cov));
    }
    meta
}

/// Writes a reconsolidation signal for the Python daemon to consume.
/// This is the cross-language trigger: Rust writes the signal, Python reads and acts.
pub fn write_reconsolidation_signal(
    world_dir: &Path,
    read_cells: &[usize],
    boost_factor: f64,
) -> std::io::Result<()> {
    let path = world_dir.join(RECONSOLIDATION_SIGNAL);
    let signal = serde_json::json!({
        "read_cells": read_cells,
        "boost_factor": boost_factor,
    });
    fs::write(&path, serde_json::to_string(&signal)?)
}

/// Checks if the daemon has been permanently stopped.
pub fn is_daemon_stopped(world_dir: &Path) -> bool {
    world_dir.join(DAEMON_STOPPED).exists()
}

/// Spawns the Python world daemon as a background subprocess and monitors it.
/// This should be called from main.rs as a long-running background task.
pub fn spawn_world_daemon_loop(data_dir: PathBuf) {
    let app_paths = crate::paths::AppPaths::new(&data_dir);
    let world_dir = app_paths.state.world.clone();

    if let Err(e) = ensure_world_dir(&world_dir) {
        log::error!("[world_daemon] failed to ensure world dir: {}", e);
        return;
    }

    if is_daemon_stopped(&world_dir) {
        log::warn!("[world_daemon] DAEMON_STOPPED exists, refusing to start");
        return;
    }

    // Pre-check: verify latent_world_core.daemon is importable before spawning.
    // If not available, log a warning and skip — don't write DAEMON_STOPPED so the
    // next app launch will retry (daemon.py may be installed later).
    let check = Command::new("python")
        .arg("-c")
        .arg("import latent_world_core.daemon; print('ok')")
        .output();
    match check {
        Ok(output) if output.status.success() => {
            log::info!("[world_daemon] pre-check passed: latent_world_core.daemon importable");
        }
        _ => {
            log::warn!(
                "[world_daemon] pre-check failed: latent_world_core.daemon not importable. \
                 Skipping daemon spawn (will retry on next launch)."
            );
            return;
        }
    }

    let crash_count: Arc<AtomicU32> = Arc::new(AtomicU32::new(0));
    let running = Arc::new(AtomicBool::new(true));

    let world_dir_clone = world_dir.clone();
    let crash_count_clone = crash_count.clone();
    let running_clone = running.clone();

    std::thread::spawn(move || {
        log::info!("[world_daemon] monitor thread starting");

        while running_clone.load(Ordering::Relaxed) {
            if is_daemon_stopped(&world_dir_clone) {
                log::warn!("[world_daemon] DAEMON_STOPPED detected, exiting monitor");
                break;
            }
            if !crate::runtime::app_running::is_running() {
                std::thread::sleep(Duration::from_secs(1));
                continue;
            }

            let mut cmd = Command::new("python");
            cmd.arg("-m")
                .arg("latent_world_core.daemon")
                .arg("--world-dir")
                .arg(&world_dir_clone)
                .arg("--data-dir")
                .arg(&data_dir);

            log::info!("[world_daemon] spawning Python daemon");

            let result = cmd.status();

            match result {
                Ok(status) => {
                    let code = status.code().unwrap_or(-1);
                    log::warn!("[world_daemon] Python daemon exited with code {}", code);

                    // Non-zero exit = crash. Zero exit = intentional shutdown.
                    if code != 0 {
                        let count = crash_count_clone.fetch_add(1, Ordering::Relaxed) + 1;
                        log::warn!("[world_daemon] crash count: {}/{}", count, CRASH_LIMIT);

                        if count >= CRASH_LIMIT {
                            log::error!(
                                "[world_daemon] {} consecutive crashes, writing DAEMON_STOPPED",
                                CRASH_LIMIT
                            );
                            let stopped = world_dir_clone.join(DAEMON_STOPPED);
                            let _ = fs::write(
                                &stopped,
                                format!(
                                    "Stopped after {} consecutive crashes at {}\n",
                                    CRASH_LIMIT,
                                    chrono::Utc::now().to_rfc3339()
                                ),
                            );
                            break;
                        }
                    } else {
                        // Clean exit — reset crash counter
                        crash_count_clone.store(0, Ordering::Relaxed);
                        break; // Intentional shutdown, don't restart
                    }
                }
                Err(e) => {
                    log::error!("[world_daemon] failed to spawn Python daemon: {}", e);
                    let count = crash_count_clone.fetch_add(1, Ordering::Relaxed) + 1;
                    if count >= CRASH_LIMIT {
                        let stopped = world_dir_clone.join(DAEMON_STOPPED);
                        let _ = fs::write(
                            &stopped,
                            format!(
                                "Stopped after {} spawn failures at {}\n",
                                CRASH_LIMIT,
                                chrono::Utc::now().to_rfc3339()
                            ),
                        );
                        break;
                    }
                }
            }

            // Wait before restarting (but NOT silently — we already logged the crash)
            std::thread::sleep(Duration::from_secs(5));
        }

        log::info!("[world_daemon] monitor thread exiting");
    });
}

/// Spawns a background task that reads screen_memory and writes changed signals to the queue.
pub fn spawn_signal_feeder(data_dir: PathBuf) {
    let app_paths = crate::paths::AppPaths::new(&data_dir);
    let world_dir = app_paths.state.world.clone();

    if let Err(e) = ensure_world_dir(&world_dir) {
        log::error!(
            "[world_daemon] signal feeder: failed to ensure world dir: {}",
            e
        );
        return;
    }

    std::thread::spawn(move || {
        log::info!("[world_daemon] signal feeder starting");

        let db_path = crate::paths::AppPaths::new(&data_dir)
            .perception
            .screen
            .db_path;

        let mut db_missing_logged = false;
        let mut signal_gate = crate::signal_gate::SignalWriteGate::new(Duration::from_secs(
            SIGNAL_HEARTBEAT_INTERVAL_SECS,
        ));

        loop {
            std::thread::sleep(Duration::from_millis(TICK_INTERVAL_MS));
            if !crate::runtime::app_running::is_running() {
                continue;
            }

            if !db_path.exists() && !db_missing_logged {
                log::warn!(
                    "[world_daemon] signal feeder: screen_memory.db not found at {}, \
                     writing empty signals until it appears",
                    db_path.display()
                );
                db_missing_logged = true;
            }
            if db_path.exists() && db_missing_logged {
                log::info!(
                    "[world_daemon] signal feeder: screen_memory.db now available at {}",
                    db_path.display()
                );
                db_missing_logged = false;
            }

            // Read latest OCR + window info from screen_memory.db
            let text = read_latest_ocr(&db_path).unwrap_or_default();
            let (app_name, window_title) = read_latest_window(&db_path).unwrap_or_default();
            let frame_id = read_latest_frame_id(&db_path).unwrap_or_default();

            let write_kind = signal_gate.decide(&text, &app_name, &window_title);
            if write_kind == crate::signal_gate::SignalWriteKind::Skip {
                continue;
            }

            let event_type = match write_kind {
                crate::signal_gate::SignalWriteKind::Changed => "changed",
                crate::signal_gate::SignalWriteKind::Heartbeat => "heartbeat",
                crate::signal_gate::SignalWriteKind::Skip => "skip",
            };
            write_signal(
                &world_dir,
                &text,
                "screen_memory_ocr_window",
                &frame_id,
                event_type,
                &app_name,
                &window_title,
                None,
            );
        }
    });
}

fn read_latest_ocr(db_path: &Path) -> Result<String, String> {
    use rusqlite::Connection;
    let conn = Connection::open(db_path).map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT ol.text FROM ocr_lines ol \
             JOIN frames f ON ol.frame_id = f.frame_id \
             WHERE f.frame_id = (SELECT frame_id FROM frames ORDER BY timestamp_ms DESC LIMIT 1) \
             ORDER BY ol.source_rowid ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    let lines: Vec<String> = rows
        .filter_map(|r| r.ok())
        .filter(|s| !s.is_empty())
        .collect();
    Ok(lines.join("\n"))
}

fn read_latest_window(db_path: &Path) -> Result<(String, String), String> {
    use rusqlite::Connection;
    let conn = Connection::open(db_path).map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT we.process_name, we.window_title FROM window_events we ORDER BY we.timestamp_ms DESC LIMIT 1",
        )
        .map_err(|e| e.to_string())?;
    let result = stmt
        .query_row([], |row| {
            Ok((
                row.get::<_, String>(0).unwrap_or_default(),
                row.get::<_, String>(1).unwrap_or_default(),
            ))
        })
        .unwrap_or_default();
    Ok(result)
}

fn read_latest_frame_id(db_path: &Path) -> Result<String, String> {
    use rusqlite::Connection;
    let conn = Connection::open(db_path).map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare("SELECT frame_id FROM frames ORDER BY timestamp_ms DESC LIMIT 1")
        .map_err(|e| e.to_string())?;
    let result = stmt
        .query_row([], |row| row.get::<_, String>(0))
        .unwrap_or_default();
    Ok(result)
}
