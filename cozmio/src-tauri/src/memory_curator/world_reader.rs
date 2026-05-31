//! World projection reader for Memory Curator.
//!
//! Reads `world/days/<date>.md` (produced by `world_projector`) and returns
//! structured events starting from a cursor position. The cursor tracks how
//! many events have been consumed so the Curator doesn't re-process old data.
//!
//! Anchors:
//! - `docs/superpowers/specs/2026-05-28-memory-compression-flywheel-design.md`
//! - `docs/superpowers/specs/2026-05-25-bronze-silver-gold-anchor.md` (Silver → Gold)

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::world_projector::paths::WorldProjectorPaths;

// ---------- Cursor ----------

/// Tracks how far the Curator has consumed into the world projection.
/// Stored as JSON at `memory_curator/world_cursor.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorldCursor {
    /// ISO date string, e.g. "2026-05-28"
    pub date: String,
    /// Number of events already consumed (0-based index of next event to read)
    pub last_event_idx: usize,
}

impl WorldCursor {
    pub fn new(date: String) -> Self {
        Self {
            date,
            last_event_idx: 0,
        }
    }
}

/// Read cursor from disk. Returns a fresh cursor (idx=0) if the file doesn't
/// exist or the date has changed (cross-day reset).
pub fn read_cursor(cursor_path: &Path, today: &str) -> WorldCursor {
    let content = match std::fs::read_to_string(cursor_path) {
        Ok(c) => c,
        Err(_) => return WorldCursor::new(today.to_string()),
    };
    let cursor: WorldCursor = match serde_json::from_str(&content) {
        Ok(c) => c,
        Err(_) => return WorldCursor::new(today.to_string()),
    };
    // Cross-day reset: if the cursor's date doesn't match today, start fresh
    if cursor.date != today {
        return WorldCursor::new(today.to_string());
    }
    cursor
}

/// Write cursor to disk (atomic: .tmp + rename).
pub fn write_cursor(cursor_path: &Path, cursor: &WorldCursor) -> std::io::Result<()> {
    let json = serde_json::to_string_pretty(cursor)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let tmp_path = cursor_path.with_extension("json.tmp");
    std::fs::write(&tmp_path, &json)?;
    std::fs::rename(&tmp_path, cursor_path)?;
    Ok(())
}

// ---------- World events ----------

/// A single event parsed from `world/days/<date>.md`.
/// Fields are raw mechanical facts — no semantic labels.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldEvent {
    /// 0-based index in the file (for cursor tracking)
    pub idx: usize,
    /// Timestamp from the section header, e.g. "17:24:07"
    pub time: String,
    /// Event type: "Frame", "WindowChange", "Bootstrap"
    pub trigger: String,
    /// Process info from header, e.g. "pid=12996, process=chrome.exe"
    pub process_info: String,
    /// Full section body (may contain window_title, OCR text, frame_id, etc.)
    pub body: String,
}

/// Number of events to read per batch (balances context size vs coverage).
pub const DEFAULT_BATCH_SIZE: usize = 200;

/// Parse error for world projection reading.
#[derive(Debug)]
pub enum WorldReadError {
    Io(std::io::Error),
    DateMismatch { expected: String, actual: String },
}

impl std::fmt::Display for WorldReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WorldReadError::Io(e) => write!(f, "io error: {}", e),
            WorldReadError::DateMismatch { expected, actual } => {
                write!(
                    f,
                    "date mismatch: cursor says {}, but reading {}",
                    expected, actual
                )
            }
        }
    }
}

impl std::error::Error for WorldReadError {}

impl From<std::io::Error> for WorldReadError {
    fn from(e: std::io::Error) -> Self {
        WorldReadError::Io(e)
    }
}

/// Read events from `world/days/<date>.md` starting at `from_event_idx`.
///
/// Returns `(events, new_cursor_idx)` where `new_cursor_idx` is the number of
/// total events seen so far (cursor should be updated to this value).
///
/// If the file doesn't exist (no world projection for this date), returns
/// `(vec![], from_event_idx)` — no change.
pub fn read_world_projection(
    world_paths: &WorldProjectorPaths,
    date: &str,
    from_event_idx: usize,
    batch_size: usize,
) -> Result<(Vec<WorldEvent>, usize), WorldReadError> {
    let date_obj = match chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d") {
        Ok(d) => d,
        Err(_) => return Ok((vec![], from_event_idx)),
    };
    let md_path = world_paths.day_md_path(date_obj);
    if !md_path.exists() {
        return Ok((vec![], from_event_idx));
    }

    let content = std::fs::read_to_string(&md_path)?;
    let events = parse_world_md(&content);

    let total_events = events.len();
    if from_event_idx >= total_events {
        return Ok((vec![], total_events));
    }

    let end_idx = std::cmp::min(from_event_idx + batch_size, total_events);
    let batch = events[from_event_idx..end_idx].to_vec();

    Ok((batch, end_idx))
}

/// Parse `world/days/<date>.md` into a list of WorldEvents.
///
/// The file format is:
/// ```markdown
/// ---
/// frontmatter
/// ---
///
/// ## HH:MM:SS Trigger [pid=N, process=...]
/// body lines...
///
/// ## HH:MM:SS Frame [pid=?, process=...]
/// body lines...
/// ```
///
/// Each `## ` header starts a new event. The frontmatter (between `---`) is skipped.
fn parse_world_md(content: &str) -> Vec<WorldEvent> {
    let mut events = Vec::new();
    let mut in_frontmatter = false;
    let mut frontmatter_count = 0;
    let mut current_event: Option<PartialEvent> = None;

    for line in content.lines() {
        // Skip frontmatter (between first and second ---)
        if line.trim() == "---" {
            frontmatter_count += 1;
            if frontmatter_count <= 2 {
                in_frontmatter = frontmatter_count == 1;
                continue;
            }
        }
        if in_frontmatter {
            continue;
        }

        // New event header: ## HH:MM:SS Trigger [pid=N, process=...]
        if let Some(rest) = line.strip_prefix("## ") {
            // Flush previous event
            if let Some(evt) = current_event.take() {
                events.push(evt.to_world_event(events.len()));
            }
            current_event = Some(PartialEvent::parse_header(rest));
        } else if let Some(ref mut evt) = current_event {
            // Accumulate body lines
            if !evt.body.is_empty() || !line.trim().is_empty() {
                if !evt.body.is_empty() {
                    evt.body.push('\n');
                }
                evt.body.push_str(line);
            }
        }
    }
    // Flush last event
    if let Some(evt) = current_event.take() {
        events.push(evt.to_world_event(events.len()));
    }

    events
}

/// Intermediate parse state for a single event.
struct PartialEvent {
    time: String,
    trigger: String,
    process_info: String,
    body: String,
}

impl PartialEvent {
    /// Parse a header line like "17:24:07 Frame [pid=?, process=chrome.exe]"
    fn parse_header(header: &str) -> Self {
        // Split: "HH:MM:SS Trigger [rest]"
        let parts: Vec<&str> = header.splitn(2, ' ').collect();
        let time = parts.first().unwrap_or(&"").to_string();
        let rest = parts.get(1).unwrap_or(&"");

        // Split: "Trigger [pid=..., process=...]"
        let bracket_start = rest.find('[');
        let (trigger, process_info) = if let Some(idx) = bracket_start {
            let t = rest[..idx].trim().to_string();
            let p = rest[idx..].to_string();
            (t, p)
        } else {
            (rest.trim().to_string(), String::new())
        };

        Self {
            time,
            trigger,
            process_info,
            body: String::new(),
        }
    }

    fn to_world_event(self, idx: usize) -> WorldEvent {
        WorldEvent {
            idx,
            time: self.time,
            trigger: self.trigger,
            process_info: self.process_info,
            body: self.body,
        }
    }
}

// ---------- Tests ----------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory_curator::paths::CuratorPaths;

    #[test]
    fn cursor_round_trip() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("cursor.json");
        let cursor = WorldCursor {
            date: "2026-05-28".to_string(),
            last_event_idx: 42,
        };
        write_cursor(&path, &cursor).unwrap();
        let loaded = read_cursor(&path, "2026-05-28");
        assert_eq!(loaded, cursor);
    }

    #[test]
    fn cursor_cross_day_reset() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("cursor.json");
        let cursor = WorldCursor {
            date: "2026-05-28".to_string(),
            last_event_idx: 100,
        };
        write_cursor(&path, &cursor).unwrap();
        // Reading with a different date → reset to 0
        let loaded = read_cursor(&path, "2026-05-29");
        assert_eq!(loaded.date, "2026-05-29");
        assert_eq!(loaded.last_event_idx, 0);
    }

    #[test]
    fn cursor_missing_file_returns_fresh() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("nonexistent.json");
        let cursor = read_cursor(&path, "2026-05-28");
        assert_eq!(cursor.date, "2026-05-28");
        assert_eq!(cursor.last_event_idx, 0);
    }

    #[test]
    fn parse_world_md_basic() {
        let md = "\
---
generated_at: 2026-05-28T09:00:00Z
---

## 09:00:01 WindowChange [pid=1234, process=chrome.exe]
window_title: Google Chrome
screen_rect: x=0, y=0, w=1920, h=1080

## 09:00:02 Frame [pid=?, process=chrome.exe]
window_title: Google Chrome
frame_id: 01KSPYBXM9ED8352K657DN6733
```ocr
Hello World
```
";
        let events = parse_world_md(md);
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].time, "09:00:01");
        assert_eq!(events[0].trigger, "WindowChange");
        assert!(events[0].process_info.contains("chrome.exe"));
        assert!(events[0].body.contains("window_title: Google Chrome"));
        assert_eq!(events[1].time, "09:00:02");
        assert_eq!(events[1].trigger, "Frame");
        assert!(events[1]
            .body
            .contains("frame_id: 01KSPYBXM9ED8352K657DN6733"));
        assert!(events[1].body.contains("Hello World"));
    }

    #[test]
    fn parse_world_md_empty_frontmatter_only() {
        let md = "\
---
generated_at: 2026-05-28T09:00:00Z
---
";
        let events = parse_world_md(md);
        assert_eq!(events.len(), 0);
    }

    #[test]
    fn parse_world_md_no_frontmatter() {
        let md = "\
## 10:00:00 Frame [pid=?, process=code.exe]
window_title: VS Code
";
        let events = parse_world_md(md);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].trigger, "Frame");
    }

    #[test]
    fn read_world_projection_batch() {
        let tmp = tempfile::tempdir().unwrap();
        let world_paths = WorldProjectorPaths::from_data_dir(tmp.path());
        world_paths.ensure_dirs().unwrap();

        // Write a test day file
        let date = chrono::NaiveDate::from_ymd_opt(2026, 5, 28).unwrap();
        let md_path = world_paths.day_md_path(date);
        let mut md = String::from("---\n---\n");
        for i in 0..5 {
            md.push_str(&format!(
                "## 10:00:{:02} Frame [pid=?, process=test.exe]\nwindow_title: Test {}\n",
                i, i
            ));
        }
        std::fs::write(&md_path, &md).unwrap();

        // Read first batch (3 events)
        let (batch, cursor) = read_world_projection(&world_paths, "2026-05-28", 0, 3).unwrap();
        assert_eq!(batch.len(), 3);
        assert_eq!(cursor, 3);
        assert_eq!(batch[0].time, "10:00:00");
        assert_eq!(batch[2].time, "10:00:02");

        // Read second batch from cursor
        let (batch2, cursor2) =
            read_world_projection(&world_paths, "2026-05-28", cursor, 3).unwrap();
        assert_eq!(batch2.len(), 2);
        assert_eq!(cursor2, 5);
        assert_eq!(batch2[0].time, "10:00:03");

        // Read beyond end
        let (batch3, cursor3) =
            read_world_projection(&world_paths, "2026-05-28", cursor2, 3).unwrap();
        assert_eq!(batch3.len(), 0);
        assert_eq!(cursor3, 5);
    }

    #[test]
    fn read_world_projection_missing_file() {
        let tmp = tempfile::tempdir().unwrap();
        let world_paths = WorldProjectorPaths::from_data_dir(tmp.path());
        world_paths.ensure_dirs().unwrap();

        let (batch, cursor) = read_world_projection(&world_paths, "2026-05-28", 0, 200).unwrap();
        assert_eq!(batch.len(), 0);
        assert_eq!(cursor, 0);
    }

    #[test]
    fn world_cursor_path_is_correct() {
        let base = PathBuf::from("/tmp/test-cozmio");
        let p = CuratorPaths::from_data_dir(&base);
        assert_eq!(
            p.world_cursor_path(),
            base.join("memory_curator").join("world_cursor.json")
        );
    }
}
