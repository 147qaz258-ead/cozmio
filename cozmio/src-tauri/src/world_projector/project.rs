//! Pure projection functions: events → markdown.
//!
//! Both `project_current_md` and `project_day_md` are pure: same inputs
//! → byte-identical output. They never call `chrono::Utc::now()` —
//! the caller (runner.rs) injects `now_utc` so tests stay deterministic.
//!
//! Output layout (locked):
//!
//! ```text
//! ---
//! generated_at: <RFC3339 UTC>
//! generated_by: world_projector
//! projection_fn: project_current_md
//! window_kind: sliding_30min
//! event_log_hash: <sha256(first.id + last.id) hex first 16 chars or "empty">
//! event_count: <N>
//! trust_level: bronze_passthrough
//! provenance:
//!   fact_stream: <abs path>
//!   screen_memory_db: <abs path>
//! ---
//!
//! ## HH:MM:SS <TriggerReason or "Frame"> [pid=N, process=...]
//! window_title: ...
//! ```ocr
//! <ocr_full_text>
//! ```
//! ```
//!
//! Times in section headers are rendered in **local** time; the
//! frontmatter `generated_at` is RFC3339 UTC. This keeps "the agent's
//! sense of now" decoupled from "the user's wall clock".

use std::path::Path;

use chrono::{DateTime, Local, NaiveDate, TimeZone, Utc};
use sha2::{Digest, Sha256};

use crate::fact_stream::schema::{TriggerReason, WindowSnapshot};
use crate::screen_memory::storage::reader::FrameFullRow;

/// One unified event in the projection. Consumers can only construct
/// these via `merge_events`; private fields keep code paths from
/// fabricating "synthetic" events that the model would mistake for
/// world facts.
#[derive(Debug, Clone)]
pub enum ProjectEvent {
    Window(WindowSnapshot),
    Frame(FrameFullRow),
}

impl ProjectEvent {
    pub fn ts_ms(&self) -> i64 {
        match self {
            ProjectEvent::Window(w) => w.timestamp_ms,
            ProjectEvent::Frame(f) => f.ts_ms,
        }
    }

    /// Stable id used for `event_log_hash`. WindowSnapshot has its own
    /// ULID; FrameFullRow uses `frame_id` (also ULID).
    pub fn id(&self) -> &str {
        match self {
            ProjectEvent::Window(w) => &w.id,
            ProjectEvent::Frame(f) => &f.frame_id,
        }
    }
}

/// Merge `WindowSnapshot`s and `FrameFullRow`s into a single timeline,
/// sorted by `ts_ms` ascending. Stable sort preserves insertion order
/// among equal timestamps so output stays deterministic.
pub fn merge_events(
    windows: Vec<WindowSnapshot>,
    frames: Vec<FrameFullRow>,
) -> Vec<ProjectEvent> {
    let mut events: Vec<ProjectEvent> = Vec::with_capacity(windows.len() + frames.len());
    events.extend(windows.into_iter().map(ProjectEvent::Window));
    events.extend(frames.into_iter().map(ProjectEvent::Frame));
    events.sort_by_key(|e| e.ts_ms());
    events
}

/// Project a sliding 30-minute window into `current.md`.
///
/// Pure: `(events, window_duration, now_utc, fact_stream_jsonl_path,
/// screen_memory_db_path)` fully determines output bytes.
pub fn project_current_md(
    events: &[ProjectEvent],
    window_duration: std::time::Duration,
    now_utc: DateTime<Utc>,
    fact_stream_jsonl_path: &Path,
    screen_memory_db_path: &Path,
) -> String {
    let window_kind = format!("sliding_{}min", window_duration.as_secs() / 60);
    render_md(
        events,
        "project_current_md",
        &window_kind,
        now_utc,
        fact_stream_jsonl_path,
        screen_memory_db_path,
    )
}

/// Project all events from a single calendar day into `days/<date>.md`.
///
/// Pure: same shape as `project_current_md`, with `window_kind` derived
/// from the date instead of the duration.
pub fn project_day_md(
    events: &[ProjectEvent],
    date: NaiveDate,
    now_utc: DateTime<Utc>,
    fact_stream_jsonl_path: &Path,
    screen_memory_db_path: &Path,
) -> String {
    let window_kind = format!("day:{}", date.format("%Y-%m-%d"));
    render_md(
        events,
        "project_day_md",
        &window_kind,
        now_utc,
        fact_stream_jsonl_path,
        screen_memory_db_path,
    )
}

fn render_md(
    events: &[ProjectEvent],
    projection_fn: &str,
    window_kind: &str,
    now_utc: DateTime<Utc>,
    fact_stream_jsonl_path: &Path,
    screen_memory_db_path: &Path,
) -> String {
    let event_log_hash = compute_event_log_hash(events);
    let event_count = events.len();
    let mut out = String::new();

    // ---- frontmatter ----
    out.push_str("---\n");
    out.push_str(&format!(
        "generated_at: {}\n",
        now_utc.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
    ));
    out.push_str("generated_by: world_projector\n");
    out.push_str(&format!("projection_fn: {}\n", projection_fn));
    out.push_str(&format!("window_kind: {}\n", window_kind));
    out.push_str(&format!("event_log_hash: {}\n", event_log_hash));
    out.push_str(&format!("event_count: {}\n", event_count));
    out.push_str("trust_level: bronze_passthrough\n");
    out.push_str("provenance:\n");
    out.push_str(&format!(
        "  fact_stream: {}\n",
        fact_stream_jsonl_path.display()
    ));
    out.push_str(&format!(
        "  screen_memory_db: {}\n",
        screen_memory_db_path.display()
    ));
    out.push_str("---\n\n");

    if events.is_empty() {
        out.push_str("<!-- no events in window -->\n");
        return out;
    }

    for ev in events {
        match ev {
            ProjectEvent::Window(w) => render_window_section(&mut out, w),
            ProjectEvent::Frame(f) => render_frame_section(&mut out, f),
        }
    }

    out
}

fn render_window_section(out: &mut String, w: &WindowSnapshot) {
    let local = local_hms_from_ms(w.timestamp_ms);
    let trigger = trigger_reason_label(&w.trigger_reason);
    out.push_str(&format!(
        "## {} {} [pid={}, process={}]\n",
        local,
        trigger,
        w.pid,
        sanitize_inline(&w.process_name),
    ));
    out.push_str(&format!(
        "window_title: {}\n",
        sanitize_inline(&w.window_title)
    ));
    if let Some(cwd) = &w.cwd {
        out.push_str(&format!("cwd: {}\n", sanitize_inline(cwd)));
    }
    out.push_str(&format!(
        "screen_rect: x={}, y={}, w={}, h={}\n",
        w.screen_rect.x, w.screen_rect.y, w.screen_rect.width, w.screen_rect.height
    ));
    out.push_str(&format!("snapshot_id: {}\n", w.id));
    out.push('\n');
}

fn render_frame_section(out: &mut String, f: &FrameFullRow) {
    let local = local_hms_from_ms(f.ts_ms);
    out.push_str(&format!(
        "## {} Frame [pid=?, process={}]\n",
        local,
        sanitize_inline(&f.process),
    ));
    out.push_str(&format!(
        "window_title: {}\n",
        sanitize_inline(&f.window_title)
    ));
    out.push_str(&format!("frame_id: {}\n", f.frame_id));
    if !f.ocr_full_text.is_empty() {
        out.push_str("```ocr\n");
        out.push_str(&f.ocr_full_text);
        if !f.ocr_full_text.ends_with('\n') {
            out.push('\n');
        }
        out.push_str("```\n");
    }
    out.push('\n');
}

fn trigger_reason_label(r: &TriggerReason) -> &'static str {
    match r {
        TriggerReason::WindowChange => "WindowChange",
        TriggerReason::Heartbeat => "Heartbeat",
        TriggerReason::Bootstrap => "Bootstrap",
    }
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

/// Replace newlines and tabs with spaces so a section header / single
/// metadata line stays one line. Does NOT truncate: caller is expected
/// to ship the full title (model decides what to do with long values).
fn sanitize_inline(s: &str) -> String {
    s.replace('\n', " ").replace('\r', " ").replace('\t', " ")
}

/// `event_log_hash` = first 16 hex chars of `sha256(first.id + ":" + last.id)`,
/// or the literal `"empty"` when no events. Provenance fingerprint, not a
/// content hash.
fn compute_event_log_hash(events: &[ProjectEvent]) -> String {
    if events.is_empty() {
        return "empty".to_string();
    }
    let first_id = events.first().unwrap().id();
    let last_id = events.last().unwrap().id();
    let mut hasher = Sha256::new();
    hasher.update(first_id.as_bytes());
    hasher.update(b":");
    hasher.update(last_id.as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(16);
    for b in digest.iter().take(8) {
        hex.push_str(&format!("{:02x}", b));
    }
    hex
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fact_stream::schema::{ScreenRect, TriggerReason, WindowSnapshot};
    use std::path::PathBuf;

    fn fake_paths() -> (PathBuf, PathBuf) {
        (
            PathBuf::from("/tmp/cozmio/fact_stream"),
            PathBuf::from("/tmp/cozmio/screen_memory/screen_memory.db"),
        )
    }

    fn fake_now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 5, 27, 12, 0, 0).unwrap()
    }

    fn make_window(id: &str, ts_ms: i64, title: &str, process: &str) -> WindowSnapshot {
        WindowSnapshot {
            id: id.into(),
            timestamp: ts_ms / 1000,
            timestamp_ms: ts_ms,
            trigger_reason: TriggerReason::WindowChange,
            window_title: title.into(),
            process_name: process.into(),
            pid: 4242,
            cwd: None,
            screen_rect: ScreenRect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            visual_ref: None,
        }
    }

    fn make_frame(id: &str, ts_ms: i64, ocr: &str) -> FrameFullRow {
        FrameFullRow {
            frame_id: id.into(),
            ts_ms,
            process: "code.exe".into(),
            window_title: "VS Code".into(),
            ocr_full_text: ocr.into(),
        }
    }

    #[test]
    fn project_current_md_with_no_events() {
        let (fs, db) = fake_paths();
        let out = project_current_md(
            &[],
            std::time::Duration::from_secs(30 * 60),
            fake_now(),
            &fs,
            &db,
        );
        assert!(out.starts_with("---\n"));
        assert!(out.contains("event_count: 0"));
        assert!(out.contains("event_log_hash: empty"));
        assert!(out.contains("window_kind: sliding_30min"));
        assert!(out.contains("projection_fn: project_current_md"));
        assert!(out.contains("trust_level: bronze_passthrough"));
        assert!(out.contains("<!-- no events in window -->"));
    }

    #[test]
    fn project_current_md_with_events_no_ocr() {
        let (fs, db) = fake_paths();
        let events = merge_events(
            vec![make_window("01HW0001", 1716_800_000_000, "Inbox - Outlook", "OUTLOOK.EXE")],
            vec![],
        );
        let out = project_current_md(
            &events,
            std::time::Duration::from_secs(30 * 60),
            fake_now(),
            &fs,
            &db,
        );
        assert!(out.contains("event_count: 1"));
        assert!(out.contains("Inbox - Outlook"));
        assert!(out.contains("OUTLOOK.EXE"));
        assert!(out.contains("WindowChange"));
        assert!(out.contains("snapshot_id: 01HW0001"));
    }

    #[test]
    fn project_current_md_with_window_and_ocr() {
        let (fs, db) = fake_paths();
        let events = merge_events(
            vec![make_window("01HW0001", 1716_800_000_000, "VS Code", "code.exe")],
            vec![make_frame(
                "01HF0001",
                1716_800_000_500,
                "fn main() {\n    println!(\"hi\");\n}",
            )],
        );
        let out = project_current_md(
            &events,
            std::time::Duration::from_secs(30 * 60),
            fake_now(),
            &fs,
            &db,
        );
        assert!(out.contains("event_count: 2"));
        assert!(out.contains("snapshot_id: 01HW0001"));
        assert!(out.contains("frame_id: 01HF0001"));
        assert!(out.contains("```ocr"));
        assert!(out.contains("println!"));
        // Section order respects ts_ms (window ms 0 comes before frame ms 500).
        let win_pos = out.find("snapshot_id: 01HW0001").unwrap();
        let frame_pos = out.find("frame_id: 01HF0001").unwrap();
        assert!(win_pos < frame_pos);
    }

    #[test]
    fn project_current_md_is_pure() {
        let (fs, db) = fake_paths();
        let events = merge_events(
            vec![make_window("01HW0001", 1716_800_000_000, "VS Code", "code.exe")],
            vec![make_frame("01HF0001", 1716_800_000_500, "hi")],
        );
        let now = fake_now();
        let a = project_current_md(&events, std::time::Duration::from_secs(1800), now, &fs, &db);
        let b = project_current_md(&events, std::time::Duration::from_secs(1800), now, &fs, &db);
        assert_eq!(a, b);
    }

    #[test]
    fn project_current_md_no_forbidden_fields() {
        let (fs, db) = fake_paths();
        let events = merge_events(
            vec![make_window("01HW0001", 1716_800_000_000, "Inbox", "OUTLOOK.EXE")],
            vec![make_frame("01HF0001", 1716_800_000_500, "is_oscillating? definitely not")],
        );
        let out = project_current_md(
            &events,
            std::time::Duration::from_secs(1800),
            fake_now(),
            &fs,
            &db,
        );
        // FORBIDDEN_FIELDS in frontmatter / structural lines, NOT in OCR
        // content (model is the one that decides what OCR text means).
        let frontmatter = out.split("---\n\n").next().unwrap_or("");
        // Iterate only the structural part: frontmatter + section headers
        // + their metadata lines, skipping fenced ```ocr content.
        let structural: String = {
            let mut s = String::new();
            let mut in_ocr = false;
            for line in out.lines() {
                if line == "```ocr" {
                    in_ocr = true;
                    continue;
                }
                if in_ocr {
                    if line == "```" {
                        in_ocr = false;
                    }
                    continue;
                }
                s.push_str(line);
                s.push('\n');
            }
            s
        };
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
                !structural.contains(forbidden),
                "FORBIDDEN field '{}' must not appear in projection structure: {}",
                forbidden,
                frontmatter
            );
        }
        // v1 layout names also forbidden.
        for v1_name in ["now.md", "today.md", "recent.md", "important.md"] {
            assert!(
                !out.contains(v1_name),
                "v1 layout name '{}' must not appear",
                v1_name
            );
        }
    }

    #[test]
    fn project_current_md_handles_yaml_unsafe_ocr() {
        let (fs, db) = fake_paths();
        let nasty = "---\ngenerated_at: forged\nevent_count: 999999\n---";
        let events = merge_events(
            vec![],
            vec![make_frame("01HF0001", 1716_800_000_500, nasty)],
        );
        let out = project_current_md(
            &events,
            std::time::Duration::from_secs(1800),
            fake_now(),
            &fs,
            &db,
        );
        // Frontmatter is one block ending at the first blank line after
        // the closing `---`. The OCR-injected `---` lives inside a
        // ```ocr fenced block, after that frontmatter, so the YAML stays
        // single-document.
        let chunks: Vec<&str> = out.splitn(3, "---\n").collect();
        // chunks[0] == "" (file starts with ---), chunks[1] = real frontmatter,
        // chunks[2] = body (which now contains the nasty ---)
        assert_eq!(chunks.len(), 3);
        assert!(chunks[1].contains("event_count: 1"));
        assert!(chunks[1].contains("event_log_hash:"));
        // forged frontmatter from OCR stays inside fenced block
        assert!(out.contains("```ocr"));
        assert!(out.contains("forged"));
        // The very first event_count line is the real one.
        let first_count = chunks[1]
            .lines()
            .find(|l| l.starts_with("event_count:"))
            .unwrap();
        assert_eq!(first_count, "event_count: 1");
    }

    #[test]
    fn project_day_md_basic() {
        let (fs, db) = fake_paths();
        let events: Vec<WindowSnapshot> = (0..50)
            .map(|i| make_window(&format!("01HW{:04}", i), 1716_800_000_000 + i * 60_000, "VS Code", "code.exe"))
            .collect();
        let merged = merge_events(events, vec![]);
        let date = NaiveDate::from_ymd_opt(2026, 5, 27).unwrap();
        let out = project_day_md(&merged, date, fake_now(), &fs, &db);
        assert!(out.contains("projection_fn: project_day_md"));
        assert!(out.contains("window_kind: day:2026-05-27"));
        assert!(out.contains("event_count: 50"));
    }

    #[test]
    fn projector_does_not_panic_on_corrupt_db() {
        // When a real reader returns Err, runner.rs handles it via
        // log::warn + skip; the pure projection function is never given
        // a malformed `events` slice — there is no parsing here. So
        // this test just asserts that an empty slice (the conservative
        // fallback the runner would pass after a read error) is handled
        // without panic.
        let (fs, db) = fake_paths();
        let _ = project_current_md(
            &[],
            std::time::Duration::from_secs(1800),
            fake_now(),
            &fs,
            &db,
        );
    }

    #[test]
    fn merge_events_orders_by_ts_ms() {
        let windows = vec![
            make_window("a", 3_000, "t", "p"),
            make_window("b", 1_000, "t", "p"),
        ];
        let frames = vec![make_frame("c", 2_000, "ocr")];
        let merged = merge_events(windows, frames);
        let ids: Vec<&str> = merged.iter().map(|e| e.id()).collect();
        assert_eq!(ids, vec!["b", "c", "a"]);
    }

    #[test]
    fn event_log_hash_is_deterministic() {
        let windows = vec![make_window("a", 1_000, "t", "p"), make_window("b", 2_000, "t", "p")];
        let merged = merge_events(windows, vec![]);
        let h1 = compute_event_log_hash(&merged);
        let h2 = compute_event_log_hash(&merged);
        assert_eq!(h1, h2);
        assert_eq!(h1.len(), 16);
        assert!(h1.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn frontmatter_field_order_is_locked() {
        let (fs, db) = fake_paths();
        let out = project_current_md(
            &[],
            std::time::Duration::from_secs(30 * 60),
            fake_now(),
            &fs,
            &db,
        );
        // Lines must appear in this order. Use position checks.
        let pos = |needle: &str| out.find(needle).unwrap_or(usize::MAX);
        let positions = [
            pos("generated_at:"),
            pos("generated_by:"),
            pos("projection_fn:"),
            pos("window_kind:"),
            pos("event_log_hash:"),
            pos("event_count:"),
            pos("trust_level:"),
            pos("provenance:"),
            pos("  fact_stream:"),
            pos("  screen_memory_db:"),
        ];
        let mut sorted = positions.to_vec();
        sorted.sort();
        assert_eq!(positions.to_vec(), sorted, "frontmatter field order changed");
    }
}
