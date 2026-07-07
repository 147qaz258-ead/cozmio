//! Mechanical Time Index (Plan 15 RP-5).
//!
//! Creates a mechanical time index under:
//!   world/time_index/YYYY-MM-DD.md
//!   world/time_index/latest.md
//!
//! The time index is a directory, not a summary. It includes time
//! buckets and pointers to source files.
//!
//! Allowed mechanical extraction:
//! - source path
//! - mtime
//! - bytes
//! - line count
//! - literal process/window names found in existing world/event files
//! - frame/segment counts if available
//! - trace file line counts
//!
//! Forbidden:
//! - no inferred user activity labels
//! - no topic labels
//! - no task labels
//! - no generated summaries

use std::path::Path;

/// Build a time index for a given date.
///
/// Scans world/days/<date>.md, world/sessions/*.md, and traces for the date,
/// then writes world/time_index/<date>.md with mechanical facts only.
pub fn build_time_index(data_dir: &Path, date: &str) -> Result<String, String> {
    let app_paths = crate::utils::paths::AppPaths::new(data_dir);
    let world_root = app_paths.state.world;
    let memory_root = data_dir.join("memory");
    let mut sections: Vec<String> = Vec::new();

    // Scan world/days/<date>.md
    let day_path = world_root.join("days").join(format!("{}.md", date));
    if day_path.exists() {
        let meta = std::fs::metadata(&day_path)
            .map_err(|e| format!("metadata {}: {}", day_path.display(), e))?;
        let content = std::fs::read_to_string(&day_path)
            .map_err(|e| format!("read {}: {}", day_path.display(), e))?;
        let line_count = content.lines().count();
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| {
                t.duration_since(std::time::UNIX_EPOCH)
                    .ok()
                    .map(|d| chrono::DateTime::from_timestamp(d.as_secs() as i64, 0))
            })
            .flatten()
            .map(|dt| dt.to_rfc3339())
            .unwrap_or_default();

        let mut section = format!(
            "## state/world/days/{}.md\n\n- path: `state/world/days/{}.md`\n- mtime: {}\n- bytes: {}\n- lines: {}\n",
            date, date, mtime, meta.len(), line_count
        );

        // Extract literal window/process names from the content
        let windows = extract_window_names(&content);
        if !windows.is_empty() {
            section.push_str("- windows:\n");
            for w in &windows {
                section.push_str(&format!("  - {}\n", w));
            }
        }

        sections.push(section);
    }

    // Scan world/sessions/*.md for the date
    let sessions_dir = app_paths.state.sessions_root;
    if sessions_dir.exists() {
        if let Ok(entries) = std::fs::read_dir(&sessions_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().map(|e| e == "md").unwrap_or(false) {
                    let meta = match std::fs::metadata(&path) {
                        Ok(m) => m,
                        Err(_) => continue,
                    };
                    let content = match std::fs::read_to_string(&path) {
                        Ok(c) => c,
                        Err(_) => continue,
                    };

                    // Check if this session file has content for this date
                    if !content.contains(date) {
                        continue;
                    }

                    let line_count = content.lines().count();
                    let mtime = meta
                        .modified()
                        .ok()
                        .and_then(|t| {
                            t.duration_since(std::time::UNIX_EPOCH)
                                .ok()
                                .map(|d| chrono::DateTime::from_timestamp(d.as_secs() as i64, 0))
                        })
                        .flatten()
                        .map(|dt| dt.to_rfc3339())
                        .unwrap_or_default();

                    let fname = path.file_name().unwrap().to_string_lossy();
                    sections.push(format!(
                        "## state/self/sessions/{}\n\n- path: `state/self/sessions/{}`\n- mtime: {}\n- bytes: {}\n- lines: {}\n",
                        fname, fname, mtime, meta.len(), line_count
                    ));
                }
            }
        }
    }

    // Scan traces/model_runs/<date>.jsonl
    let trace_path = app_paths
        .output
        .trace_model_runs_dir
        .join(format!("{}.jsonl", date));
    if trace_path.exists() {
        let meta = std::fs::metadata(&trace_path)
            .map_err(|e| format!("metadata {}: {}", trace_path.display(), e))?;
        let content = std::fs::read_to_string(&trace_path)
            .map_err(|e| format!("read {}: {}", trace_path.display(), e))?;
        let line_count = content.lines().count();
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| {
                t.duration_since(std::time::UNIX_EPOCH)
                    .ok()
                    .map(|d| chrono::DateTime::from_timestamp(d.as_secs() as i64, 0))
            })
            .flatten()
            .map(|dt| dt.to_rfc3339())
            .unwrap_or_default();

        sections.push(format!(
            "## output/logs/trace/model_runs/{}.jsonl\n\n- path: `output/logs/trace/model_runs/{}.jsonl`\n- mtime: {}\n- bytes: {}\n- lines: {}\n",
            date, date, mtime, meta.len(), line_count
        ));
    }

    // Scan memory/chunks/<date>/
    let chunks_dir = memory_root.join("chunks").join(date);
    if chunks_dir.exists() {
        let mut chunk_count = 0u32;
        let mut total_bytes = 0u64;
        if let Ok(entries) = std::fs::read_dir(&chunks_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().map(|e| e == "md").unwrap_or(false) {
                    chunk_count += 1;
                    if let Ok(meta) = std::fs::metadata(&path) {
                        total_bytes += meta.len();
                    }
                }
            }
        }
        if chunk_count > 0 {
            sections.push(format!(
                "## memory/chunks/{}/\n\n- path: `memory/chunks/{}/`\n- chunk_count: {}\n- total_bytes: {}\n",
                date, date, chunk_count, total_bytes
            ));
        }
    }

    if sections.is_empty() {
        return Ok(format!(
            "# Time Index: {}\n\nNo data found for this date.\n",
            date
        ));
    }

    let mut output = format!("# Time Index: {}\n\n", date);
    output.push_str(&format!(
        "generated_at: {}\n\n",
        chrono::Utc::now().to_rfc3339()
    ));
    for section in sections {
        output.push_str(&section);
        output.push('\n');
    }

    Ok(output)
}

/// Extract literal window/process names from world file content.
/// Looks for patterns like `## HH:MM:SS <Trigger> [pid=N, process=...]`
/// and `## HH:MM:SS Frame [pid=?, process=...]`.
fn extract_window_names(content: &str) -> Vec<String> {
    let mut names = Vec::new();
    for line in content.lines() {
        if line.starts_with("## ") {
            // Extract process name from brackets
            if let Some(start) = line.find("process=") {
                let rest = &line[start + 8..];
                if let Some(end) = rest.find(']') {
                    let name = rest[..end].trim().to_string();
                    if !name.is_empty() && !names.contains(&name) {
                        names.push(name);
                    }
                }
            }
            // Extract window title if present
            if let Some(start) = line.find("window=") {
                let rest = &line[start + 7..];
                if let Some(end) = rest.find(']') {
                    let name = rest[..end].trim().to_string();
                    if !name.is_empty() && !names.contains(&name) {
                        names.push(name);
                    }
                }
            }
        }
    }
    names
}

/// Write the time index for a given date atomically.
pub fn write_time_index(data_dir: &Path, date: &str) -> Result<String, String> {
    let index_dir = crate::utils::paths::AppPaths::new(data_dir)
        .state
        .time_index_dir();
    std::fs::create_dir_all(&index_dir).map_err(|e| format!("create time_index dir: {}", e))?;

    let content = build_time_index(data_dir, date)?;

    let date_path = index_dir.join(format!("{}.md", date));
    let latest_path = index_dir.join("latest.md");

    // Atomic write
    let tmp = date_path.with_extension("tmp");
    std::fs::write(&tmp, &content).map_err(|e| format!("write tmp: {}", e))?;
    std::fs::rename(&tmp, &date_path).map_err(|e| format!("rename: {}", e))?;

    // Update latest.md symlink/copy
    let tmp_latest = latest_path.with_extension("tmp");
    std::fs::write(&tmp_latest, &content).map_err(|e| format!("write tmp latest: {}", e))?;
    std::fs::rename(&tmp_latest, &latest_path).map_err(|e| format!("rename latest: {}", e))?;

    Ok(date_path.display().to_string())
}

/// Get today's date string in YYYY-MM-DD format.
pub fn today_date() -> String {
    chrono::Utc::now().format("%Y-%m-%d").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path();
        std::fs::create_dir_all(data_dir.join("state").join("world").join("days")).unwrap();
        std::fs::create_dir_all(data_dir.join("state").join("world").join("sessions")).unwrap();
        std::fs::create_dir_all(data_dir.join("state").join("world").join("time_index")).unwrap();
        std::fs::create_dir_all(data_dir.join("memory").join("chunks")).unwrap();
        std::fs::create_dir_all(data_dir.join("traces").join("model_runs")).unwrap();
        tmp
    }

    #[test]
    fn time_index_with_day_file() {
        let tmp = setup();
        let data_dir = tmp.path();
        let date = "2026-06-03";

        let day_content =
            "# 2026-06-03\n\n## 14:20:30 Focus [pid=1234, process=Code.exe]\n\nHello\n";
        std::fs::write(
            data_dir
                .join("state")
                .join("world")
                .join("days")
                .join(format!("{}.md", date)),
            day_content,
        )
        .unwrap();

        let index = build_time_index(data_dir, date).unwrap();
        assert!(index.contains("world/days/2026-06-03.md"));
        assert!(index.contains("Code.exe"));
        assert!(index.contains("bytes:"));
        assert!(index.contains("lines:"));
    }

    #[test]
    fn time_index_with_trace_file() {
        let tmp = setup();
        let data_dir = tmp.path();
        let date = "2026-06-03";

        std::fs::write(
            data_dir
                .join("traces")
                .join("model_runs")
                .join(format!("{}.jsonl", date)),
            "{\"event\":\"start\"}\n{\"event\":\"end\"}\n",
        )
        .unwrap();

        let index = build_time_index(data_dir, date).unwrap();
        assert!(index.contains("traces/model_runs/2026-06-03.jsonl"));
        assert!(index.contains("lines: 2"));
    }

    #[test]
    fn time_index_empty_date() {
        let tmp = setup();
        let data_dir = tmp.path();
        let index = build_time_index(data_dir, "2099-01-01").unwrap();
        assert!(index.contains("No data found"));
    }

    #[test]
    fn write_time_index_creates_files() {
        let tmp = setup();
        let data_dir = tmp.path();
        let date = "2026-06-03";

        std::fs::write(
            data_dir
                .join("state")
                .join("world")
                .join("days")
                .join(format!("{}.md", date)),
            "# test\n",
        )
        .unwrap();

        write_time_index(data_dir, date).unwrap();

        assert!(data_dir
            .join("world")
            .join("time_index")
            .join(format!("{}.md", date))
            .exists());
        assert!(data_dir
            .join("world")
            .join("time_index")
            .join("latest.md")
            .exists());
    }

    #[test]
    fn extract_window_names_finds_processes() {
        let content = "## 14:20:30 Focus [pid=1234, process=Code.exe]\n\nHello\n## 14:21:00 Frame [pid=5678, process=chrome.exe]\n";
        let names = extract_window_names(content);
        assert!(names.contains(&"Code.exe".to_string()));
        assert!(names.contains(&"chrome.exe".to_string()));
    }

    #[test]
    fn extract_window_names_deduplicates() {
        let content = "## 14:20:30 Focus [pid=1, process=Code.exe]\n## 14:21:00 Focus [pid=2, process=Code.exe]\n";
        let names = extract_window_names(content);
        assert_eq!(names.len(), 1);
    }
}
