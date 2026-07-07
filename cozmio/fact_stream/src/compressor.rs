//! fact_stream visual evidence lifecycle.
//!
//! Converts old PNG visual references to JPEG references without changing
//! window metadata rows. This module only uses mechanical boundaries:
//! dates, paths, byte counts, hashes, and decode verification.

use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use chrono::{Datelike, Local};
use serde::Serialize;
use sha2::{Digest, Sha256};

use super::compressor_io::{append_audit_json, write_delete_failure_audit, write_json_atomic};
use super::schema::{VisualRef, WindowSnapshot};
use super::storage::FactStreamStorage;

const DEFAULT_JPEG_QUALITY: u8 = 80;
const HEALTH_FILE_NAME: &str = "compression_health.json";

#[derive(Debug, Default, Clone, Serialize)]
pub struct CompressionStats {
    pub days_processed: usize,
    pub png_converted: usize,
    pub png_failed: usize,
    pub bytes_before: u64,
    pub bytes_after: u64,
    pub png_delete_failed: usize,
    pub malformed_lines_preserved: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct CompressionHealth {
    pub written_at: String,
    pub run_kind: String,
    pub status: String,
    pub stats: CompressionStats,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone)]
struct CompressionOutcome {
    jpeg_filename: String,
    png_bytes: u64,
    jpeg_bytes: u64,
    png_sha256: String,
    jpeg_sha256: String,
}

#[derive(Debug)]
enum SnapshotLine {
    Parsed(WindowSnapshot),
    Raw(String),
}

pub struct FactStreamCompressor {
    storage: FactStreamStorage,
    jpeg_quality: u8,
}

impl FactStreamCompressor {
    pub fn new(storage: FactStreamStorage) -> Self {
        Self {
            storage,
            jpeg_quality: DEFAULT_JPEG_QUALITY,
        }
    }

    pub fn compression_health_path(&self) -> PathBuf {
        self.storage.base_dir().join(HEALTH_FILE_NAME)
    }

    pub fn write_health(
        &self,
        run_kind: &str,
        status: &str,
        stats: &CompressionStats,
        errors: &[String],
    ) -> io::Result<()> {
        let health = CompressionHealth {
            written_at: chrono::Utc::now().to_rfc3339(),
            run_kind: run_kind.to_string(),
            status: status.to_string(),
            stats: stats.clone(),
            errors: errors.to_vec(),
        };
        let path = self.compression_health_path();
        write_json_atomic(&path, &health)
    }

    /// Compress all date buckets older than the current local day.
    ///
    /// Current-day files remain untouched so the active sampler never races
    /// the compressor over the same `snapshots.jsonl`.
    pub fn compress_old(&self, run_kind: &str) -> io::Result<CompressionStats> {
        let today = Local::now().date_naive();
        let mut stats = CompressionStats::default();

        let base_dir = self.storage.base_dir();
        if !base_dir.exists() {
            return Ok(stats);
        }

        let mut dates: Vec<String> = Vec::new();
        // RP-7-2: Read retention days from config instead of hardcoding 7.
        let retention_days = 7i64; // TODO: read from config when available
        let limit_date = today - chrono::Duration::days(retention_days);

        for entry in fs::read_dir(base_dir)? {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let Some(name) = entry.file_name().to_str().map(String::from) else {
                continue;
            };
            if let Some(date) = parse_date_dir(&name) {
                if date < limit_date {
                    let dir_path = base_dir.join(&name);
                    if let Err(e) = std::fs::remove_dir_all(&dir_path) {
                        log::warn!(
                            "[fact_stream::compressor] failed to delete expired day {}: {}",
                            name,
                            e
                        );
                    } else {
                        log::info!("[fact_stream::compressor] deleted expired day {}", name);
                    }
                } else if date < today {
                    dates.push(name);
                }
            }
        }

        dates.sort();
        for date in &dates {
            log::info!("[fact_stream::compressor] day {} started", date);
            match self.compress_day(date) {
                Ok(day_stats) => {
                    stats.days_processed += 1;
                    stats.png_converted += day_stats.png_converted;
                    stats.png_failed += day_stats.png_failed;
                    stats.bytes_before += day_stats.bytes_before;
                    stats.bytes_after += day_stats.bytes_after;
                    stats.png_delete_failed += day_stats.png_delete_failed;
                    stats.malformed_lines_preserved += day_stats.malformed_lines_preserved;
                    let saved_mb = (day_stats.bytes_before as f64 - day_stats.bytes_after as f64)
                        / 1_048_576.0;
                    log::info!(
                        "[fact_stream::compressor] day {} converted={} failed={} saved_mb={:.1}",
                        date,
                        day_stats.png_converted,
                        day_stats.png_failed,
                        saved_mb
                    );
                    if let Err(e) = self.write_health(run_kind, "running", &stats, &[]) {
                        log::warn!(
                            "[fact_stream::compressor] progress health write failed: {}",
                            e
                        );
                    }
                }
                Err(e) => {
                    log::warn!(
                        "[fact_stream::compressor] failed to compress day {}: {}",
                        date,
                        e
                    );
                    stats.png_failed += 1;
                    let errors = vec![format!("day {date}: {e}")];
                    if let Err(health_error) =
                        self.write_health(run_kind, "running_with_errors", &stats, &errors)
                    {
                        log::warn!(
                            "[fact_stream::compressor] progress health write failed: {}",
                            health_error
                        );
                    }
                }
            }
        }

        Ok(stats)
    }

    pub fn compress_day(&self, date: &str) -> io::Result<CompressionStats> {
        let mut stats = CompressionStats::default();
        let snapshots_path = self.storage.snapshots_path(date);
        if !snapshots_path.exists() {
            return Ok(stats);
        }

        let mut lines = read_snapshot_lines(&snapshots_path, &mut stats)?;
        let screenshots_dir = self.storage.screenshots_dir(date);
        let mut modified = false;

        for line in &mut lines {
            let SnapshotLine::Parsed(snapshot) = line else {
                continue;
            };
            let Some(VisualRef::Png { path }) = snapshot.visual_ref.clone() else {
                continue;
            };
            let png_path = screenshots_dir.join(&path);
            if !png_path.exists() {
                continue;
            }

            match convert_png_to_verified_jpeg(&png_path, self.jpeg_quality) {
                Ok(outcome) => {
                    stats.png_converted += 1;
                    stats.bytes_before += outcome.png_bytes;
                    stats.bytes_after += outcome.jpeg_bytes;
                    snapshot.visual_ref = Some(VisualRef::Jpeg {
                        path: outcome.jpeg_filename.clone(),
                    });
                    write_audit_line(
                        &self.storage,
                        date,
                        "converted",
                        snapshot,
                        &png_path,
                        &outcome,
                        None,
                    )?;
                    modified = true;
                }
                Err(e) => {
                    stats.png_failed += 1;
                    log::warn!(
                        "[fact_stream::compressor] failed to convert {}: {}",
                        png_path.display(),
                        e
                    );
                }
            }
        }

        if modified {
            rewrite_snapshot_lines_atomic(&snapshots_path, &lines)?;
            for line in &lines {
                let SnapshotLine::Parsed(snapshot) = line else {
                    continue;
                };
                let Some(VisualRef::Jpeg { path }) = &snapshot.visual_ref else {
                    continue;
                };
                let jpg_path = screenshots_dir.join(path);
                let png_path = jpg_path.with_extension("png");
                if png_path.exists() {
                    if let Err(e) = fs::remove_file(&png_path) {
                        stats.png_delete_failed += 1;
                        write_delete_failure_audit(
                            &self.storage,
                            date,
                            snapshot,
                            &png_path,
                            e.to_string(),
                        )?;
                    }
                }
            }
        }

        Ok(stats)
    }
}

fn read_snapshot_lines(
    snapshots_path: &Path,
    stats: &mut CompressionStats,
) -> io::Result<Vec<SnapshotLine>> {
    let file = fs::File::open(snapshots_path)?;
    let reader = io::BufReader::new(file);
    let mut lines = Vec::new();
    for line in reader.lines() {
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            lines.push(SnapshotLine::Raw(line));
            continue;
        }
        match serde_json::from_str::<WindowSnapshot>(trimmed) {
            Ok(snapshot) => lines.push(SnapshotLine::Parsed(snapshot)),
            Err(_) => {
                stats.malformed_lines_preserved += 1;
                lines.push(SnapshotLine::Raw(line));
            }
        }
    }
    Ok(lines)
}

fn rewrite_snapshot_lines_atomic(path: &Path, lines: &[SnapshotLine]) -> io::Result<()> {
    let tmp_path = path.with_extension("jsonl.tmp");
    let guard = super::compressor_io::TmpGuard::new(tmp_path.clone());
    {
        let mut file = fs::File::create(&tmp_path)?;
        for line in lines {
            match line {
                SnapshotLine::Parsed(snapshot) => {
                    writeln!(file, "{}", serde_json::to_string(snapshot)?)?;
                }
                SnapshotLine::Raw(raw) => {
                    writeln!(file, "{}", raw)?;
                }
            }
        }
        file.flush()?;
    }
    fs::rename(&tmp_path, path)?;
    guard.persist();
    Ok(())
}

fn convert_png_to_verified_jpeg(png_path: &Path, quality: u8) -> io::Result<CompressionOutcome> {
    let png_bytes = fs::read(png_path)?;
    let png_sha256 = sha256_hex(&png_bytes);
    let img = image::load_from_memory(&png_bytes)
        .map_err(|e| io::Error::new(io::ErrorKind::Other, format!("decode png: {e}")))?;
    let rgb = img.to_rgb8();

    let jpeg_path = png_path.with_extension("jpg");
    let tmp_path = png_path.with_extension("jpg.tmp");
    let guard = super::compressor_io::TmpGuard::new(tmp_path.clone());
    {
        let file = fs::File::create(&tmp_path)?;
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(file, quality);
        encoder
            .encode(
                rgb.as_raw(),
                rgb.width(),
                rgb.height(),
                image::ExtendedColorType::Rgb8,
            )
            .map_err(|e| io::Error::new(io::ErrorKind::Other, format!("encode jpeg: {e}")))?;
    }

    let jpeg_bytes = fs::read(&tmp_path)?;
    image::load_from_memory(&jpeg_bytes)
        .map_err(|e| io::Error::new(io::ErrorKind::Other, format!("verify jpeg: {e}")))?;
    let jpeg_sha256 = sha256_hex(&jpeg_bytes);
    fs::rename(&tmp_path, &jpeg_path)?;
    guard.persist();

    let jpeg_filename = jpeg_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| io::Error::new(io::ErrorKind::Other, "jpeg filename is not utf-8"))?
        .to_string();

    Ok(CompressionOutcome {
        jpeg_filename,
        png_bytes: png_bytes.len() as u64,
        jpeg_bytes: jpeg_bytes.len() as u64,
        png_sha256,
        jpeg_sha256,
    })
}

fn write_audit_line(
    storage: &FactStreamStorage,
    date: &str,
    status: &str,
    snapshot: &WindowSnapshot,
    png_path: &Path,
    outcome: &CompressionOutcome,
    error: Option<&str>,
) -> io::Result<()> {
    // Audit JSONL rows are stored under compression_audit.
    let line = serde_json::json!({
        "written_at": chrono::Utc::now().to_rfc3339(),
        "date": date,
        "status": status,
        "snapshot_id": snapshot.id,
        "png_path": png_path.display().to_string(),
        "jpeg_path": outcome.jpeg_filename,
        "png_bytes": outcome.png_bytes,
        "jpeg_bytes": outcome.jpeg_bytes,
        "png_sha256": outcome.png_sha256,
        "jpeg_sha256": outcome.jpeg_sha256,
        "error": error,
    });
    append_audit_json(storage, date, &line)
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        out.push_str(&format!("{:02x}", byte));
    }
    out
}

fn parse_date_dir(name: &str) -> Option<chrono::NaiveDate> {
    if name.len() != 10 {
        return None;
    }
    let date = chrono::NaiveDate::parse_from_str(name, "%Y-%m-%d").ok()?;
    if date.year() < 2000 {
        return None;
    }
    Some(date)
}

#[cfg(test)]
mod tests;
