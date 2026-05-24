//! Capture-layer probe — run screen_memory pipeline headless for N seconds.
//!
//! 跟 main.rs 启动 supervisor 那段代码同形态：建 paths → ensure_schema →
//! 起 writer 线程 → 起 supervisor 线程跑 N 秒 → 关掉 → 查 4 张 SQLite 表 +
//! ffprobe 抽一个 mp4 → 出 PASS/FAIL 报告。
//!
//! 不依赖 Tauri webview / 不开主窗口 / 不弹托盘。
//!
//! 跟 bench 不同：bench 测 agent 行为；capture-probe 测**数据采集层**有没有
//! 把屏幕帧、OCR 文本、窗口事件、段切分写进数据库。这是 spec §0 "原始数据
//! 第一" 原则的可执行验证。

use std::path::{Path, PathBuf};
use std::process::Command as StdCommand;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;

use cozmio::fact_stream::{reader::FactStreamReader, storage::FactStreamStorage};
use cozmio::screen_memory::capture::supervisor::CaptureSupervisor;
use cozmio::screen_memory::paths::ScreenMemoryPaths;
use cozmio::screen_memory::storage::schema::ensure_schema;
use cozmio::screen_memory::storage::writer::{create_writer_channel, ScreenMemoryWriter};

use crate::EvalResult;

#[derive(Debug, Serialize)]
struct ProbeReport {
    started_at: String,
    finished_at: String,
    secs_requested: u32,
    secs_actual: f64,
    /// How long the OCR daemon took to warm up (0 if not applicable)
    ocr_warmup_secs: f64,
    /// How long the capture phase ran
    capture_secs: f64,
    /// How long the OCR drain phase ran
    ocr_drain_secs: f64,
    data_dir: String,

    /// Counts AFTER probe minus BEFORE probe (delta-based, robust to existing data)
    delta: TableDelta,
    /// Absolute counts at the end (for context)
    absolute: TableAbsolute,

    /// One sampled mp4 from this probe's window — does ffprobe decode it?
    mp4_sample: Mp4Sample,

    /// Per-dimension verdicts
    verdicts: Verdicts,

    /// PASS / WARN / FAIL
    overall: &'static str,
}

#[derive(Debug, Default, Serialize)]
struct TableDelta {
    frames: i64,
    segments: i64,
    window_events: i64,
    ocr_text: i64,
    frames_done: i64,
    frames_failed: i64,
    frames_pending: i64,
}

#[derive(Debug, Default, Serialize)]
struct TableAbsolute {
    frames: i64,
    segments: i64,
    window_events: i64,
    ocr_text: i64,
}

#[derive(Debug, Serialize)]
struct Mp4Sample {
    path: Option<String>,
    size_bytes: u64,
    ffprobe_ok: bool,
    ffprobe_codec: Option<String>,
    ffprobe_error: Option<String>,
}

#[derive(Debug, Serialize)]
struct Verdicts {
    /// frames table grew during the window
    frames_growing: Verdict,
    /// at least one segment was finalized
    segments_writing: Verdict,
    /// window events were imported from fact_stream
    window_events_writing: Verdict,
    /// OCR pipeline produced at least one done frame OR ocr_text row
    ocr_progress: Verdict,
    /// the sampled mp4 is decodable (no moov-atom-not-found)
    mp4_decodable: Verdict,
}

#[derive(Debug, Serialize)]
struct Verdict {
    status: &'static str, // PASS | WARN | FAIL | SKIP
    note: String,
}

pub(crate) async fn run_capture_probe(
    data_dir: &Path,
    secs: u32,
    out_path: Option<&Path>,
) -> EvalResult<i32> {
    let started_at = chrono::Utc::now();
    let started_inst = std::time::Instant::now();

    eprintln!("[capture-probe] data_dir = {}", data_dir.display());
    eprintln!("[capture-probe] running for {} seconds...", secs);

    // Build paths
    let sm_paths = ScreenMemoryPaths::from_data_dir(data_dir);
    sm_paths.ensure_dirs().map_err(|e| -> crate::EvalError {
        format!("failed to create screen_memory dirs: {}", e).into()
    })?;
    ensure_schema(&sm_paths.db_path)
        .map_err(|e| -> crate::EvalError { format!("failed to ensure schema: {}", e).into() })?;

    // Snapshot table counts BEFORE so we can compute delta robustly
    // (if cozmio desktop was running before, the db already has data and
    // we want to measure THIS probe's contribution, not absolute totals).
    let before = read_table_counts(&sm_paths.db_path)?;
    let before_done = read_ocr_status_count(&sm_paths.db_path, "done")?;
    let before_failed = read_ocr_status_count(&sm_paths.db_path, "failed")?;
    let before_pending = read_ocr_status_count(&sm_paths.db_path, "pending")?;
    let video_dir_files_before = list_recent_mp4s(&sm_paths.videos_dir);
    eprintln!(
        "[capture-probe] BEFORE: frames={} segments={} window_events={} ocr_text={} done={} failed={} pending={}",
        before.frames,
        before.segments,
        before.window_events,
        before.ocr_text,
        before_done,
        before_failed,
        before_pending,
    );

    // Spawn writer thread
    let (tx, rx) = create_writer_channel();
    let writer_db = sm_paths.db_path.clone();
    let writer_stop = Arc::new(AtomicBool::new(false));
    let writer_stop_signal = writer_stop.clone();
    let writer_handle = std::thread::spawn(move || -> Result<(), String> {
        let mut writer = ScreenMemoryWriter::new(&writer_db, rx)
            .map_err(|e| format!("ScreenMemoryWriter::new failed: {}", e))?;
        loop {
            if writer_stop_signal.load(Ordering::Relaxed) {
                // Final flush before exiting
                let _ = writer.flush_pending();
                break;
            }
            if let Err(e) = writer.flush_pending() {
                eprintln!("[capture-probe] writer flush error: {}", e);
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        Ok(())
    });

    // Spawn supervisor thread
    let videos_dir = sm_paths.videos_dir.clone();
    let db_path = sm_paths.db_path.clone();
    let fact_stream_data_dir = data_dir.to_path_buf();
    let supervisor_stop = Arc::new(AtomicBool::new(false));
    let supervisor_stop_signal = supervisor_stop.clone();
    let ocr_ready = Arc::new(AtomicBool::new(false));
    let ocr_ready_signal = ocr_ready.clone();
    let ocr_available = Arc::new(AtomicBool::new(false));
    let ocr_available_signal = ocr_available.clone();
    let supervisor_tx = tx;
    let supervisor_handle = std::thread::spawn(move || {
        // Build the fact_stream reader same way main.rs does. The
        // CaptureSupervisor constructor builds its own internally too.
        let _reader = FactStreamReader::new(FactStreamStorage::new(&fact_stream_data_dir));

        let mut supervisor = CaptureSupervisor::new(
            videos_dir,
            supervisor_tx,
            fact_stream_data_dir.clone(),
            db_path,
        );

        // Prewarm OCR daemon before capture starts
        let ocr_available = supervisor.prewarm_ocr();
        if ocr_available {
            eprintln!("[capture-probe] OCR daemon prewarm started");
        } else {
            eprintln!("[capture-probe] OCR not available (PaddleOCR not installed)");
        }
        ocr_available_signal.store(ocr_available, Ordering::Relaxed);
        ocr_ready_signal.store(true, Ordering::Relaxed);

        supervisor.start();
        eprintln!(
            "[capture-probe] supervisor started (mode={})",
            supervisor.health().capture_mode
        );

        while !supervisor_stop_signal.load(Ordering::Relaxed) {
            supervisor.tick();
            std::thread::sleep(Duration::from_secs(1));
        }
        // Graceful shutdown: flush any in-progress segment
        supervisor.flush_on_shutdown();
        eprintln!("[capture-probe] supervisor shutdown complete");
    });

    // Wait for OCR daemon prewarm (up to 180s — import probe alone can take 60-120s)
    let ocr_warmup_start = std::time::Instant::now();
    while !ocr_ready.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(100));
        if ocr_warmup_start.elapsed().as_secs() > 180 {
            eprintln!("[capture-probe] OCR prewarm timeout (180s)");
            break;
        }
    }
    let ocr_warmup_secs = ocr_warmup_start.elapsed().as_secs_f64();
    eprintln!("[capture-probe] OCR warmup took {:.1}s", ocr_warmup_secs);

    // Run for the requested duration
    let capture_start = std::time::Instant::now();
    tokio::time::sleep(Duration::from_secs(secs as u64)).await;
    let capture_duration = capture_start.elapsed().as_secs_f64();

    // Stop supervisor (gracefully — it'll flush)
    eprintln!("[capture-probe] stopping supervisor...");
    supervisor_stop.store(true, Ordering::Relaxed);
    let _ = supervisor_handle.join();

    // OCR drain phase: wait up to 60s for pending frames to be processed
    let drain_start = std::time::Instant::now();
    let drain_timeout = Duration::from_secs(60);
    let drain_poll = Duration::from_secs(5);
    let mut ocr_drain_secs: f64 = 0.0;

    loop {
        let pending = read_ocr_status_count(&sm_paths.db_path, "pending").unwrap_or(0);
        let done_now = read_ocr_status_count(&sm_paths.db_path, "done").unwrap_or(0);
        let done_delta = done_now - before_done;

        if pending == 0 || done_delta >= 1 {
            ocr_drain_secs = drain_start.elapsed().as_secs_f64();
            eprintln!(
                "[capture-probe] OCR drain: {:.1}s, pending={}, done_delta={}",
                ocr_drain_secs, pending, done_delta
            );
            break;
        }
        if drain_start.elapsed() >= drain_timeout {
            ocr_drain_secs = drain_start.elapsed().as_secs_f64();
            eprintln!(
                "[capture-probe] OCR drain timeout ({:.1}s), pending={}",
                ocr_drain_secs, pending
            );
            break;
        }
        std::thread::sleep(drain_poll);
    }

    // Give the writer thread time to drain the final UpsertSegment that
    // flush_on_shutdown emitted, before we count tables.
    std::thread::sleep(Duration::from_millis(3000));
    writer_stop.store(true, Ordering::Relaxed);
    let _ = writer_handle.join();

    let secs_actual = started_inst.elapsed().as_secs_f64();
    eprintln!("[capture-probe] capture stopped after {:.1}s", secs_actual);

    // Snapshot AFTER
    let after = read_table_counts(&sm_paths.db_path)?;
    let after_done = read_ocr_status_count(&sm_paths.db_path, "done")?;
    let after_failed = read_ocr_status_count(&sm_paths.db_path, "failed")?;
    let after_pending = read_ocr_status_count(&sm_paths.db_path, "pending")?;
    eprintln!(
        "[capture-probe] AFTER:  frames={} segments={} window_events={} ocr_text={} done={} failed={} pending={}",
        after.frames,
        after.segments,
        after.window_events,
        after.ocr_text,
        after_done,
        after_failed,
        after_pending,
    );

    // Find an mp4 that was written DURING this probe
    let mp4_sample = sample_new_mp4(&sm_paths.videos_dir, &video_dir_files_before);

    let delta = TableDelta {
        frames: after.frames - before.frames,
        segments: after.segments - before.segments,
        window_events: after.window_events - before.window_events,
        ocr_text: after.ocr_text - before.ocr_text,
        frames_done: after_done - before_done,
        frames_failed: after_failed - before_failed,
        frames_pending: after_pending - before_pending,
    };

    // Verdicts
    let ocr_was_available = ocr_available.load(Ordering::Relaxed);
    let verdicts = compute_verdicts(secs, &delta, &mp4_sample, ocr_was_available);

    // Overall
    let any_fail = [
        &verdicts.frames_growing,
        &verdicts.segments_writing,
        &verdicts.window_events_writing,
        &verdicts.mp4_decodable,
    ]
    .iter()
    .any(|v| v.status == "FAIL");
    let any_warn = [
        &verdicts.frames_growing,
        &verdicts.segments_writing,
        &verdicts.window_events_writing,
        &verdicts.ocr_progress,
        &verdicts.mp4_decodable,
    ]
    .iter()
    .any(|v| v.status == "WARN");
    let overall = if any_fail {
        "FAIL"
    } else if any_warn {
        "WARN"
    } else {
        "PASS"
    };

    let report = ProbeReport {
        started_at: started_at.to_rfc3339(),
        finished_at: chrono::Utc::now().to_rfc3339(),
        secs_requested: secs,
        secs_actual,
        ocr_warmup_secs,
        capture_secs: capture_duration,
        ocr_drain_secs,
        data_dir: data_dir.display().to_string(),
        delta,
        absolute: TableAbsolute {
            frames: after.frames,
            segments: after.segments,
            window_events: after.window_events,
            ocr_text: after.ocr_text,
        },
        mp4_sample,
        verdicts,
        overall,
    };

    let json = serde_json::to_string_pretty(&report)?;
    println!("{}", json);
    if let Some(p) = out_path {
        std::fs::write(p, &json)?;
        eprintln!("[capture-probe] wrote report to {}", p.display());
    }

    let exit_code = if overall == "FAIL" {
        1
    } else if overall == "WARN" {
        2
    } else {
        0
    };
    Ok(exit_code)
}

#[derive(Debug, Default, Clone)]
struct Counts {
    frames: i64,
    segments: i64,
    window_events: i64,
    ocr_text: i64,
}

fn read_table_counts(db_path: &Path) -> EvalResult<Counts> {
    let conn =
        rusqlite::Connection::open_with_flags(db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| -> crate::EvalError {
                format!("open db readonly failed: {}", e).into()
            })?;
    let mut c = Counts::default();
    for (table, slot) in [
        ("frames", &mut c.frames),
        ("segments", &mut c.segments),
        ("window_events", &mut c.window_events),
        ("ocr_text", &mut c.ocr_text),
    ] {
        let n: i64 = conn
            .query_row(&format!("SELECT COUNT(*) FROM {}", table), [], |r| r.get(0))
            .map_err(|e| -> crate::EvalError { format!("count {} failed: {}", table, e).into() })?;
        *slot = n;
    }
    Ok(c)
}

fn read_ocr_status_count(db_path: &Path, status: &str) -> EvalResult<i64> {
    let conn =
        rusqlite::Connection::open_with_flags(db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| -> crate::EvalError {
                format!("open db readonly failed: {}", e).into()
            })?;
    let n: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM frames WHERE ocr_status = ?1",
            [status],
            |r| r.get(0),
        )
        .map_err(|e| -> crate::EvalError {
            format!("count frames.ocr_status={} failed: {}", status, e).into()
        })?;
    Ok(n)
}

fn list_recent_mp4s(videos_dir: &Path) -> std::collections::HashSet<PathBuf> {
    let mut out = std::collections::HashSet::new();
    if let Ok(entries) = walkdir::WalkDir::new(videos_dir)
        .min_depth(1)
        .max_depth(3)
        .into_iter()
        .collect::<Result<Vec<_>, _>>()
    {
        for e in entries {
            let p = e.path();
            if p.extension().map(|s| s == "mp4").unwrap_or(false) {
                out.insert(p.to_path_buf());
            }
        }
    }
    out
}

/// Pick one mp4 written DURING the probe (not in `before` set), test it
/// with ffprobe.
fn sample_new_mp4(videos_dir: &Path, before: &std::collections::HashSet<PathBuf>) -> Mp4Sample {
    let after = list_recent_mp4s(videos_dir);
    let new: Vec<PathBuf> = after.difference(before).cloned().collect();
    if new.is_empty() {
        return Mp4Sample {
            path: None,
            size_bytes: 0,
            ffprobe_ok: false,
            ffprobe_codec: None,
            ffprobe_error: Some("no new mp4 written during probe".into()),
        };
    }
    // Pick the largest new mp4 — the most likely to be a real, complete segment
    let mut sorted = new;
    sorted.sort_by_key(|p| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0));
    sorted.reverse();
    let target = &sorted[0];
    let size_bytes = std::fs::metadata(target).map(|m| m.len()).unwrap_or(0);

    let output = StdCommand::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=codec_name,width,height",
            "-of",
            "csv=p=0",
        ])
        .arg(target)
        .output();

    match output {
        Ok(out) if out.status.success() => {
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            Mp4Sample {
                path: Some(target.display().to_string()),
                size_bytes,
                ffprobe_ok: !stdout.is_empty(),
                ffprobe_codec: if stdout.is_empty() {
                    None
                } else {
                    Some(stdout)
                },
                ffprobe_error: None,
            }
        }
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr).to_string();
            Mp4Sample {
                path: Some(target.display().to_string()),
                size_bytes,
                ffprobe_ok: false,
                ffprobe_codec: None,
                ffprobe_error: Some(stderr),
            }
        }
        Err(e) => Mp4Sample {
            path: Some(target.display().to_string()),
            size_bytes,
            ffprobe_ok: false,
            ffprobe_codec: None,
            ffprobe_error: Some(format!("ffprobe spawn failed: {}", e)),
        },
    }
}

fn compute_verdicts(
    secs: u32,
    delta: &TableDelta,
    mp4: &Mp4Sample,
    ocr_available: bool,
) -> Verdicts {
    let frames_floor = (secs as i64 / 2).max(1); // expect at least 1 frame per 2s
    let frames_growing = if delta.frames >= frames_floor {
        Verdict {
            status: "PASS",
            note: format!("{} frames (floor {})", delta.frames, frames_floor),
        }
    } else if delta.frames > 0 {
        Verdict {
            status: "WARN",
            note: format!(
                "{} frames < floor {} (capture rate dropped)",
                delta.frames, frames_floor
            ),
        }
    } else {
        Verdict {
            status: "FAIL",
            note: "0 frames written during probe".into(),
        }
    };

    let segments_writing = if delta.segments >= 1 {
        Verdict {
            status: "PASS",
            note: format!("{} new segments", delta.segments),
        }
    } else if secs < 60 {
        Verdict {
            status: "SKIP",
            note: "probe too short for segment finalize (need ≥60s)".into(),
        }
    } else {
        Verdict {
            status: "FAIL",
            note: "0 new segments — segment_builder may not be running".into(),
        }
    };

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

    let ocr_progress = if delta.frames_done >= 1 || delta.ocr_text >= 1 {
        Verdict {
            status: "PASS",
            note: format!(
                "{} frames moved to done, {} ocr_text rows added",
                delta.frames_done, delta.ocr_text
            ),
        }
    } else if !ocr_available {
        // PaddleOCR not detected — all frames marked failed by OcrRunner.
        // This is a SKIP, not a FAIL, because the daemon never started.
        Verdict {
            status: "SKIP",
            note: format!(
                "PaddleOCR not available ({} frames marked failed, {} pending)",
                delta.frames_failed, delta.frames_pending
            ),
        }
    } else if delta.frames_failed >= 1 {
        Verdict {
            status: "FAIL",
            note: format!(
                "{} frames marked failed — OCR daemon broken or PaddleOCR unusable",
                delta.frames_failed
            ),
        }
    } else if delta.frames_pending >= 1 {
        if !ocr_available {
            Verdict {
                status: "SKIP",
                note: format!(
                    "{} frames pending — PaddleOCR not installed (no Python + paddleocr found)",
                    delta.frames_pending
                ),
            }
        } else {
            Verdict {
                status: "WARN",
                note: format!(
                    "{} frames pending, no progress — OCR daemon may be slow loading",
                    delta.frames_pending
                ),
            }
        }
    } else {
        Verdict {
            status: "SKIP",
            note: "no frames captured to OCR".into(),
        }
    };

    let mp4_decodable = if mp4.ffprobe_ok {
        Verdict {
            status: "PASS",
            note: format!(
                "ffprobe decoded {} ({})",
                mp4.path.as_deref().unwrap_or("?"),
                mp4.ffprobe_codec.as_deref().unwrap_or("")
            ),
        }
    } else if mp4.path.is_none() {
        Verdict {
            status: "FAIL",
            note: "no new mp4 was written during probe".into(),
        }
    } else {
        Verdict {
            status: "FAIL",
            note: format!(
                "ffprobe failed on {}: {}",
                mp4.path.as_deref().unwrap_or("?"),
                mp4.ffprobe_error.as_deref().unwrap_or("unknown")
            ),
        }
    };

    Verdicts {
        frames_growing,
        segments_writing,
        window_events_writing,
        ocr_progress,
        mp4_decodable,
    }
}
