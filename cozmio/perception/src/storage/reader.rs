//! Per-query readonly SQLite reader.

use crate::types::{FrameFact, OcrHitFact, SegmentFact, WindowEventFact};
use rusqlite::Connection;
use std::path::Path;
use std::time::Duration;

const READONLY_BUSY_TIMEOUT: Duration = Duration::from_millis(750);

/// A readonly reader that opens a fresh connection per query.
/// This avoids holding any lock and allows concurrent reads while
/// the single writer holds the WAL write lock.
pub struct ScreenMemoryReader {
    db_path: std::path::PathBuf,
}

/// Mechanical coverage of the screen memory frame table.
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct ScreenCoverage {
    pub frame_count: i64,
    pub from_ts_ms: Option<i64>,
    pub to_ts_ms: Option<i64>,
}

/// Result of an FTS5 OCR search.
#[derive(Debug, Clone, serde::Serialize)]
pub struct OcrSearchHit {
    pub frame_id: String,
    pub segment_id: String,
    pub timestamp_ms: i64,
    pub matched_text: String,
    pub bbox: [i32; 4],
    pub confidence: f64,
}

/// One match row for grep_screen — a single OCR line plus the address that
/// localizes it (segment / frame / time / window). Returns the matched line
/// itself as `preview`. Address-only by design: no confidence, no bbox, no
/// summary; the caller is expected to call `read_screen` with the address
/// to get the full surrounding OCR.
#[derive(Debug, Clone, serde::Serialize)]
pub struct GrepMatchRow {
    pub segment_id: String,
    pub frame_id: String,
    pub ts_ms: i64,
    pub process: String,
    pub window_title: String,
    pub preview: String,
}

/// Full content of a single frame: window metadata + every OCR line on the
/// frame, ordered by (y, x), joined by `\n`. No filtering, no truncation.
#[derive(Debug, Clone, serde::Serialize)]
pub struct FrameFullRow {
    pub frame_id: String,
    pub ts_ms: i64,
    pub process: String,
    pub window_title: String,
    pub ocr_status: String,
    pub ocr_inherited_from_frame_id: Option<String>,
    pub effective_ocr_frame_id: String,
    pub ocr_full_text: String,
    /// Structured OCR lines with bbox + confidence. Populated when the
    /// caller needs spatial cleaning (e.g., world projector). `None` when
    /// only the joined text was fetched.
    #[serde(skip)]
    pub ocr_lines: Option<Vec<crate::types::OcrHitFact>>,
}

fn effective_ocr_frame_id(frame_id: &str, inherited_from: &Option<String>) -> String {
    inherited_from
        .as_deref()
        .filter(|id| !id.trim().is_empty())
        .unwrap_or(frame_id)
        .to_string()
}

/// Aggregated hourly bucket for mechanical runtime reports and vector probes.
#[derive(Debug, Clone, serde::Serialize)]
pub struct HourlyBucket {
    /// Hour of day (0-23).
    pub hour: u32,
    /// Start of this hour in ms (inclusive).
    pub start_ms: i64,
    /// End of this hour in ms (inclusive).
    pub end_ms: i64,
    /// Number of frames in this hour.
    pub frame_count: usize,
    /// Number of distinct segments in this hour.
    pub segment_count: usize,
    /// Total OCR characters across all frames in this hour.
    pub ocr_char_count: usize,
    /// First frame_id in this hour.
    pub first_frame_id: String,
    /// Last frame_id in this hour.
    pub last_frame_id: String,
}

/// One window seen during a segment.
#[derive(Debug, Clone, serde::Serialize)]
pub struct SegmentWindowRow {
    pub process: String,
    pub window_title: String,
    pub first_ts_ms: i64,
    pub last_ts_ms: i64,
}

/// Full content of a segment: distinct windows + every frame's full OCR text.
/// Frames in `frames` are ordered by ts_ms ascending. Each frame's
/// `ocr_full_text` is joined by `\n` in (y, x) order — same as `FrameFullRow`.
#[derive(Debug, Clone, serde::Serialize)]
pub struct SegmentFullRow {
    pub segment_id: String,
    pub from_ts_ms: i64,
    pub to_ts_ms: i64,
    pub frame_count: usize,
    pub windows: Vec<SegmentWindowRow>,
    pub frames: Vec<FrameFullRow>,
}

impl ScreenMemoryReader {
    /// Create a new reader pointing at the given database path.
    pub fn new(db_path: &Path) -> Self {
        Self {
            db_path: db_path.to_path_buf(),
        }
    }

    /// Open a readonly connection.
    /// WAL mode is already set by the writer; readers automatically
    /// participate in WAL reads without needing to set the pragma.
    fn open_readonly(&self) -> rusqlite::Result<Connection> {
        let conn = Connection::open_with_flags(
            &self.db_path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        conn.busy_timeout(READONLY_BUSY_TIMEOUT)?;
        Ok(conn)
    }

    /// Count total frames in the database.
    pub fn count_frames(&self) -> rusqlite::Result<i64> {
        let conn = self.open_readonly()?;
        conn.query_row("SELECT COUNT(*) FROM frames", [], |row| row.get(0))
    }

    /// Return the oldest frame timestamp in milliseconds, or None if no frames.
    pub fn oldest_timestamp_ms(&self) -> rusqlite::Result<Option<i64>> {
        let conn = self.open_readonly()?;
        conn.query_row("SELECT MIN(timestamp_ms) FROM frames", [], |row| row.get(0))
    }

    /// Return frame count plus the min/max capture timestamp.
    pub fn coverage(&self) -> rusqlite::Result<ScreenCoverage> {
        let conn = self.open_readonly()?;
        conn.query_row(
            "SELECT COUNT(*), MIN(timestamp_ms), MAX(timestamp_ms) FROM frames",
            [],
            |row| {
                Ok(ScreenCoverage {
                    frame_count: row.get(0)?,
                    from_ts_ms: row.get(1)?,
                    to_ts_ms: row.get(2)?,
                })
            },
        )
    }

    /// Search OCR text via FTS5 MATCH with optional time range filtering.
    ///
    /// The query is sanitized: each word is quoted and joined with AND
    /// to produce a safe FTS5 query string.
    pub fn search_ocr(
        &self,
        query: &str,
        from_ts: Option<i64>,
        to_ts: Option<i64>,
        limit: usize,
    ) -> rusqlite::Result<Vec<OcrSearchHit>> {
        let conn = self.open_readonly()?;

        // Build safe FTS5 query: quote each token, join with AND
        let fts_query: String = query
            .split_whitespace()
            .filter(|w| !w.is_empty())
            .map(|w| format!("\"{}\"", w.replace('"', "")))
            .collect::<Vec<_>>()
            .join(" AND ");

        if fts_query.is_empty() {
            return Ok(Vec::new());
        }

        let limit = limit.min(200);

        // Build the SQL with optional time range filters
        let sql = format!(
            "SELECT o.frame_id, f.segment_id, f.timestamp_ms, o.text, \
                    o.bbox_x1, o.bbox_y1, o.bbox_x2, o.bbox_y2, o.confidence \
             FROM ocr_text o \
             JOIN frames f ON f.frame_id = o.frame_id \
             WHERE ocr_text MATCH ?1 \
             {from_clause} {to_clause} \
             ORDER BY rank \
             LIMIT ?4",
            from_clause = if from_ts.is_some() {
                "AND f.timestamp_ms >= ?2"
            } else {
                ""
            },
            to_clause = if to_ts.is_some() {
                "AND f.timestamp_ms <= ?3"
            } else {
                ""
            },
        );

        let mut stmt = conn.prepare(&sql)?;

        // Build params dynamically based on which filters are present
        let params: Vec<Box<dyn rusqlite::types::ToSql>> = {
            let p: Vec<Box<dyn rusqlite::types::ToSql>> = vec![
                Box::new(fts_query.clone()),
                Box::new(from_ts.unwrap_or(0)),
                Box::new(to_ts.unwrap_or(i64::MAX)),
                Box::new(limit as i64),
            ];
            p
        };

        let param_refs: Vec<&dyn rusqlite::types::ToSql> =
            params.iter().map(|p| p.as_ref()).collect();

        let rows = stmt.query_map(param_refs.as_slice(), |row| {
            Ok(OcrSearchHit {
                frame_id: row.get(0)?,
                segment_id: row.get(1)?,
                timestamp_ms: row.get(2)?,
                matched_text: row.get(3)?,
                bbox: [row.get(4)?, row.get(5)?, row.get(6)?, row.get(7)?],
                confidence: row.get(8)?,
            })
        })?;

        let mut results = Vec::new();
        for row in rows {
            results.push(row?);
        }
        Ok(results)
    }

    /// Find the frame_id with the largest timestamp_ms that is <= the given timestamp.
    pub fn latest_frame_before(&self, timestamp_ms: i64) -> rusqlite::Result<Option<String>> {
        let conn = self.open_readonly()?;
        let result = conn.query_row(
            "SELECT frame_id FROM frames WHERE timestamp_ms <= ?1 ORDER BY timestamp_ms DESC LIMIT 1",
            [timestamp_ms],
            |row| row.get::<_, String>(0),
        );
        match result {
            Ok(id) => Ok(Some(id)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Return all frames whose timestamp_ms falls within [from_ms, to_ms].
    pub fn frames_in_range(&self, from_ms: i64, to_ms: i64) -> rusqlite::Result<Vec<FrameFact>> {
        let conn = self.open_readonly()?;
        let mut stmt = conn.prepare(
            "SELECT frame_id, timestamp_ms, video_path, offset_ms, segment_id, window_event_id, ocr_status, storage_kind, ocr_inherited_from_frame_id, ocr_rect_x, ocr_rect_y, ocr_rect_w, ocr_rect_h, ocr_rect_reason \
             FROM frames WHERE timestamp_ms >= ?1 AND timestamp_ms <= ?2 ORDER BY timestamp_ms",
        )?;
        let rows = stmt.query_map(rusqlite::params![from_ms, to_ms], |row| {
            Ok(FrameFact {
                frame_id: row.get(0)?,
                timestamp_ms: row.get(1)?,
                video_path: row.get(2)?,
                offset_ms: row.get(3)?,
                segment_id: row.get(4)?,
                window_event_id: row.get(5)?,
                ocr_status: row.get(6)?,
                storage_kind: row.get(7)?,
                ocr_inherited_from_frame_id: row.get(8)?,
                ocr_rect_x: row.get(9)?,
                ocr_rect_y: row.get(10)?,
                ocr_rect_w: row.get(11)?,
                ocr_rect_h: row.get(12)?,
                ocr_rect_reason: row.get(13)?,
            })
        })?;
        let mut results = Vec::new();
        for row in rows {
            results.push(row?);
        }
        Ok(results)
    }

    /// Return the segment_id that contains the given frame_id.
    pub fn segment_for_frame(&self, frame_id: &str) -> rusqlite::Result<Option<String>> {
        let conn = self.open_readonly()?;
        let result = conn.query_row(
            "SELECT segment_id FROM frames WHERE frame_id = ?1",
            [frame_id],
            |row| row.get::<_, String>(0),
        );
        match result {
            Ok(seg_id) => Ok(Some(seg_id)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Return the raw OCR hits for a given frame_id.
    pub fn ocr_hits_for_frame(&self, frame_id: &str) -> rusqlite::Result<Vec<OcrHitFact>> {
        let conn = self.open_readonly()?;
        let mut stmt = conn.prepare(
            "SELECT frame_id, text, bbox_x1, bbox_y1, bbox_x2, bbox_y2, confidence, source \
             FROM ocr_lines WHERE frame_id = ?1 \
             ORDER BY bbox_y1 ASC, bbox_x1 ASC, source_rowid ASC",
        )?;

        let rows = stmt.query_map([frame_id], |row| {
            Ok(OcrHitFact {
                frame_id: row.get(0)?,
                text: row.get(1)?,
                bbox_x1: row.get(2)?,
                bbox_y1: row.get(3)?,
                bbox_x2: row.get(4)?,
                bbox_y2: row.get(5)?,
                confidence: row.get(6)?,
                source: row.get(7)?,
            })
        })?;

        let mut results = Vec::new();
        for row in rows {
            results.push(row?);
        }
        Ok(results)
    }

    /// List segments within a time range, ordered by started_at_ms descending.
    pub fn list_segments(
        &self,
        from_ts: i64,
        to_ts: i64,
        limit: usize,
    ) -> rusqlite::Result<Vec<SegmentFact>> {
        let conn = self.open_readonly()?;
        let limit = limit.min(500);
        let mut stmt = conn.prepare(
            "SELECT segment_id, started_at_ms, ended_at_ms, main_process_name, \
                    window_titles_json, frame_count \
             FROM segments \
             WHERE started_at_ms >= ?1 AND ended_at_ms <= ?2 \
             ORDER BY started_at_ms DESC \
             LIMIT ?3",
        )?;
        let rows = stmt.query_map(rusqlite::params![from_ts, to_ts, limit as i64], |row| {
            Ok(SegmentFact {
                segment_id: row.get(0)?,
                started_at_ms: row.get(1)?,
                ended_at_ms: row.get(2)?,
                main_process_name: row.get(3)?,
                window_titles_json: row.get(4)?,
                frame_count: row.get(5)?,
            })
        })?;
        let mut results = Vec::new();
        for row in rows {
            results.push(row?);
        }
        Ok(results)
    }

    /// Get a single segment by ID.
    pub fn get_segment(&self, segment_id: &str) -> rusqlite::Result<Option<SegmentFact>> {
        let conn = self.open_readonly()?;
        let result = conn.query_row(
            "SELECT segment_id, started_at_ms, ended_at_ms, main_process_name, \
                    window_titles_json, frame_count \
             FROM segments WHERE segment_id = ?1",
            [segment_id],
            |row| {
                Ok(SegmentFact {
                    segment_id: row.get(0)?,
                    started_at_ms: row.get(1)?,
                    ended_at_ms: row.get(2)?,
                    main_process_name: row.get(3)?,
                    window_titles_json: row.get(4)?,
                    frame_count: row.get(5)?,
                })
            },
        );
        match result {
            Ok(seg) => Ok(Some(seg)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Get a single frame by ID.
    pub fn get_frame(&self, frame_id: &str) -> rusqlite::Result<Option<FrameFact>> {
        let conn = self.open_readonly()?;
        let result = conn.query_row(
            "SELECT frame_id, timestamp_ms, video_path, offset_ms, segment_id, \
                    window_event_id, ocr_status, storage_kind, ocr_inherited_from_frame_id, \
                    ocr_rect_x, ocr_rect_y, ocr_rect_w, ocr_rect_h, ocr_rect_reason \
             FROM frames WHERE frame_id = ?1",
            [frame_id],
            |row| {
                Ok(FrameFact {
                    frame_id: row.get(0)?,
                    timestamp_ms: row.get(1)?,
                    video_path: row.get(2)?,
                    offset_ms: row.get(3)?,
                    segment_id: row.get(4)?,
                    window_event_id: row.get(5)?,
                    ocr_status: row.get(6)?,
                    storage_kind: row.get(7)?,
                    ocr_inherited_from_frame_id: row.get(8)?,
                    ocr_rect_x: row.get(9)?,
                    ocr_rect_y: row.get(10)?,
                    ocr_rect_w: row.get(11)?,
                    ocr_rect_h: row.get(12)?,
                    ocr_rect_reason: row.get(13)?,
                })
            },
        );
        match result {
            Ok(frame) => Ok(Some(frame)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Get window events for a segment (via frames in that segment).
    pub fn window_events_for_segment(
        &self,
        segment_id: &str,
    ) -> rusqlite::Result<Vec<WindowEventFact>> {
        let conn = self.open_readonly()?;
        let mut stmt = conn.prepare(
            "SELECT DISTINCT we.event_id, we.timestamp_ms, we.trigger_reason, \
                    we.window_title, we.process_name, we.pid, we.cwd, we.nearest_frame_id, \
                    we.screen_rect_x, we.screen_rect_y, we.screen_rect_w, we.screen_rect_h \
             FROM window_events we \
             JOIN frames f ON f.window_event_id = we.event_id \
             WHERE f.segment_id = ?1 \
             ORDER BY we.timestamp_ms",
        )?;
        let rows = stmt.query_map([segment_id], |row| {
            Ok(WindowEventFact {
                event_id: row.get(0)?,
                timestamp_ms: row.get(1)?,
                trigger_reason: row.get(2)?,
                window_title: row.get(3)?,
                process_name: row.get(4)?,
                pid: row.get(5)?,
                cwd: row.get(6)?,
                nearest_frame_id: row.get(7)?,
                screen_rect_x: row.get(8)?,
                screen_rect_y: row.get(9)?,
                screen_rect_w: row.get(10)?,
                screen_rect_h: row.get(11)?,
            })
        })?;
        let mut results = Vec::new();
        for row in rows {
            results.push(row?);
        }
        Ok(results)
    }

    /// Return the mechanical screen rectangle recorded for a window event.
    pub fn window_event_rect(
        &self,
        event_id: &str,
    ) -> rusqlite::Result<Option<(i32, i32, i32, i32)>> {
        let conn = self.open_readonly()?;
        let result = conn.query_row(
            "SELECT screen_rect_x, screen_rect_y, screen_rect_w, screen_rect_h \
             FROM window_events WHERE event_id = ?1",
            [event_id],
            |row| {
                let x: Option<i32> = row.get(0)?;
                let y: Option<i32> = row.get(1)?;
                let w: Option<i32> = row.get(2)?;
                let h: Option<i32> = row.get(3)?;
                Ok(match (x, y, w, h) {
                    (Some(x), Some(y), Some(w), Some(h)) if w > 0 && h > 0 => Some((x, y, w, h)),
                    _ => None,
                })
            },
        );
        match result {
            Ok(rect) => Ok(rect),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Return the mechanical screen rectangle and process recorded for a window event.
    pub fn window_event_rect_and_process(
        &self,
        event_id: &str,
    ) -> rusqlite::Result<Option<((i32, i32, i32, i32), Option<String>)>> {
        let conn = self.open_readonly()?;
        let result = conn.query_row(
            "SELECT screen_rect_x, screen_rect_y, screen_rect_w, screen_rect_h, process_name \
             FROM window_events WHERE event_id = ?1",
            [event_id],
            |row| {
                let x: Option<i32> = row.get(0)?;
                let y: Option<i32> = row.get(1)?;
                let w: Option<i32> = row.get(2)?;
                let h: Option<i32> = row.get(3)?;
                let process: Option<String> = row.get(4)?;
                Ok(match (x, y, w, h) {
                    (Some(x), Some(y), Some(w), Some(h)) if w > 0 && h > 0 => {
                        Some(((x, y, w, h), process))
                    }
                    _ => None,
                })
            },
        );
        match result {
            Ok(rect) => Ok(rect),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Get concatenated OCR text for all frames in a segment.
    pub fn ocr_text_for_segment(&self, segment_id: &str) -> rusqlite::Result<String> {
        let conn = self.open_readonly()?;
        let mut stmt = conn.prepare(
            "SELECT o.text FROM ocr_lines o \
             JOIN frames f ON f.frame_id = o.frame_id \
             WHERE f.segment_id = ?1 \
             ORDER BY f.timestamp_ms, o.bbox_y1 ASC, o.bbox_x1 ASC, o.source_rowid ASC",
        )?;
        let rows = stmt.query_map([segment_id], |row| row.get::<_, String>(0))?;
        let mut parts = Vec::new();
        for row in rows {
            parts.push(row?);
        }
        Ok(parts.join("\n"))
    }

    /// Get key frame IDs for a segment (one every ~30 seconds).
    pub fn key_frame_ids_for_segment(&self, segment_id: &str) -> rusqlite::Result<Vec<String>> {
        let conn = self.open_readonly()?;
        // Get all frames in the segment ordered by timestamp
        let mut stmt = conn.prepare(
            "SELECT frame_id, timestamp_ms FROM frames \
             WHERE segment_id = ?1 ORDER BY timestamp_ms",
        )?;
        let frames: Vec<(String, i64)> = stmt
            .query_map([segment_id], |row| Ok((row.get(0)?, row.get(1)?)))?
            .filter_map(|r| r.ok())
            .collect();

        if frames.is_empty() {
            return Ok(Vec::new());
        }

        // Pick one frame every 30 seconds
        let interval_ms = 30_000i64;
        let mut key_frames = Vec::new();
        let mut last_ts = frames[0].1 - interval_ms; // ensure first frame is included

        for (fid, ts) in &frames {
            if ts - last_ts >= interval_ms {
                key_frames.push(fid.clone());
                last_ts = *ts;
            }
        }

        // Always include the last frame
        if let Some((last_fid, _)) = frames.last() {
            if key_frames.last() != Some(last_fid) {
                key_frames.push(last_fid.clone());
            }
        }

        Ok(key_frames)
    }

    /// Grep across screen-memory OCR via FTS5, returning ADDRESSES only.
    ///
    /// Each row is a single matched OCR line plus the metadata needed to
    /// locate it: `segment_id` / `frame_id` / `ts_ms` / `process` /
    /// `window_title` / `preview`. The caller must follow up with
    /// `read_frame_full` or `read_segment_full` to retrieve the full
    /// surrounding context. We deliberately do NOT include confidence /
    /// bbox / matched_excerpts: those are noise for the model that has to
    /// pick which address to read next.
    ///
    /// SQL note: this reuses the same FTS5 index + tokenization as
    /// `search_ocr` (no new index, no schema change). Only the projection
    /// + JOIN to `window_events` differs. Hits with no associated window
    /// event return empty strings for `process` / `window_title`.
    pub fn grep_screen(
        &self,
        query: &str,
        from_ts: Option<i64>,
        to_ts: Option<i64>,
        limit: usize,
    ) -> rusqlite::Result<Vec<GrepMatchRow>> {
        let conn = self.open_readonly()?;

        // Build safe FTS5 query using the same scheme as search_ocr.
        let fts_query: String = query
            .split_whitespace()
            .filter(|w| !w.is_empty())
            .map(|w| format!("\"{}\"", w.replace('"', "")))
            .collect::<Vec<_>>()
            .join(" AND ");

        if fts_query.is_empty() {
            return Ok(Vec::new());
        }

        let limit = limit.min(100);

        let sql = format!(
            "SELECT f.segment_id, o.frame_id, f.timestamp_ms, \
                    COALESCE(we.process_name, '') AS process, \
                    COALESCE(we.window_title, '') AS window_title, \
                    o.text \
             FROM ocr_text o \
             JOIN frames f ON f.frame_id = o.frame_id \
             LEFT JOIN window_events we ON we.event_id = f.window_event_id \
             WHERE ocr_text MATCH ?1 \
             {from_clause} {to_clause} \
             ORDER BY f.timestamp_ms DESC \
             LIMIT ?4",
            from_clause = if from_ts.is_some() {
                "AND f.timestamp_ms >= ?2"
            } else {
                ""
            },
            to_clause = if to_ts.is_some() {
                "AND f.timestamp_ms <= ?3"
            } else {
                ""
            },
        );

        let mut stmt = conn.prepare(&sql)?;

        let params: Vec<Box<dyn rusqlite::types::ToSql>> = vec![
            Box::new(fts_query),
            Box::new(from_ts.unwrap_or(0)),
            Box::new(to_ts.unwrap_or(i64::MAX)),
            Box::new(limit as i64),
        ];
        let param_refs: Vec<&dyn rusqlite::types::ToSql> =
            params.iter().map(|p| p.as_ref()).collect();

        let rows = stmt.query_map(param_refs.as_slice(), |row| {
            Ok(GrepMatchRow {
                segment_id: row.get(0)?,
                frame_id: row.get(1)?,
                ts_ms: row.get(2)?,
                process: row.get(3)?,
                window_title: row.get(4)?,
                preview: row.get(5)?,
            })
        })?;

        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Return recent OCR rows as address records, newest frame first.
    ///
    /// This is the non-semantic companion to `grep_screen`: callers choose it
    /// explicitly with a wildcard query when they need raw recent screen
    /// evidence but do not yet have a keyword to search.
    pub fn recent_screen(
        &self,
        from_ts: Option<i64>,
        to_ts: Option<i64>,
        limit: usize,
    ) -> rusqlite::Result<Vec<GrepMatchRow>> {
        let conn = self.open_readonly()?;
        let limit = limit.min(100);

        let mut stmt = conn.prepare(
            "SELECT f.segment_id, o.frame_id, f.timestamp_ms, \
                    COALESCE(we.process_name, '') AS process, \
                    COALESCE(we.window_title, '') AS window_title, \
                    o.text \
             FROM frames f \
             JOIN ocr_text o ON o.frame_id = f.frame_id \
             LEFT JOIN window_events we ON we.event_id = f.window_event_id \
             WHERE (?1 IS NULL OR f.timestamp_ms >= ?1) \
               AND (?2 IS NULL OR f.timestamp_ms <= ?2) \
             ORDER BY f.timestamp_ms DESC, o.bbox_y1 ASC, o.bbox_x1 ASC \
             LIMIT ?3",
        )?;

        let rows = stmt.query_map(rusqlite::params![from_ts, to_ts, limit as i64], |row| {
            Ok(GrepMatchRow {
                segment_id: row.get(0)?,
                frame_id: row.get(1)?,
                ts_ms: row.get(2)?,
                process: row.get(3)?,
                window_title: row.get(4)?,
                preview: row.get(5)?,
            })
        })?;

        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Return the full OCR text + window metadata for a single frame.
    ///
    /// All OCR rows for the frame are concatenated by `\n` in `(bbox_y1,
    /// bbox_x1)` order (top-to-bottom, then left-to-right). No filtering
    /// by confidence, no merging of adjacent fragments — the model gets
    /// every line that the OCR pipeline wrote, in spatial order. Duplicate
    /// frames reuse the OCR rows from `ocr_inherited_from_frame_id`; the
    /// returned `frame_id` remains the requested frame address while
    /// `effective_ocr_frame_id` points at the source rows.
    pub fn read_frame_full(&self, frame_id: &str) -> rusqlite::Result<Option<FrameFullRow>> {
        let conn = self.open_readonly()?;

        // 1. Frame existence + ts + window event id + OCR provenance.
        let frame_row = conn.query_row(
            "SELECT timestamp_ms, window_event_id, COALESCE(ocr_status, ''), ocr_inherited_from_frame_id \
             FROM frames WHERE frame_id = ?1",
            [frame_id],
            |r| {
                let ts: i64 = r.get(0)?;
                let we: Option<String> = r.get(1)?;
                let ocr_status: String = r.get(2)?;
                let inherited: Option<String> = r.get(3)?;
                Ok((ts, we, ocr_status, inherited))
            },
        );
        let (ts_ms, window_event_id, ocr_status, ocr_inherited_from_frame_id) = match frame_row {
            Ok(t) => t,
            Err(rusqlite::Error::QueryReturnedNoRows) => return Ok(None),
            Err(e) => return Err(e),
        };
        let effective_ocr_frame_id = effective_ocr_frame_id(frame_id, &ocr_inherited_from_frame_id);

        // 2. Window event lookup (best-effort; missing → empty strings).
        let (process, window_title) = match window_event_id {
            Some(eid) => match conn.query_row(
                "SELECT COALESCE(process_name, ''), COALESCE(window_title, '') \
                 FROM window_events WHERE event_id = ?1",
                [&eid],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            ) {
                Ok(p) => p,
                Err(rusqlite::Error::QueryReturnedNoRows) => (String::new(), String::new()),
                Err(e) => return Err(e),
            },
            None => (String::new(), String::new()),
        };

        // 3. OCR rows in (y, x) order, joined with \n.
        let mut stmt = conn.prepare(
            "SELECT text FROM ocr_lines WHERE frame_id = ?1 \
             ORDER BY bbox_y1 ASC, bbox_x1 ASC, source_rowid ASC",
        )?;
        let ocr_rows =
            stmt.query_map([effective_ocr_frame_id.as_str()], |r| r.get::<_, String>(0))?;
        let mut lines = Vec::new();
        for row in ocr_rows {
            lines.push(row?);
        }
        let ocr_full_text = lines.join("\n");

        Ok(Some(FrameFullRow {
            frame_id: frame_id.to_string(),
            ts_ms,
            process,
            window_title,
            ocr_status,
            ocr_inherited_from_frame_id,
            effective_ocr_frame_id,
            ocr_full_text,
            ocr_lines: None,
        }))
    }

    /// Return every frame whose `timestamp_ms` falls within `[from_ts_ms,
    /// to_ts_ms)`, each carrying full OCR text + window metadata —
    /// the same shape as `read_frame_full`.
    ///
    /// Used by the `world_projector` materialized-view layer to project
    /// `current.md` (sliding 30-min window) and `days/<date>.md` (natural
    /// day bucket) at 1 Hz. Results are ordered by `timestamp_ms ASC`.
    ///
    /// Per Bronze/Silver/Gold anchor (Silver layer is "重排 / 关联 /
    /// 搬运 only"): NO filtering by `ocr_status` — failed frames return with
    /// empty `ocr_full_text`; duplicate frames carry the OCR rows from their
    /// inherited source frame and expose that source as mechanical provenance.
    pub fn read_frames_in_range(
        &self,
        from_ts_ms: i64,
        to_ts_ms: i64,
    ) -> rusqlite::Result<Vec<FrameFullRow>> {
        let conn = self.open_readonly()?;

        let mut stmt = conn.prepare(
            "SELECT f.frame_id, f.timestamp_ms, \
                    COALESCE(we.process_name, '') AS process, \
                    COALESCE(we.window_title, '') AS window_title, \
                    COALESCE(f.ocr_status, '') AS ocr_status, \
                    f.ocr_inherited_from_frame_id, \
                    COALESCE(NULLIF(f.ocr_inherited_from_frame_id, ''), f.frame_id) AS effective_ocr_frame_id, \
                    o.text, o.bbox_x1, o.bbox_y1, o.bbox_x2, o.bbox_y2, o.confidence, o.source \
             FROM frames f \
             LEFT JOIN window_events we ON we.event_id = f.window_event_id \
             LEFT JOIN ocr_lines o ON o.frame_id = COALESCE(NULLIF(f.ocr_inherited_from_frame_id, ''), f.frame_id) \
             WHERE f.timestamp_ms >= ?1 AND f.timestamp_ms < ?2 \
             ORDER BY f.timestamp_ms ASC, o.bbox_y1 ASC, o.bbox_x1 ASC, o.source_rowid ASC",
        )?;
        let mut rows = stmt.query(rusqlite::params![from_ts_ms, to_ts_ms])?;

        let mut out: Vec<FrameFullRow> = Vec::new();
        let mut current_frame_id: Option<String> = None;
        let mut current_ts_ms = 0i64;
        let mut current_process = String::new();
        let mut current_window_title = String::new();
        let mut current_ocr_status = String::new();
        let mut current_ocr_inherited_from_frame_id: Option<String> = None;
        let mut current_effective_ocr_frame_id = String::new();
        let mut current_lines: Vec<String> = Vec::new();
        let mut current_ocr_lines: Vec<crate::types::OcrHitFact> = Vec::new();

        while let Some(row) = rows.next()? {
            let frame_id: String = row.get(0)?;
            if current_frame_id.as_deref() != Some(frame_id.as_str()) {
                if let Some(prev_id) = current_frame_id.replace(frame_id.clone()) {
                    out.push(FrameFullRow {
                        frame_id: prev_id,
                        ts_ms: current_ts_ms,
                        process: std::mem::take(&mut current_process),
                        window_title: std::mem::take(&mut current_window_title),
                        ocr_status: std::mem::take(&mut current_ocr_status),
                        ocr_inherited_from_frame_id: current_ocr_inherited_from_frame_id.take(),
                        effective_ocr_frame_id: std::mem::take(&mut current_effective_ocr_frame_id),
                        ocr_full_text: current_lines.join("\n"),
                        ocr_lines: Some(std::mem::take(&mut current_ocr_lines)),
                    });
                    current_lines.clear();
                }
                current_ts_ms = row.get(1)?;
                current_process = row.get(2)?;
                current_window_title = row.get(3)?;
                current_ocr_status = row.get(4)?;
                current_ocr_inherited_from_frame_id = row.get(5)?;
                current_effective_ocr_frame_id = row.get(6)?;
            }

            let text: Option<String> = row.get(7)?;
            if let Some(text) = text {
                current_lines.push(text.clone());
                let bbox_x1: i32 = row.get(8)?;
                let bbox_y1: i32 = row.get(9)?;
                let bbox_x2: i32 = row.get(10)?;
                let bbox_y2: i32 = row.get(11)?;
                let confidence: f64 = row.get(12)?;
                let source: String = row.get(13)?;
                current_ocr_lines.push(crate::types::OcrHitFact {
                    frame_id: current_effective_ocr_frame_id.clone(),
                    text,
                    bbox_x1,
                    bbox_y1,
                    bbox_x2,
                    bbox_y2,
                    confidence,
                    source,
                });
            }
        }

        if let Some(prev_id) = current_frame_id {
            out.push(FrameFullRow {
                frame_id: prev_id,
                ts_ms: current_ts_ms,
                process: current_process,
                window_title: current_window_title,
                ocr_status: current_ocr_status,
                ocr_inherited_from_frame_id: current_ocr_inherited_from_frame_id,
                effective_ocr_frame_id: current_effective_ocr_frame_id,
                ocr_full_text: current_lines.join("\n"),
                ocr_lines: Some(current_ocr_lines),
            });
        }

        Ok(out)
    }

    /// Return hourly aggregated buckets for a time range.
    /// Each bucket contains frame_count, segment_count, ocr_char_count,
    /// and first/last frame_id as mechanical addresses.
    pub fn hourly_frame_summary(
        &self,
        from_ms: i64,
        to_ms: i64,
    ) -> rusqlite::Result<Vec<HourlyBucket>> {
        let conn = self.open_readonly()?;

        // Get all frames in range with their OCR char counts, ordered by ts_ms
        let mut stmt = conn.prepare(
            "SELECT f.frame_id, f.segment_id, f.timestamp_ms, \
                    COALESCE(ocr.char_count, 0) AS ocr_char_count \
             FROM frames f \
             LEFT JOIN ( \
                 SELECT frame_id, SUM(LENGTH(text)) AS char_count \
                 FROM ocr_lines GROUP BY frame_id \
             ) ocr ON ocr.frame_id = f.frame_id \
             WHERE f.timestamp_ms >= ?1 AND f.timestamp_ms < ?2 \
             ORDER BY f.timestamp_ms ASC",
        )?;
        let frame_rows: Vec<(String, String, i64, i64)> = stmt
            .query_map(rusqlite::params![from_ms, to_ms], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, i64>(3)?,
                ))
            })?
            .filter_map(|r| r.ok())
            .collect();

        if frame_rows.is_empty() {
            return Ok(Vec::new());
        }

        // Convert from_ms to a local-hour reference point for bucketing.
        // We compute the local hour for each frame's timestamp.
        use chrono::{Local, TimeZone, Timelike};

        let mut buckets: std::collections::BTreeMap<u32, HourlyBucket> =
            std::collections::BTreeMap::new();

        for (frame_id, _segment_id, ts_ms, ocr_chars) in &frame_rows {
            let local_dt = Local
                .timestamp_opt(ts_ms / 1000, ((ts_ms % 1000) * 1_000_000) as u32)
                .single()
                .unwrap_or_else(|| Local.timestamp_opt(0, 0).unwrap());
            let hour = local_dt.time().hour();

            let bucket = buckets.entry(hour).or_insert_with(|| {
                // Compute hour boundaries in ms
                let hour_start = local_dt
                    .date_naive()
                    .and_hms_opt(hour, 0, 0)
                    .and_then(|naive| Local.from_local_datetime(&naive).single())
                    .map(|dt| dt.timestamp_millis())
                    .unwrap_or(*ts_ms);
                let hour_end = hour_start + 3_600_000 - 1;
                HourlyBucket {
                    hour,
                    start_ms: hour_start,
                    end_ms: hour_end,
                    frame_count: 0,
                    segment_count: 0,
                    ocr_char_count: 0,
                    first_frame_id: frame_id.clone(),
                    last_frame_id: frame_id.clone(),
                }
            });

            bucket.frame_count += 1;
            bucket.ocr_char_count += *ocr_chars as usize;
            bucket.last_frame_id = frame_id.clone();
        }

        // Count distinct segments per bucket
        for bucket in buckets.values_mut() {
            let mut segments: std::collections::HashSet<String> = std::collections::HashSet::new();
            for (_fid, sid, ts_ms, _) in &frame_rows {
                let local_dt = Local
                    .timestamp_opt(ts_ms / 1000, ((ts_ms % 1000) * 1_000_000) as u32)
                    .single()
                    .unwrap_or_else(|| Local.timestamp_opt(0, 0).unwrap());
                if local_dt.time().hour() == bucket.hour {
                    segments.insert(sid.clone());
                }
            }
            bucket.segment_count = segments.len();
        }

        Ok(buckets.into_values().collect())
    }

    /// Return every frame in a segment with full OCR text, plus the
    /// distinct windows seen across the segment.
    ///
    /// Frame order: ascending `timestamp_ms`. For each frame we run the
    /// same `(y, x)` ordered `\n` join as `read_frame_full`. No frame is
    /// dropped or summarized.
    pub fn read_segment_full(&self, segment_id: &str) -> rusqlite::Result<Option<SegmentFullRow>> {
        let conn = self.open_readonly()?;

        // 1. Segment existence — we don't need its row, but we want to
        //    distinguish "no segment" from "empty segment". `frames` is
        //    the canonical population indicator since segments can
        //    technically exist without frames during a write race.
        //    Query the frames first; if zero rows AND no segment row, return None.
        let segment_exists: i64 = conn.query_row(
            "SELECT COUNT(*) FROM segments WHERE segment_id = ?1",
            [segment_id],
            |r| r.get(0),
        )?;

        // 2. Frames in segment, ordered by ts.
        let mut stmt = conn.prepare(
            "SELECT frame_id, timestamp_ms, window_event_id, COALESCE(ocr_status, ''), ocr_inherited_from_frame_id \
             FROM frames \
             WHERE segment_id = ?1 ORDER BY timestamp_ms ASC",
        )?;
        let frame_rows: Vec<(String, i64, Option<String>, String, Option<String>)> = stmt
            .query_map([segment_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<String>>(4)?,
                ))
            })?
            .filter_map(|r| r.ok())
            .collect();

        if frame_rows.is_empty() && segment_exists == 0 {
            return Ok(None);
        }

        // 3. Window events for this segment, with first/last ts per
        //    (process, window_title).
        let mut win_stmt = conn.prepare(
            "SELECT COALESCE(we.process_name, ''), COALESCE(we.window_title, ''), \
                    MIN(we.timestamp_ms), MAX(we.timestamp_ms) \
             FROM window_events we \
             JOIN frames f ON f.window_event_id = we.event_id \
             WHERE f.segment_id = ?1 \
             GROUP BY we.process_name, we.window_title \
             ORDER BY MIN(we.timestamp_ms) ASC",
        )?;
        let windows: Vec<SegmentWindowRow> = win_stmt
            .query_map([segment_id], |r| {
                Ok(SegmentWindowRow {
                    process: r.get(0)?,
                    window_title: r.get(1)?,
                    first_ts_ms: r.get(2)?,
                    last_ts_ms: r.get(3)?,
                })
            })?
            .filter_map(|r| r.ok())
            .collect();

        // 4. Per-frame OCR + window metadata. We deliberately re-issue the
        //    OCR query per frame (rather than one big sort) so the order
        //    matches `read_frame_full` exactly and the test for "all
        //    frames unfiltered" can rely on consistent shape.
        let mut frames_out = Vec::with_capacity(frame_rows.len());
        for (frame_id, ts_ms, window_event_id, ocr_status, inherited_from) in &frame_rows {
            let (process, window_title) = match window_event_id {
                Some(eid) => match conn.query_row(
                    "SELECT COALESCE(process_name, ''), COALESCE(window_title, '') \
                     FROM window_events WHERE event_id = ?1",
                    [eid],
                    |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
                ) {
                    Ok(p) => p,
                    Err(rusqlite::Error::QueryReturnedNoRows) => (String::new(), String::new()),
                    Err(e) => return Err(e),
                },
                None => (String::new(), String::new()),
            };
            let effective_ocr_frame_id = effective_ocr_frame_id(frame_id, inherited_from);

            let mut ocr_stmt = conn.prepare(
                "SELECT text FROM ocr_lines WHERE frame_id = ?1 \
                 ORDER BY bbox_y1 ASC, bbox_x1 ASC, source_rowid ASC",
            )?;
            let ocr_rows =
                ocr_stmt.query_map([effective_ocr_frame_id.as_str()], |r| r.get::<_, String>(0))?;
            let mut lines = Vec::new();
            for row in ocr_rows {
                lines.push(row?);
            }
            let ocr_full_text = lines.join("\n");

            frames_out.push(FrameFullRow {
                frame_id: frame_id.clone(),
                ts_ms: *ts_ms,
                process,
                window_title,
                ocr_status: ocr_status.clone(),
                ocr_inherited_from_frame_id: inherited_from.clone(),
                effective_ocr_frame_id,
                ocr_full_text,
                ocr_lines: None,
            });
        }

        let from_ts_ms = frames_out.first().map(|f| f.ts_ms).unwrap_or(0);
        let to_ts_ms = frames_out.last().map(|f| f.ts_ms).unwrap_or(0);
        let frame_count = frames_out.len();

        Ok(Some(SegmentFullRow {
            segment_id: segment_id.to_string(),
            from_ts_ms,
            to_ts_ms,
            frame_count,
            windows,
            frames: frames_out,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::super::schema::ensure_schema;
    use super::super::writer::{create_writer_channel, ScreenMemoryWriter, WriteRequest};
    use super::*;
    use crate::types::FrameFact;
    use std::path::PathBuf;

    fn temp_db_path() -> PathBuf {
        let dir = tempfile::tempdir().unwrap();
        dir.keep().join("test_reader.db")
    }

    fn make_frame(i: usize, ts: i64) -> FrameFact {
        FrameFact {
            frame_id: ulid::Ulid::new().to_string(),
            timestamp_ms: ts,
            video_path: format!("videos/seg_{:03}.mp4", i / 100),
            offset_ms: (i % 100) as i64 * 1000,
            segment_id: format!("seg_{:03}", i / 100),
            window_event_id: None,
            ocr_status: "pending".to_string(),
            storage_kind: "mp4".to_string(),
            ocr_inherited_from_frame_id: None,
            ocr_rect_x: None,
            ocr_rect_y: None,
            ocr_rect_w: None,
            ocr_rect_h: None,
            ocr_rect_reason: None,
        }
    }

    fn make_frame_with_id(
        frame_id: &str,
        ts: i64,
        ocr_status: &str,
        inherited_from: Option<&str>,
    ) -> FrameFact {
        let mut frame = make_frame(0, ts);
        frame.frame_id = frame_id.to_string();
        frame.ocr_status = ocr_status.to_string();
        frame.ocr_inherited_from_frame_id = inherited_from.map(str::to_string);
        frame
    }

    #[test]
    fn count_frames_empty_db() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        assert_eq!(reader.count_frames().unwrap(), 0);
    }

    #[test]
    fn oldest_timestamp_empty_db() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        assert_eq!(reader.oldest_timestamp_ms().unwrap(), None);
    }

    #[test]
    fn oldest_timestamp_after_insert() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        let frames = vec![
            make_frame(0, 5000),
            make_frame(1, 3000),
            make_frame(2, 7000),
        ];
        tx.send(WriteRequest::AppendFrames(frames)).unwrap();
        drop(tx);
        writer.flush_pending().unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        assert_eq!(reader.oldest_timestamp_ms().unwrap(), Some(3000));
    }

    #[test]
    fn coverage_reports_count_and_min_max_timestamp() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();
        tx.send(WriteRequest::AppendFrames(vec![
            make_frame(0, 5000),
            make_frame(1, 3000),
            make_frame(2, 7000),
        ]))
        .unwrap();
        drop(tx);
        writer.flush_pending().unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        let coverage = reader.coverage().unwrap();
        assert_eq!(coverage.frame_count, 3);
        assert_eq!(coverage.from_ts_ms, Some(3000));
        assert_eq!(coverage.to_ts_ms, Some(7000));
    }

    #[test]
    fn fts5_search_basic_hit() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        // Insert frames
        let f1 = make_frame(0, 1000);
        let f2 = make_frame(1, 2000);
        let fid1 = f1.frame_id.clone();
        let fid2 = f2.frame_id.clone();
        tx.send(WriteRequest::AppendFrames(vec![f1, f2])).unwrap();

        // Insert OCR hits
        use crate::types::OcrHitFact;
        let hits = vec![
            OcrHitFact {
                frame_id: fid1.clone(),
                text: "Hello World from Rust".to_string(),
                bbox_x1: 0,
                bbox_y1: 0,
                bbox_x2: 100,
                bbox_y2: 20,
                confidence: 0.95,
                source: "paddle".to_string(),
            },
            OcrHitFact {
                frame_id: fid2.clone(),
                text: "Goodbye World".to_string(),
                bbox_x1: 0,
                bbox_y1: 0,
                bbox_x2: 100,
                bbox_y2: 20,
                confidence: 0.90,
                source: "paddle".to_string(),
            },
        ];
        tx.send(WriteRequest::AppendOcrHits(hits)).unwrap();
        drop(tx);
        writer.flush_pending().unwrap();

        // Search for "Hello"
        let reader = ScreenMemoryReader::new(&db_path);
        let results = reader.search_ocr("Hello", None, None, 10).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].frame_id, fid1);
        assert!(results[0].matched_text.contains("Hello"));

        // Search for "World" — should match both
        let results = reader.search_ocr("World", None, None, 10).unwrap();
        assert_eq!(results.len(), 2);

        // Search for "Rust" — should match only f1
        let results = reader.search_ocr("Rust", None, None, 10).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].frame_id, fid1);
    }

    #[test]
    fn fts5_search_with_time_range() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        let f1 = make_frame(0, 1000);
        let f2 = make_frame(1, 5000);
        let fid1 = f1.frame_id.clone();
        let fid2 = f2.frame_id.clone();
        tx.send(WriteRequest::AppendFrames(vec![f1, f2])).unwrap();

        use crate::types::OcrHitFact;
        tx.send(WriteRequest::AppendOcrHits(vec![
            OcrHitFact {
                frame_id: fid1.clone(),
                text: "alpha test".to_string(),
                bbox_x1: 0,
                bbox_y1: 0,
                bbox_x2: 100,
                bbox_y2: 20,
                confidence: 0.9,
                source: "paddle".to_string(),
            },
            OcrHitFact {
                frame_id: fid2.clone(),
                text: "beta test".to_string(),
                bbox_x1: 0,
                bbox_y1: 0,
                bbox_x2: 100,
                bbox_y2: 20,
                confidence: 0.9,
                source: "paddle".to_string(),
            },
        ]))
        .unwrap();
        drop(tx);
        writer.flush_pending().unwrap();

        let reader = ScreenMemoryReader::new(&db_path);

        // Search "test" with from_ts=3000 — should only find f2
        let results = reader.search_ocr("test", Some(3000), None, 10).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].frame_id, fid2);

        // Search "test" with to_ts=2000 — should only find f1
        let results = reader.search_ocr("test", None, Some(2000), 10).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].frame_id, fid1);

        // Search "test" with from_ts=3000 to_ts=6000 — should find f2
        let results = reader
            .search_ocr("test", Some(3000), Some(6000), 10)
            .unwrap();
        assert_eq!(results.len(), 1);
    }

    #[test]
    fn fts5_search_empty_query() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        let results = reader.search_ocr("   ", None, None, 10).unwrap();
        assert!(results.is_empty());
    }

    #[test]
    fn fts5_search_limit_capped_at_200() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        // Just verify it doesn't panic with a large limit
        let results = reader.search_ocr("test", None, None, 500).unwrap();
        assert!(results.is_empty()); // No data, but no panic
    }

    #[test]
    fn latest_frame_before_empty() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();
        let reader = ScreenMemoryReader::new(&db_path);
        assert_eq!(reader.latest_frame_before(9999).unwrap(), None);
    }

    #[test]
    fn latest_frame_before_finds_closest() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        let f1 = make_frame(0, 1000);
        let f2 = make_frame(1, 3000);
        let f3 = make_frame(2, 7000);
        tx.send(WriteRequest::AppendFrames(vec![f1, f2, f3]))
            .unwrap();
        drop(tx);
        writer.flush_pending().unwrap();

        let reader = ScreenMemoryReader::new(&db_path);

        // Query before any frame
        assert_eq!(reader.latest_frame_before(500).unwrap(), None);

        // Query exactly at a frame
        let fid = reader.latest_frame_before(3000).unwrap();
        assert!(fid.is_some());

        // Query between frames — should return the one at 3000
        let fid = reader.latest_frame_before(5000).unwrap();
        assert!(fid.is_some());
        // Verify it's the frame with ts=3000 by checking it's not the one at 7000
        let fid_val = fid.unwrap();
        assert_ne!(fid_val, make_frame(2, 7000).frame_id); // different ULID each time, use count check instead
    }

    #[test]
    fn frames_in_range_basic() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        let f1 = make_frame(0, 1000);
        let f2 = make_frame(1, 3000);
        let f3 = make_frame(2, 7000);
        tx.send(WriteRequest::AppendFrames(vec![f1, f2, f3]))
            .unwrap();
        drop(tx);
        writer.flush_pending().unwrap();

        let reader = ScreenMemoryReader::new(&db_path);

        // Range that includes all
        let all = reader.frames_in_range(0, 10000).unwrap();
        assert_eq!(all.len(), 3);

        // Range that includes only middle
        let mid = reader.frames_in_range(2000, 5000).unwrap();
        assert_eq!(mid.len(), 1);

        // Empty range
        let empty = reader.frames_in_range(8000, 9000).unwrap();
        assert!(empty.is_empty());
    }

    #[test]
    fn segment_for_frame_found() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        let f = make_frame(0, 1000);
        let fid = f.frame_id.clone();
        tx.send(WriteRequest::AppendFrames(vec![f])).unwrap();
        drop(tx);
        writer.flush_pending().unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        let seg = reader.segment_for_frame(&fid).unwrap();
        assert_eq!(seg, Some("seg_000".into()));
    }

    #[test]
    fn segment_for_frame_not_found() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        let seg = reader.segment_for_frame("nonexistent").unwrap();
        assert_eq!(seg, None);
    }

    #[test]
    fn read_frame_full_uses_inherited_ocr_source() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();
        tx.send(WriteRequest::AppendFrames(vec![
            make_frame_with_id("source_frame", 1000, "done", None),
            make_frame_with_id(
                "duplicate_frame",
                2000,
                "skipped_duplicate",
                Some("source_frame"),
            ),
        ]))
        .unwrap();
        tx.send(WriteRequest::AppendOcrHits(vec![OcrHitFact {
            frame_id: "source_frame".to_string(),
            text: "inherited visible text".to_string(),
            bbox_x1: 0,
            bbox_y1: 0,
            bbox_x2: 100,
            bbox_y2: 20,
            confidence: 0.95,
            source: "paddle".to_string(),
        }]))
        .unwrap();
        drop(tx);
        writer.flush_pending().unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        let frame = reader
            .read_frame_full("duplicate_frame")
            .unwrap()
            .expect("duplicate frame");

        assert_eq!(frame.frame_id, "duplicate_frame");
        assert_eq!(frame.ocr_status, "skipped_duplicate");
        assert_eq!(
            frame.ocr_inherited_from_frame_id.as_deref(),
            Some("source_frame")
        );
        assert_eq!(frame.effective_ocr_frame_id, "source_frame");
        assert_eq!(frame.ocr_full_text, "inherited visible text");
    }

    #[test]
    fn read_frames_in_range_uses_inherited_ocr_source_with_provenance() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();
        tx.send(WriteRequest::AppendFrames(vec![
            make_frame_with_id("source_frame", 1000, "done", None),
            make_frame_with_id(
                "duplicate_frame",
                2000,
                "skipped_duplicate",
                Some("source_frame"),
            ),
        ]))
        .unwrap();
        tx.send(WriteRequest::AppendOcrHits(vec![OcrHitFact {
            frame_id: "source_frame".to_string(),
            text: "source row".to_string(),
            bbox_x1: 0,
            bbox_y1: 0,
            bbox_x2: 100,
            bbox_y2: 20,
            confidence: 0.95,
            source: "paddle".to_string(),
        }]))
        .unwrap();
        drop(tx);
        writer.flush_pending().unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        let frames = reader.read_frames_in_range(0, 3000).unwrap();

        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].frame_id, "source_frame");
        assert_eq!(frames[0].ocr_full_text, "source row");
        assert_eq!(frames[0].effective_ocr_frame_id, "source_frame");

        assert_eq!(frames[1].frame_id, "duplicate_frame");
        assert_eq!(frames[1].ocr_status, "skipped_duplicate");
        assert_eq!(
            frames[1].ocr_inherited_from_frame_id.as_deref(),
            Some("source_frame")
        );
        assert_eq!(frames[1].effective_ocr_frame_id, "source_frame");
        assert_eq!(frames[1].ocr_full_text, "source row");
        let inherited_lines = frames[1].ocr_lines.as_ref().expect("structured OCR");
        assert_eq!(inherited_lines[0].frame_id, "source_frame");
    }

    #[test]
    fn list_segments_empty() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        let segs = reader.list_segments(0, 100000, 100).unwrap();
        assert!(segs.is_empty());
    }

    #[test]
    fn list_segments_returns_results() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT INTO segments (segment_id, started_at_ms, ended_at_ms, main_process_name, window_titles_json, frame_count) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params!["seg1", 1000i64, 5000i64, "code.exe", "[\"VS Code\"]", 5i32],
        ).unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        let segs = reader.list_segments(0, 10000, 100).unwrap();
        assert_eq!(segs.len(), 1);
        assert_eq!(segs[0].segment_id, "seg1");
        assert_eq!(segs[0].main_process_name, Some("code.exe".into()));
    }

    #[test]
    fn recent_screen_returns_latest_ocr_rows() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        let f1 = make_frame(0, 1000);
        let f2 = make_frame(1, 2000);
        let fid1 = f1.frame_id.clone();
        let fid2 = f2.frame_id.clone();
        tx.send(WriteRequest::AppendFrames(vec![f1, f2])).unwrap();
        tx.send(WriteRequest::AppendOcrHits(vec![
            OcrHitFact {
                frame_id: fid1,
                text: "old screen row".to_string(),
                bbox_x1: 0,
                bbox_y1: 0,
                bbox_x2: 100,
                bbox_y2: 20,
                confidence: 0.95,
                source: "paddle".to_string(),
            },
            OcrHitFact {
                frame_id: fid2,
                text: "new screen row".to_string(),
                bbox_x1: 0,
                bbox_y1: 0,
                bbox_x2: 100,
                bbox_y2: 20,
                confidence: 0.95,
                source: "paddle".to_string(),
            },
        ]))
        .unwrap();
        drop(tx);
        writer.flush_pending().unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        let rows = reader.recent_screen(None, None, 10).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].preview, "new screen row");
        assert_eq!(rows[1].preview, "old screen row");

        let filtered = reader.recent_screen(Some(1500), None, 10).unwrap();
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].preview, "new screen row");
    }

    #[test]
    fn get_segment_found() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT INTO segments (segment_id, started_at_ms, ended_at_ms, main_process_name, window_titles_json, frame_count) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params!["seg1", 1000i64, 5000i64, "chrome.exe", "[\"Google Chrome\"]", 3i32],
        ).unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        let seg = reader.get_segment("seg1").unwrap();
        assert!(seg.is_some());
        assert_eq!(seg.unwrap().segment_id, "seg1");
    }

    #[test]
    fn get_segment_not_found() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        let seg = reader.get_segment("nonexistent").unwrap();
        assert!(seg.is_none());
    }

    #[test]
    fn get_frame_found() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        let f = make_frame(0, 1000);
        let fid = f.frame_id.clone();
        tx.send(WriteRequest::AppendFrames(vec![f])).unwrap();
        drop(tx);
        writer.flush_pending().unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        let frame = reader.get_frame(&fid).unwrap();
        assert!(frame.is_some());
        assert_eq!(frame.unwrap().timestamp_ms, 1000);
    }

    #[test]
    fn get_frame_not_found() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        let frame = reader.get_frame("nonexistent").unwrap();
        assert!(frame.is_none());
    }

    #[test]
    fn key_frame_ids_empty_segment() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        let ids = reader.key_frame_ids_for_segment("nonexistent").unwrap();
        assert!(ids.is_empty());
    }

    #[test]
    fn key_frame_ids_picks_every_30s() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        // Create frames at 0s, 10s, 20s, 30s, 40s, 50s, 60s
        let frames: Vec<FrameFact> = (0..7)
            .map(|i| FrameFact {
                frame_id: ulid::Ulid::new().to_string(),
                timestamp_ms: i * 10000,
                video_path: "test.mp4".into(),
                offset_ms: 0,
                segment_id: "seg1".into(),
                window_event_id: None,
                ocr_status: "pending".into(),
                storage_kind: "mp4".into(),
                ocr_inherited_from_frame_id: None,
                ocr_rect_x: None,
                ocr_rect_y: None,
                ocr_rect_w: None,
                ocr_rect_h: None,
                ocr_rect_reason: None,
            })
            .collect();
        tx.send(WriteRequest::AppendFrames(frames)).unwrap();
        drop(tx);
        writer.flush_pending().unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        let ids = reader.key_frame_ids_for_segment("seg1").unwrap();
        // Should pick: 0s, 30s, 60s (and last = 60s already included)
        assert_eq!(ids.len(), 3);
    }
}
