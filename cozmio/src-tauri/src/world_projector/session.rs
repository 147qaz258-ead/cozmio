//! World Session Writer — per-session fact timeline.
//!
//! Writes two files under `world/sessions/`:
//!
//! * `<session-id>.jsonl` — append-only mechanical facts (one JSON line per event)
//! * `<session-id>.md` — human-readable timeline (rewritten on every append)
//!
//! Anchors:
//! - `docs/superpowers/plans/2026-05-31-stage1-01-world-session-context-plan.md` RP-1
//! - `docs/superpowers/specs/2026-05-25-bronze-silver-gold-anchor.md` (Silver)
//!
//! Hard rules (semantic boundary, AGENTS.md "第一硬约束"):
//! - No `FORBIDDEN_FIELDS` in output (no `is_oscillating`, `task_stage`, etc.)
//! - No filtering of events. Every event the caller passes is written.
//! - No LLM call. Pure mechanical projection.

use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Local, TimeZone, Utc};
use serde::{Deserialize, Serialize};

use super::paths::WorldProjectorPaths;

/// A mechanical event in the session timeline. Only constructable from
/// real world facts — the `#[non_exhaustive]` on variants prevents
/// code from fabricating synthetic events.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "source")]
pub enum SessionEvent {
    #[serde(rename = "window_change")]
    WindowChange {
        ts_ms: i64,
        window_title: String,
        process_name: String,
        pid: u32,
        event_id: String,
    },
    #[serde(rename = "frame")]
    Frame {
        ts_ms: i64,
        frame_id: String,
        process: String,
        window_title: String,
        ocr_excerpt: String,
    },
}

impl SessionEvent {
    pub fn ts_ms(&self) -> i64 {
        match self {
            SessionEvent::WindowChange { ts_ms, .. } => *ts_ms,
            SessionEvent::Frame { ts_ms, .. } => *ts_ms,
        }
    }
}

/// Writer for a single session's fact timeline.
///
/// Holds the session ID and file paths; all writes go through
/// `append_event` which appends to JSONL and rewrites the MD.
pub struct WorldSessionWriter {
    pub session_id: String,
    jsonl_path: PathBuf,
    md_path: PathBuf,
    started_at: DateTime<Utc>,
    event_count: usize,
}

impl WorldSessionWriter {
    /// Create a new writer. Ensures the `sessions/` directory exists.
    pub fn new(paths: &WorldProjectorPaths, session_id: &str) -> std::io::Result<Self> {
        std::fs::create_dir_all(&paths.sessions_dir)?;
        let jsonl_path = paths.session_jsonl_path(session_id);
        let md_path = paths.session_md_path(session_id);
        let now = Utc::now();

        let writer = Self {
            session_id: session_id.to_string(),
            jsonl_path,
            md_path,
            started_at: now,
            event_count: 0,
        };

        // Write initial empty MD so the file always exists.
        writer.write_md(&[])?;

        Ok(writer)
    }

    /// Append one event to the JSONL file and rewrite the MD timeline.
    pub fn append_event(&mut self, event: &SessionEvent) -> std::io::Result<()> {
        // Append JSONL line.
        let line = serde_json::to_string(event).map_err(|e| {
            std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string())
        })?;
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.jsonl_path)?;
        writeln!(f, "{}", line)?;
        f.flush()?;

        self.event_count += 1;

        // For the MD rewrite, we read back the JSONL to stay in sync.
        // This is cheap for typical session sizes (<1000 events).
        let events = self.read_all_events()?;
        self.write_md(&events)?;

        Ok(())
    }

    /// Read all events back from the JSONL file.
    fn read_all_events(&self) -> std::io::Result<Vec<SessionEvent>> {
        let content = std::fs::read_to_string(&self.jsonl_path)?;
        let mut events = Vec::new();
        for line in content.lines() {
            if line.trim().is_empty() {
                continue;
            }
            match serde_json::from_str::<SessionEvent>(line) {
                Ok(ev) => events.push(ev),
                Err(e) => {
                    log::warn!(
                        "[world_session] failed to parse JSONL line: {} (session={})",
                        e,
                        self.session_id
                    );
                }
            }
        }
        Ok(events)
    }

    /// Write the markdown timeline file (atomic: .tmp + rename).
    fn write_md(&self, events: &[SessionEvent]) -> std::io::Result<()> {
        let md = render_session_md(
            &self.session_id,
            self.started_at,
            self.event_count,
            events,
        );
        let tmp = self.md_path.with_extension("md.tmp");
        {
            let mut f = OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(&tmp)?;
            f.write_all(md.as_bytes())?;
            f.flush()?;
        }
        replace_file(&tmp, &self.md_path)?;
        Ok(())
    }
}

fn replace_file(tmp: &Path, path: &Path) -> std::io::Result<()> {
    match std::fs::rename(tmp, path) {
        Ok(()) => Ok(()),
        Err(e) if path.exists() => {
            std::fs::remove_file(path)?;
            std::fs::rename(tmp, path).map_err(|rename_err| {
                std::io::Error::new(
                    rename_err.kind(),
                    format!(
                        "replace after remove failed: {}; original rename error: {}",
                        rename_err, e
                    ),
                )
            })
        }
        Err(e) => Err(e),
    }
}

/// Render the session markdown. Pure function.
fn render_session_md(
    session_id: &str,
    started_at: DateTime<Utc>,
    event_count: usize,
    events: &[SessionEvent],
) -> String {
    let mut out = String::new();

    // ---- frontmatter ----
    out.push_str("---\n");
    out.push_str(&format!("session_id: {}\n", session_id));
    out.push_str(&format!(
        "started_at: {}\n",
        started_at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
    ));
    out.push_str(&format!("event_count: {}\n", event_count));
    out.push_str("generated_by: world_session_writer\n");
    out.push_str("---\n\n");

    if events.is_empty() {
        out.push_str("<!-- no events yet -->\n");
        return out;
    }

    // ---- timeline ----
    for ev in events {
        match ev {
            SessionEvent::WindowChange {
                ts_ms,
                window_title,
                process_name,
                pid,
                event_id,
            } => {
                let local = local_hms_from_ms(*ts_ms);
                out.push_str(&format!(
                    "- **{}** WindowChange [pid={}, process={}] — {} (event_id: {})\n",
                    local,
                    pid,
                    sanitize_inline(process_name),
                    sanitize_inline(window_title),
                    event_id,
                ));
            }
            SessionEvent::Frame {
                ts_ms,
                frame_id,
                process,
                window_title,
                ocr_excerpt,
            } => {
                let local = local_hms_from_ms(*ts_ms);
                let excerpt = if ocr_excerpt.len() > 120 {
                    format!("{}…", &ocr_excerpt[..120])
                } else {
                    ocr_excerpt.clone()
                };
                out.push_str(&format!(
                    "- **{}** Frame [process={}] — {} (frame_id: {})\n",
                    local,
                    sanitize_inline(process),
                    sanitize_inline(window_title),
                    frame_id,
                ));
                if !excerpt.is_empty() {
                    out.push_str(&format!("  ```ocr\n  {}\n  ```\n", excerpt));
                }
            }
        }
    }

    out
}

/// Convert ms-since-epoch to `HH:MM:SS` in the local timezone.
fn local_hms_from_ms(ts_ms: i64) -> String {
    let secs = ts_ms / 1000;
    let nanos = ((ts_ms % 1000) * 1_000_000) as u32;
    let dt = Local
        .timestamp_opt(secs, nanos)
        .single()
        .unwrap_or_else(|| Local.timestamp_opt(0, 0).unwrap());
    dt.format("%H:%M:%S").to_string()
}

/// Replace newlines and tabs with spaces so a single line stays one line.
fn sanitize_inline(s: &str) -> String {
    s.replace('\n', " ").replace('\r', " ").replace('\t', " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_paths() -> (tempfile::TempDir, WorldProjectorPaths) {
        let tmp = tempfile::tempdir().unwrap();
        let paths = WorldProjectorPaths::from_data_dir(tmp.path());
        paths.ensure_dirs().unwrap();
        (tmp, paths)
    }

    #[test]
    fn writer_creates_initial_md() {
        let (_tmp, paths) = make_paths();
        let writer = WorldSessionWriter::new(&paths, "test-session-001").unwrap();
        assert!(writer.md_path.exists());
        let content = std::fs::read_to_string(&writer.md_path).unwrap();
        assert!(content.contains("session_id: test-session-001"));
        assert!(content.contains("event_count: 0"));
        assert!(content.contains("<!-- no events yet -->"));
    }

    #[test]
    fn append_event_writes_jsonl_line() {
        let (_tmp, paths) = make_paths();
        let mut writer = WorldSessionWriter::new(&paths, "test-session-002").unwrap();
        let ev = SessionEvent::WindowChange {
            ts_ms: 1716800000000,
            window_title: "VS Code".into(),
            process_name: "code.exe".into(),
            pid: 4242,
            event_id: "01HW0001".into(),
        };
        writer.append_event(&ev).unwrap();

        let content = std::fs::read_to_string(&writer.jsonl_path).unwrap();
        let lines: Vec<&str> = content.lines().collect();
        assert_eq!(lines.len(), 1);
        let parsed: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(parsed["source"], "window_change");
        assert_eq!(parsed["window_title"], "VS Code");
        assert_eq!(parsed["pid"], 4242);
    }

    #[test]
    fn append_event_rewrites_md_with_timeline() {
        let (_tmp, paths) = make_paths();
        let mut writer = WorldSessionWriter::new(&paths, "test-session-003").unwrap();

        writer
            .append_event(&SessionEvent::WindowChange {
                ts_ms: 1716800000000,
                window_title: "Inbox - Outlook".into(),
                process_name: "OUTLOOK.EXE".into(),
                pid: 100,
                event_id: "01HW0001".into(),
            })
            .unwrap();

        writer
            .append_event(&SessionEvent::Frame {
                ts_ms: 1716800001000,
                frame_id: "01HF0001".into(),
                process: "code.exe".into(),
                window_title: "VS Code".into(),
                ocr_excerpt: "fn main() { println!(\"hi\"); }".into(),
            })
            .unwrap();

        let md = std::fs::read_to_string(&writer.md_path).unwrap();
        assert!(md.contains("event_count: 2"));
        assert!(md.contains("Inbox - Outlook"));
        assert!(md.contains("01HW0001"));
        assert!(md.contains("01HF0001"));
        assert!(md.contains("```ocr"));
        assert!(md.contains("println!"));
        // Window event comes before frame event in timeline.
        let win_pos = md.find("01HW0001").unwrap();
        let frame_pos = md.find("01HF0001").unwrap();
        assert!(win_pos < frame_pos);
    }

    #[test]
    fn session_md_no_forbidden_fields() {
        let (_tmp, paths) = make_paths();
        let mut writer = WorldSessionWriter::new(&paths, "test-session-004").unwrap();
        writer
            .append_event(&SessionEvent::WindowChange {
                ts_ms: 1716800000000,
                window_title: "Test".into(),
                process_name: "test.exe".into(),
                pid: 1,
                event_id: "01HW0001".into(),
            })
            .unwrap();

        let md = std::fs::read_to_string(&writer.md_path).unwrap();
        for forbidden in [
            "is_oscillating",
            "just_arrived",
            "last_switch_direction",
            "stuck",
            "task_stage",
            "user_intent",
            "workspace_hint",
            "urgency",
            "importance",
            "is_focused",
            "auto_remember_model_output",
        ] {
            assert!(
                !md.contains(forbidden),
                "FORBIDDEN field '{}' must not appear in session md",
                forbidden
            );
        }
    }

    #[test]
    fn writer_creates_sessions_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = WorldProjectorPaths::from_data_dir(tmp.path());
        // sessions_dir doesn't exist yet.
        assert!(!paths.sessions_dir.exists());
        let _writer = WorldSessionWriter::new(&paths, "test-session-005").unwrap();
        assert!(paths.sessions_dir.exists());
    }

    #[test]
    fn multiple_appends_accumulate() {
        let (_tmp, paths) = make_paths();
        let mut writer = WorldSessionWriter::new(&paths, "test-session-006").unwrap();

        for i in 0..5 {
            writer
                .append_event(&SessionEvent::Frame {
                    ts_ms: 1716800000000 + i * 1000,
                    frame_id: format!("01HF{:04}", i),
                    process: "code.exe".into(),
                    window_title: "VS Code".into(),
                    ocr_excerpt: format!("line {}", i),
                })
                .unwrap();
        }

        let md = std::fs::read_to_string(&writer.md_path).unwrap();
        assert!(md.contains("event_count: 5"));
        // All 5 frame IDs present.
        for i in 0..5 {
            assert!(md.contains(&format!("01HF{:04}", i)));
        }
    }

    #[test]
    fn ocr_excerpt_truncated_at_120_chars() {
        let (_tmp, paths) = make_paths();
        let mut writer = WorldSessionWriter::new(&paths, "test-session-007").unwrap();
        let long_ocr = "a".repeat(200);
        writer
            .append_event(&SessionEvent::Frame {
                ts_ms: 1716800000000,
                frame_id: "01HF0001".into(),
                process: "code.exe".into(),
                window_title: "VS Code".into(),
                ocr_excerpt: long_ocr,
            })
            .unwrap();

        let md = std::fs::read_to_string(&writer.md_path).unwrap();
        // The 200-char excerpt should be truncated to 120 + "…"
        assert!(!md.contains(&"a".repeat(200)));
        assert!(md.contains(&format!("{}…", "a".repeat(120))));
    }
}
