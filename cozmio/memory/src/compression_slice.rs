//! Bounded compression slice cursor for oversized packet buffers.
//!
//! When a packet buffer exceeds the model input limit, this module
//! selects a bounded slice from the buffer starting at the cursor's
//! byte offset. The cursor advances only after a successful Gold chunk
//! write, so failed model calls never lose evidence.
//!
//! Anchor: `docs/superpowers/plans/2026-06-02-stage1-12-bounded-world-compression-loop-plan.md` RP-1

#![allow(deprecated)]

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::budget::estimate_tokens;
#[cfg(test)]
use super::budget::MODEL_INPUT_HARD_REJECT_TOKENS;

/// Per-buffer consumption cursor.
///
/// Tracks which byte range of an oversized buffer has been compacted
/// into Gold memory. The cursor advances only after a successful
/// Gold chunk write.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BufferCursor {
    /// Source kind (e.g. "world-current", "world-day").
    pub source_kind: String,
    /// Path to the buffer file.
    pub buffer_path: PathBuf,
    /// Next byte offset to read from.
    pub next_byte_offset: u64,
    /// When the cursor was last advanced after a successful write.
    pub last_consumed_at: Option<String>,
}

/// A bounded slice selected from an oversized buffer.
///
/// The slice stays under the model input hard reject limit and
/// preserves whole source-ref footer lines that belong to the
/// selected evidence range.
#[derive(Debug, Clone)]
pub struct CompressionSlice {
    /// Source kind.
    pub source_kind: String,
    /// Path to the buffer file.
    pub buffer_path: PathBuf,
    /// Start byte offset in the buffer.
    pub start_byte_offset: u64,
    /// End byte offset in the buffer (exclusive).
    pub end_byte_offset: u64,
    /// Estimated tokens in the slice body.
    pub estimated_tokens: u32,
    /// The bounded slice body text.
    pub body: String,
    /// Source refs found in the selected range.
    pub source_refs: Vec<String>,
    /// Date of the segment (for time-segmented backlog).
    pub date: Option<String>,
    /// Segment ID (for time-segmented backlog).
    pub segment_id: Option<String>,
    /// Path to the segment's JSON metadata file.
    pub segment_meta_path: Option<PathBuf>,
}

/// Per-segment consumption cursor for the time-segmented backlog.
///
/// Tracks which byte range of a backlog segment has been compacted
/// into Gold memory. The cursor advances only after a successful
/// Gold chunk write.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SegmentCursor {
    /// Source kind (e.g. "world-session").
    pub source_kind: String,
    /// Date of the segment (e.g. "2026-06-02").
    pub date: String,
    /// Segment ID (e.g. "000001").
    pub segment_id: String,
    /// Path to the segment .md file.
    pub segment_path: PathBuf,
    /// Next byte offset to read from.
    pub next_byte_offset: u64,
    /// When the cursor was last advanced after a successful write.
    pub last_consumed_at: Option<String>,
}

/// Return the cursor file path for a given source kind.
pub fn cursor_path(cursors_dir: &Path, source_kind: &str) -> PathBuf {
    cursors_dir.join(format!("{}.json", source_kind))
}

/// Load a buffer cursor from disk, or return a default starting at offset 0.
pub fn load_cursor(cursors_dir: &Path, source_kind: &str, buffer_path: PathBuf) -> BufferCursor {
    let path = cursor_path(cursors_dir, source_kind);
    if path.exists() {
        if let Ok(content) = std::fs::read_to_string(&path) {
            if let Ok(cursor) = serde_json::from_str::<BufferCursor>(&content) {
                return cursor;
            }
        }
    }
    BufferCursor {
        source_kind: source_kind.to_string(),
        buffer_path,
        next_byte_offset: 0,
        last_consumed_at: None,
    }
}

/// Save a buffer cursor to disk. Atomic write via tmp+rename.
pub fn save_cursor(cursors_dir: &Path, cursor: &BufferCursor) -> Result<(), String> {
    std::fs::create_dir_all(cursors_dir).map_err(|e| format!("create cursors dir failed: {e}"))?;
    let path = cursor_path(cursors_dir, &cursor.source_kind);
    let json = serde_json::to_string_pretty(cursor)
        .map_err(|e| format!("serialize cursor failed: {e}"))?;
    let tmp_path = path.with_extension("json.tmp");
    std::fs::write(&tmp_path, &json).map_err(|e| format!("write cursor tmp failed: {e}"))?;
    std::fs::rename(&tmp_path, &path).map_err(|e| format!("rename cursor failed: {e}"))?;
    Ok(())
}

/// Select the next bounded slice from a buffer.
///
/// Reads from the cursor's `next_byte_offset`, caps at
/// `MODEL_INPUT_HARD_REJECT_TOKENS`, prefers line boundaries,
/// and preserves whole source-ref footer lines.
///
/// Returns `None` when no unread bytes remain in the buffer.
pub fn select_next_slice(
    cursors_dir: &Path,
    source_kind: &str,
    max_tokens: u32,
) -> Result<Option<CompressionSlice>, String> {
    let buffer_path = cursors_dir
        .parent()
        .ok_or("cursors dir has no parent")?
        .join("buffers")
        .join(format!("{}.md", source_kind));

    if !buffer_path.exists() {
        return Ok(None);
    }

    let full_content =
        std::fs::read_to_string(&buffer_path).map_err(|e| format!("read buffer failed: {e}"))?;

    let cursor = load_cursor(cursors_dir, source_kind, buffer_path.clone());
    let start = cursor.next_byte_offset as usize;

    if start >= full_content.len() {
        return Ok(None);
    }

    let remaining = &full_content[start..];

    // Find the maximum byte offset we can read while staying under token limit.
    let max_bytes = (max_tokens as f32 * super::budget::TOKEN_CHARS_DIVISOR) as usize;
    let cut_bytes = if remaining.len() <= max_bytes {
        remaining.len()
    } else {
        // Find a safe UTF-8 boundary at or before max_bytes.
        let mut end = max_bytes;
        while end > 0 && !remaining.is_char_boundary(end) {
            end -= 1;
        }
        if end == 0 {
            return Ok(None);
        }
        end
    };

    let mut slice_text = &remaining[..cut_bytes];

    // If we didn't consume everything, try to end on a line boundary.
    if cut_bytes < remaining.len() {
        if let Some(last_newline) = slice_text.rfind('\n') {
            // Only cut at newline if we keep at least half the slice.
            if last_newline > cut_bytes / 2 {
                slice_text = &slice_text[..last_newline + 1];
            }
        }
    }

    // Extract source refs from the selected range.
    let source_refs = extract_source_refs(slice_text);
    let end_byte = start + slice_text.len();

    Ok(Some(CompressionSlice {
        source_kind: source_kind.to_string(),
        buffer_path,
        start_byte_offset: start as u64,
        end_byte_offset: end_byte as u64,
        estimated_tokens: estimate_tokens(slice_text),
        body: slice_text.to_string(),
        source_refs,
        date: None,
        segment_id: None,
        segment_meta_path: None,
    }))
}

/// Advance the cursor after a successful Gold chunk write.
///
/// Only call this after the chunk, branch, tree index, and spine
/// writes have all completed successfully.
pub fn advance_cursor_after_success(
    cursors_dir: &Path,
    slice: &CompressionSlice,
) -> Result<(), String> {
    let cursor = BufferCursor {
        source_kind: slice.source_kind.clone(),
        buffer_path: slice.buffer_path.clone(),
        next_byte_offset: slice.end_byte_offset,
        last_consumed_at: Some(chrono::Utc::now().to_rfc3339()),
    };
    save_cursor(cursors_dir, &cursor)
}

/// Extract source refs from text.
///
/// This is a public helper used by both compression_slice and scheduler
/// for extracting source refs from model output and buffer content.
pub fn extract_source_refs_from_text(text: &str) -> Vec<String> {
    extract_source_refs(text)
}

// === Time-Segmented Backlog Slice Selection (RP-2) ===

/// Segment cursor file path.
fn segment_cursor_path(
    cursors_dir: &Path,
    source_kind: &str,
    date: &str,
    segment_id: &str,
) -> PathBuf {
    cursors_dir
        .join("segments")
        .join(format!("{}_{}_{}.json", source_kind, date, segment_id))
}

/// Load a segment cursor from disk.
pub fn load_segment_cursor(
    cursors_dir: &Path,
    source_kind: &str,
    date: &str,
    segment_id: &str,
    segment_path: PathBuf,
) -> SegmentCursor {
    let path = segment_cursor_path(cursors_dir, source_kind, date, segment_id);
    if path.exists() {
        if let Ok(content) = std::fs::read_to_string(&path) {
            if let Ok(cursor) = serde_json::from_str::<SegmentCursor>(&content) {
                return cursor;
            }
        }
    }
    SegmentCursor {
        source_kind: source_kind.to_string(),
        date: date.to_string(),
        segment_id: segment_id.to_string(),
        segment_path,
        next_byte_offset: 0,
        last_consumed_at: None,
    }
}

/// Save a segment cursor to disk. Atomic write via tmp+rename.
pub fn save_segment_cursor(cursors_dir: &Path, cursor: &SegmentCursor) -> Result<(), String> {
    let path = segment_cursor_path(
        cursors_dir,
        &cursor.source_kind,
        &cursor.date,
        &cursor.segment_id,
    );
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("create segment cursors dir failed: {e}"))?;
    }
    let json = serde_json::to_string_pretty(cursor)
        .map_err(|e| format!("serialize segment cursor failed: {e}"))?;
    let tmp_path = path.with_extension("json.tmp");
    std::fs::write(&tmp_path, &json)
        .map_err(|e| format!("write segment cursor tmp failed: {e}"))?;
    std::fs::rename(&tmp_path, &path).map_err(|e| format!("rename segment cursor failed: {e}"))?;
    Ok(())
}

/// Select the next bounded slice from the time-segmented backlog.
///
/// Selection order:
/// 1. Oldest date
/// 2. Lowest segment ID within that date
/// 3. Cursor byte offset within that segment
///
/// Returns `None` when no pending segments remain.
pub fn select_next_backlog_slice(
    paths: &super::paths::MemoryRuntimePaths,
    max_tokens: u32,
) -> Result<Option<CompressionSlice>, String> {
    use super::packet;

    let pending = packet::list_pending_backlog_segments(&paths.packet_backlog_dir)?;

    log::info!(
        "[compression_slice] select_next_backlog_slice: found {} pending segments",
        pending.len()
    );

    for (_json_path, meta) in &pending {
        let segment_md_path = paths
            .packet_backlog_dir
            .join(&meta.source_kind)
            .join(&meta.date)
            .join(format!("{}.md", meta.segment_id));

        if !segment_md_path.exists() {
            log::warn!(
                "[compression_slice] segment md missing: {}",
                segment_md_path.display()
            );
            continue;
        }

        let full_content = std::fs::read_to_string(&segment_md_path)
            .map_err(|e| format!("read segment failed: {e}"))?;

        let cursor = load_segment_cursor(
            &paths.packet_cursors_dir,
            &meta.source_kind,
            &meta.date,
            &meta.segment_id,
            segment_md_path.clone(),
        );

        let start = cursor.next_byte_offset as usize;
        log::info!(
            "[compression_slice] checking segment {} date={} content_len={} cursor_offset={} md_path={}",
            meta.segment_id,
            meta.date,
            full_content.len(),
            start,
            segment_md_path.display()
        );
        if start >= full_content.len() {
            // This segment is fully consumed — update its status
            let _ = packet::save_segment_meta(
                &paths
                    .packet_backlog_dir
                    .join(&meta.source_kind)
                    .join(&meta.date)
                    .join(format!("{}.json", meta.segment_id)),
                &packet::PacketBacklogSegmentMeta {
                    status: packet::BacklogSegmentStatus::Consumed,
                    ..meta.clone()
                },
            );
            continue;
        }

        let remaining = &full_content[start..];

        // Find the maximum byte offset we can read while staying under token limit.
        let max_bytes = (max_tokens as f32 * super::budget::TOKEN_CHARS_DIVISOR) as usize;
        let cut_bytes = if remaining.len() <= max_bytes {
            remaining.len()
        } else {
            let mut end = max_bytes;
            while end > 0 && !remaining.is_char_boundary(end) {
                end -= 1;
            }
            if end == 0 {
                return Ok(None);
            }
            end
        };

        let mut slice_text = &remaining[..cut_bytes];

        // If we didn't consume everything, try to end on a line boundary.
        if cut_bytes < remaining.len() {
            if let Some(last_newline) = slice_text.rfind('\n') {
                if last_newline > cut_bytes / 2 {
                    slice_text = &slice_text[..last_newline + 1];
                }
            }
        }

        let source_refs = extract_source_refs(slice_text);
        let end_byte = start + slice_text.len();

        let meta_path = paths
            .packet_backlog_dir
            .join(&meta.source_kind)
            .join(&meta.date)
            .join(format!("{}.json", meta.segment_id));

        return Ok(Some(CompressionSlice {
            source_kind: meta.source_kind.clone(),
            buffer_path: segment_md_path,
            start_byte_offset: start as u64,
            end_byte_offset: end_byte as u64,
            estimated_tokens: estimate_tokens(slice_text),
            body: slice_text.to_string(),
            source_refs,
            date: Some(meta.date.clone()),
            segment_id: Some(meta.segment_id.clone()),
            segment_meta_path: Some(meta_path),
        }));
    }

    Ok(None)
}

/// Advance a segment cursor after a successful Gold chunk write.
///
/// Only call this after all downstream artifacts (chunk, branch,
/// tree index, spine) have been written successfully.
pub fn advance_segment_cursor_after_success(
    cursors_dir: &Path,
    slice: &CompressionSlice,
) -> Result<(), String> {
    let date = slice.date.as_deref().unwrap_or("unknown");
    let segment_id = slice.segment_id.as_deref().unwrap_or("000000");

    let cursor = SegmentCursor {
        source_kind: slice.source_kind.clone(),
        date: date.to_string(),
        segment_id: segment_id.to_string(),
        segment_path: slice.buffer_path.clone(),
        next_byte_offset: slice.end_byte_offset,
        last_consumed_at: Some(chrono::Utc::now().to_rfc3339()),
    };
    save_segment_cursor(cursors_dir, &cursor)
}

/// Extract source refs from text (private).
fn extract_source_refs(text: &str) -> Vec<String> {
    let mut refs = Vec::new();
    for cap in regex::Regex::new(r"\[(frame_id|segment_id):[A-Za-z0-9]+\]")
        .unwrap()
        .find_iter(text)
    {
        refs.push(cap.as_str().to_string());
    }
    refs.dedup();
    refs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup_buffer(dir: &Path, source_kind: &str, content: &str) -> PathBuf {
        let buffers_dir = dir.join("buffers");
        std::fs::create_dir_all(&buffers_dir).unwrap();
        let path = buffers_dir.join(format!("{}.md", source_kind));
        std::fs::write(&path, content).unwrap();
        path
    }

    #[test]
    fn cursor_path_format() {
        let dir = Path::new("/tmp/cursors");
        let p = cursor_path(dir, "world-current");
        assert_eq!(p, PathBuf::from("/tmp/cursors/world-current.json"));
    }

    #[test]
    fn load_cursor_returns_default_when_missing() {
        let dir = tempfile::tempdir().unwrap();
        let cursor = load_cursor(dir.path(), "world-current", PathBuf::from("/tmp/buf.md"));
        assert_eq!(cursor.next_byte_offset, 0);
        assert!(cursor.last_consumed_at.is_none());
    }

    #[test]
    fn save_and_load_cursor_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let cursor = BufferCursor {
            source_kind: "world-current".to_string(),
            buffer_path: PathBuf::from("/tmp/buf.md"),
            next_byte_offset: 12345,
            last_consumed_at: Some("2026-06-02T00:00:00Z".to_string()),
        };
        save_cursor(dir.path(), &cursor).unwrap();
        let loaded = load_cursor(dir.path(), "world-current", PathBuf::from("/tmp/buf.md"));
        assert_eq!(loaded.next_byte_offset, 12345);
        assert!(loaded.last_consumed_at.is_some());
    }

    #[test]
    fn select_next_slice_small_buffer() {
        let dir = tempfile::tempdir().unwrap();
        setup_buffer(dir.path(), "world-current", "small content\n");
        let cursors_dir = dir.path().join("cursors");
        std::fs::create_dir_all(&cursors_dir).unwrap();

        let slice = select_next_slice(
            &cursors_dir,
            "world-current",
            MODEL_INPUT_HARD_REJECT_TOKENS,
        )
        .unwrap();
        assert!(slice.is_some());
        let s = slice.unwrap();
        assert_eq!(s.body, "small content\n");
        assert_eq!(s.start_byte_offset, 0);
        assert_eq!(s.end_byte_offset, 14);
    }

    #[test]
    fn select_next_slice_returns_none_when_fully_consumed() {
        let dir = tempfile::tempdir().unwrap();
        setup_buffer(dir.path(), "world-current", "done");
        let cursors_dir = dir.path().join("cursors");
        std::fs::create_dir_all(&cursors_dir).unwrap();

        // Consume the slice
        let s = select_next_slice(
            &cursors_dir,
            "world-current",
            MODEL_INPUT_HARD_REJECT_TOKENS,
        )
        .unwrap()
        .unwrap();
        advance_cursor_after_success(&cursors_dir, &s).unwrap();

        // Second read should return None
        let s2 = select_next_slice(
            &cursors_dir,
            "world-current",
            MODEL_INPUT_HARD_REJECT_TOKENS,
        )
        .unwrap();
        assert!(s2.is_none());
    }

    #[test]
    fn select_next_slice_large_buffer_caps_at_limit() {
        let dir = tempfile::tempdir().unwrap();
        // Create a buffer with ~50000 tokens worth of text
        let big_text = "x".repeat(175_000); // 175000 / 3.5 = 50000 tokens
        setup_buffer(dir.path(), "world-current", &big_text);
        let cursors_dir = dir.path().join("cursors");
        std::fs::create_dir_all(&cursors_dir).unwrap();

        let slice = select_next_slice(
            &cursors_dir,
            "world-current",
            MODEL_INPUT_HARD_REJECT_TOKENS,
        )
        .unwrap()
        .unwrap();

        // Slice must be under the hard reject limit
        assert!(slice.estimated_tokens <= MODEL_INPUT_HARD_REJECT_TOKENS);
        // But should be a meaningful chunk
        assert!(slice.estimated_tokens > 100);
    }

    #[test]
    fn select_next_slice_preserves_source_refs() {
        let dir = tempfile::tempdir().unwrap();
        let content =
            "Window event [frame_id:ABC12345] and segment [segment_id:XYZ98765]\nMore text here.\n";
        setup_buffer(dir.path(), "world-current", content);
        let cursors_dir = dir.path().join("cursors");
        std::fs::create_dir_all(&cursors_dir).unwrap();

        let slice = select_next_slice(
            &cursors_dir,
            "world-current",
            MODEL_INPUT_HARD_REJECT_TOKENS,
        )
        .unwrap()
        .unwrap();

        assert!(slice
            .source_refs
            .contains(&"[frame_id:ABC12345]".to_string()));
        assert!(slice
            .source_refs
            .contains(&"[segment_id:XYZ98765]".to_string()));
    }

    #[test]
    fn advance_cursor_preserves_remaining_content() {
        let dir = tempfile::tempdir().unwrap();
        let content = "line1\nline2\nline3\nline4\nline5\n";
        setup_buffer(dir.path(), "world-current", content);
        let cursors_dir = dir.path().join("cursors");
        std::fs::create_dir_all(&cursors_dir).unwrap();

        let s1 = select_next_slice(&cursors_dir, "world-current", 500) // small limit
            .unwrap()
            .unwrap();
        advance_cursor_after_success(&cursors_dir, &s1).unwrap();

        // Should still have remaining content
        let s2 = select_next_slice(
            &cursors_dir,
            "world-current",
            MODEL_INPUT_HARD_REJECT_TOKENS,
        )
        .unwrap();
        assert!(s2.is_some());
        let s2 = s2.unwrap();
        assert!(s2.start_byte_offset > 0);
    }

    #[test]
    fn select_next_slice_handles_chinese_text() {
        let dir = tempfile::tempdir().unwrap();
        let content = "中文片段甲乙丙 [frame_id:TEST1234]\n第二行多字节文本\n";
        setup_buffer(dir.path(), "world-current", content);
        let cursors_dir = dir.path().join("cursors");
        std::fs::create_dir_all(&cursors_dir).unwrap();

        let slice = select_next_slice(
            &cursors_dir,
            "world-current",
            MODEL_INPUT_HARD_REJECT_TOKENS,
        )
        .unwrap()
        .unwrap();

        assert!(slice.body.contains("中文片段"));
        assert!(slice
            .source_refs
            .contains(&"[frame_id:TEST1234]".to_string()));
    }

    #[test]
    fn select_next_slice_handles_emoji() {
        let dir = tempfile::tempdir().unwrap();
        let content = "ascii-token 🌍 unicode-token 🚀 [frame_id:EMOJI0001]\n";
        setup_buffer(dir.path(), "world-current", content);
        let cursors_dir = dir.path().join("cursors");
        std::fs::create_dir_all(&cursors_dir).unwrap();

        let slice = select_next_slice(
            &cursors_dir,
            "world-current",
            MODEL_INPUT_HARD_REJECT_TOKENS,
        )
        .unwrap()
        .unwrap();

        assert!(slice.body.contains("🌍"));
        assert!(slice
            .source_refs
            .contains(&"[frame_id:EMOJI0001]".to_string()));
    }
}
