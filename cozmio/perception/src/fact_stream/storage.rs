//! Fact-stream storage (inlined from cozmio_memory).

use std::fs;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use super::schema::{VisualRef, WindowSnapshot};

pub struct FactStreamStorage {
    base_dir: PathBuf,
}

impl FactStreamStorage {
    pub fn new(data_dir: &Path) -> Self {
        let base_dir = data_dir
            .join("perception")
            .join("events")
            .join("fact_stream");
        Self { base_dir }
    }

    pub fn base_dir(&self) -> &Path {
        &self.base_dir
    }

    pub fn day_path(&self, date: &str) -> PathBuf {
        self.base_dir.join(date)
    }

    pub fn snapshots_path(&self, date: &str) -> PathBuf {
        self.day_path(date).join("snapshots.jsonl")
    }

    pub fn screenshots_dir(&self, date: &str) -> PathBuf {
        self.day_path(date).join("screenshots")
    }

    pub fn append_snapshot(&self, snapshot: &WindowSnapshot) -> std::io::Result<()> {
        let date = timestamp_to_date(snapshot.timestamp);
        let dir = self.day_path(&date);
        fs::create_dir_all(&dir)?;

        let screenshots_dir = self.screenshots_dir(&date);
        if !screenshots_dir.exists() {
            fs::create_dir_all(&screenshots_dir)?;
        }

        let path = self.snapshots_path(&date);
        let line = serde_json::to_string(snapshot)?;
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)?;
        writeln!(file, "{}", line)?;
        file.flush()?;

        self.update_index()?;
        Ok(())
    }

    pub fn write_screenshot(
        &self,
        date: &str,
        id: &str,
        png_bytes: &[u8],
    ) -> std::io::Result<VisualRef> {
        let dir = self.screenshots_dir(date);
        fs::create_dir_all(&dir)?;

        let final_name = format!("{}.png", id);
        let tmp_name = format!("{}.png.tmp", id);
        let tmp_path = dir.join(&tmp_name);
        let final_path = dir.join(&final_name);

        match fs::write(&tmp_path, png_bytes).and_then(|_| fs::rename(&tmp_path, &final_path)) {
            Ok(()) => Ok(VisualRef::Png { path: final_name }),
            Err(err) if is_disk_full_error(&err) => {
                let _ = fs::remove_file(&tmp_path);
                log::warn!(
                    "[fact_stream::storage] disk full while writing PNG screenshot {}; attempting JPEG fallback",
                    id
                );
                let jpeg_name = format!("{}.jpg", id);
                let jpeg_path = dir.join(&jpeg_name);
                save_png_bytes_as_jpeg(png_bytes, &jpeg_path)?;
                Ok(VisualRef::Jpeg { path: jpeg_name })
            }
            Err(err) => {
                let _ = fs::remove_file(&tmp_path);
                Err(err)
            }
        }
    }

    pub fn read_range(&self, from_ts: i64, to_ts: i64) -> std::io::Result<Vec<WindowSnapshot>> {
        let mut results = Vec::new();
        let from_date = timestamp_to_date(from_ts);
        let to_date = timestamp_to_date(to_ts);

        let mut current = from_date;
        while current <= to_date {
            let path = self.snapshots_path(&current);
            if path.exists() {
                let file = fs::File::open(&path)?;
                let reader = std::io::BufReader::new(file);
                for line in reader.lines() {
                    let line = line?;
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    match serde_json::from_str::<WindowSnapshot>(trimmed) {
                        Ok(snap) => {
                            if snap.timestamp >= from_ts && snap.timestamp <= to_ts {
                                results.push(snap);
                            }
                        }
                        Err(_) => continue,
                    }
                }
            }
            current = next_date(&current);
        }

        results.sort_by_key(|s| s.timestamp_ms);
        Ok(results)
    }

    pub fn read_latest(&self) -> std::io::Result<Option<WindowSnapshot>> {
        let index = self.read_index()?;
        let last_day = match index.and_then(|idx| idx.last_day) {
            Some(d) => d,
            None => return Ok(None),
        };

        let path = self.snapshots_path(&last_day);
        if !path.exists() {
            return Ok(None);
        }

        let file = fs::File::open(&path)?;
        let reader = std::io::BufReader::new(file);
        let mut latest: Option<WindowSnapshot> = None;
        for line in reader.lines() {
            let line = line?;
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Ok(snap) = serde_json::from_str::<WindowSnapshot>(trimmed) {
                latest = Some(snap);
            }
        }
        Ok(latest)
    }

    pub fn rewrite_snapshots(
        &self,
        date: &str,
        snapshots: &[WindowSnapshot],
    ) -> std::io::Result<()> {
        let path = self.snapshots_path(date);
        let tmp_path = path.with_extension("jsonl.tmp");
        {
            let mut file = fs::File::create(&tmp_path)?;
            for snap in snapshots {
                let line = serde_json::to_string(snap)?;
                writeln!(file, "{}", line)?;
            }
            file.flush()?;
        }
        fs::rename(&tmp_path, &path)?;
        Ok(())
    }

    pub fn delete_screenshot(&self, date: &str, filename: &str) -> std::io::Result<()> {
        let path = self.screenshots_dir(date).join(filename);
        if path.exists() {
            fs::remove_file(&path)?;
        }
        Ok(())
    }

    pub fn update_index(&self) -> std::io::Result<()> {
        let mut days: Vec<String> = Vec::new();
        if self.base_dir.exists() {
            for entry in fs::read_dir(&self.base_dir)? {
                let entry = entry?;
                if entry.file_type()?.is_dir() {
                    if let Some(name) = entry.file_name().to_str() {
                        if name.len() == 10 && name.contains('-') {
                            days.push(name.to_string());
                        }
                    }
                }
            }
        }
        days.sort();

        let index_path = self.base_dir.join("INDEX.json");
        let index = serde_json::json!({
            "first_day": days.first(),
            "last_day": days.last(),
        });
        fs::write(&index_path, serde_json::to_string_pretty(&index)?)?;
        Ok(())
    }

    fn read_index(&self) -> std::io::Result<Option<IndexData>> {
        let path = self.base_dir.join("INDEX.json");
        if !path.exists() {
            return Ok(None);
        }
        let content = fs::read_to_string(&path)?;
        let val: serde_json::Value = serde_json::from_str(&content)?;
        Ok(Some(IndexData {
            first_day: val
                .get("first_day")
                .and_then(|v| v.as_str())
                .map(String::from),
            last_day: val
                .get("last_day")
                .and_then(|v| v.as_str())
                .map(String::from),
        }))
    }
}

fn is_disk_full_error(err: &std::io::Error) -> bool {
    matches!(err.raw_os_error(), Some(28) | Some(112))
}

fn save_png_bytes_as_jpeg(png_bytes: &[u8], path: &Path) -> std::io::Result<()> {
    let img = image::load_from_memory(png_bytes)
        .map_err(|e| std::io::Error::other(format!("decode png: {e}")))?;
    let rgb = img.to_rgb8();

    let tmp_path = path.with_extension("jpg.tmp");
    {
        let file = fs::File::create(&tmp_path)?;
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(file, 80);
        encoder
            .encode(
                rgb.as_raw(),
                rgb.width(),
                rgb.height(),
                image::ExtendedColorType::Rgb8,
            )
            .map_err(|e| std::io::Error::other(format!("encode jpeg: {e}")))?;
    }
    fs::rename(&tmp_path, path)?;
    Ok(())
}

struct IndexData {
    #[allow(dead_code)]
    first_day: Option<String>,
    last_day: Option<String>,
}

pub fn timestamp_to_date(ts: i64) -> String {
    use chrono::TimeZone;
    chrono::Local
        .timestamp_opt(ts, 0)
        .single()
        .map(|dt| dt.format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| "1970-01-01".to_string())
}

fn next_date(date: &str) -> String {
    use chrono::NaiveDate;
    let parsed = NaiveDate::parse_from_str(date, "%Y-%m-%d");
    match parsed {
        Ok(d) => d
            .succ_opt()
            .map(|d| d.format("%Y-%m-%d").to_string())
            .unwrap_or_else(|| date.to_string()),
        Err(_) => date.to_string(),
    }
}
