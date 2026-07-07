//! Canonical packet buffers from Bronze sources.
//!
//! Scans world sessions, day files, model traces, and current.md
//! to produce canonical packets. Packets are appended to buffer files
//! and trigger digestion when reaching the token threshold.
//!
//! Anchor: `docs/superpowers/plans/2026-06-01-stage1-11-world-digestion-pipeline-plan.md` RP-2

#![allow(deprecated)]

use std::collections::BTreeMap;
use std::io::BufRead;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::budget::{
    estimate_tokens, MODEL_INPUT_HARD_REJECT_TOKENS, PACKET_HARD_REJECT_TOKENS,
    PACKET_TRIGGER_TOKENS, TOKEN_CHARS_DIVISOR,
};

/// Status of a backlog segment in the compression queue.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BacklogSegmentStatus {
    /// Waiting to be processed.
    Pending,
    /// Currently being processed by a compression job.
    Running,
    /// Successfully consumed — Gold chunk written.
    Consumed,
    /// Model call failed, waiting for retry.
    FailedWaitingRetry,
    /// Content ready but needs finalize (thinking-only response).
    NeedsFinalize,
    /// Archived after successful consumption.
    Archived,
}

impl std::fmt::Display for BacklogSegmentStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BacklogSegmentStatus::Pending => write!(f, "pending"),
            BacklogSegmentStatus::Running => write!(f, "running"),
            BacklogSegmentStatus::Consumed => write!(f, "consumed"),
            BacklogSegmentStatus::FailedWaitingRetry => write!(f, "failed_waiting_retry"),
            BacklogSegmentStatus::NeedsFinalize => write!(f, "needs_finalize"),
            BacklogSegmentStatus::Archived => write!(f, "archived"),
        }
    }
}

/// Mechanical metadata for a backlog segment.
///
/// A segment is a bounded unit in the time-segmented compression queue.
/// All fields are mechanical facts — no semantic labels.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PacketBacklogSegmentMeta {
    pub segment_id: String,
    pub source_kind: String,
    pub date: String,
    pub created_at: String,
    pub time_start: Option<String>,
    pub time_end: Option<String>,
    pub source_paths: Vec<String>,
    pub packet_ids: Vec<String>,
    pub content_hashes: Vec<String>,
    pub source_refs: Vec<String>,
    pub byte_count: u64,
    pub estimated_tokens: u32,
    pub status: BacklogSegmentStatus,
}

/// Result of appending a packet to the backlog.
#[derive(Debug, Clone)]
pub struct BacklogAppendResult {
    /// Path to the segment .md file.
    pub segment_md_path: std::path::PathBuf,
    /// Path to the segment .json metadata file.
    pub segment_json_path: std::path::PathBuf,
    /// The segment ID.
    pub segment_id: String,
    /// Whether this segment is new (just created) or existing (appended to).
    pub is_new_segment: bool,
}

/// A canonical packet extracted from a Bronze source.
#[deprecated(
    note = "RP-4: Silver layer CanonicalPacket is deprecated; use Gold chunk or direct Bronze reads instead"
)]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CanonicalPacket {
    pub packet_id: String,
    pub created_at: String,
    pub source_kind: String,
    pub source_paths: Vec<String>,
    pub source_refs: Vec<String>,
    pub time_start: Option<String>,
    pub time_end: Option<String>,
    pub body: String,
    pub content_hash: String,
    pub estimated_tokens: u32,
}

/// Cursor tracking position in Bronze source streams.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PacketCursor {
    pub world_current_hash: Option<String>,
    pub latest_day_path: Option<String>,
    pub latest_day_byte_offset: u64,
    pub day_byte_offsets: BTreeMap<String, u64>,
    pub latest_session_path: Option<String>,
    pub latest_session_byte_offset: u64,
    pub session_byte_offsets: BTreeMap<String, u64>,
    pub latest_model_trace_path: Option<String>,
    pub latest_model_trace_line: usize,
    /// RP-5: Latest screen_memory segment_id processed.
    pub latest_screen_memory_segment_id: Option<String>,
    /// RP-5: Latest screen_memory frame_id processed.
    pub latest_screen_memory_frame_id: Option<String>,
    /// RP-5: Latest screen_memory time_end_ms processed.
    pub latest_screen_memory_time_end_ms: Option<i64>,
    /// RP-5: Content hash of last screen_memory packet (dedup).
    pub latest_screen_memory_hash: Option<String>,
}

fn byte_offset_for_source_file(
    offsets: &mut BTreeMap<String, u64>,
    legacy_latest_path: Option<&str>,
    legacy_latest_offset: u64,
    allow_legacy_backfill_skip: bool,
    path: &Path,
    path_str: &str,
) -> Result<u64, String> {
    if let Some(offset) = offsets.get(path_str) {
        return Ok(*offset);
    }

    if legacy_latest_path == Some(path_str) {
        return Ok(legacy_latest_offset);
    }

    if allow_legacy_backfill_skip {
        if let Some(legacy_path) = legacy_latest_path {
            if path_str < legacy_path {
                let len = std::fs::metadata(path)
                    .map_err(|e| format!("read source metadata failed: {e}"))?
                    .len();
                offsets.insert(path_str.to_string(), len);
                return Ok(len);
            }
        }
    }

    Ok(0)
}

fn clamp_to_char_boundary(content: &str, offset: u64) -> usize {
    if offset as usize > content.len() {
        return 0;
    }

    let mut idx = offset as usize;
    while idx > 0 && !content.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

/// Load the packet cursor from disk.
pub fn load_cursor(cursor_path: &Path) -> PacketCursor {
    match std::fs::read_to_string(cursor_path) {
        Ok(data) => serde_json::from_str(&data).unwrap_or_default(),
        Err(_) => PacketCursor::default(),
    }
}

/// Save the packet cursor to disk atomically.
pub fn save_cursor(cursor_path: &Path, cursor: &PacketCursor) -> Result<(), String> {
    let json = serde_json::to_string_pretty(cursor)
        .map_err(|e| format!("serialize cursor failed: {e}"))?;
    let tmp_path = cursor_path.with_extension("json.tmp");
    std::fs::write(&tmp_path, &json).map_err(|e| format!("write cursor tmp failed: {e}"))?;
    std::fs::rename(&tmp_path, cursor_path).map_err(|e| format!("rename cursor failed: {e}"))?;
    Ok(())
}

/// Scan Bronze sources and produce new canonical packets.
///
/// Source order:
/// 1. `world/sessions/*.md`
/// 2. `world/days/YYYY-MM-DD.md`
/// 3. `traces/model_runs/YYYY-MM-DD.jsonl`
/// 4. `world/current.md`
///
/// Returns new packets and updated cursor.
pub fn scan_bronze_sources(
    data_dir: &Path,
    cursor: &PacketCursor,
) -> Result<(Vec<CanonicalPacket>, PacketCursor), String> {
    let mut packets = Vec::new();
    let mut new_cursor = cursor.clone();

    let app_paths = crate::utils::paths::AppPaths::new(data_dir);
    let state_paths = &app_paths.state;

    // 1. Scan world sessions
    let sessions_dir = &state_paths.sessions_root;
    if sessions_dir.exists() {
        scan_session_files(sessions_dir, &mut packets, &mut new_cursor)?;
    }

    // 2. Scan world days
    let days_dir = state_paths.world.join("days");
    if days_dir.exists() {
        scan_day_files(&days_dir, &mut packets, &mut new_cursor)?;
    }

    // 3. Scan model traces
    let traces_dir = &app_paths.output.trace_model_runs_dir;
    if traces_dir.exists() {
        scan_trace_files(traces_dir, &mut packets, &mut new_cursor)?;
    }

    // 4. Scan current.md
    let current_path = state_paths.current_md_path();
    if current_path.exists() {
        scan_current_file(&current_path, &mut packets, &mut new_cursor)?;
    }

    // 5. RP-5: Scan screen_memory.db for recent frames (bounded ranges).
    let sm_db_path = app_paths.perception.screen.db_path;
    if sm_db_path.exists() {
        scan_screen_memory_refs(&sm_db_path, &mut packets, &mut new_cursor)?;
    }

    Ok((packets, new_cursor))
}

/// Append a packet to its source-kind buffer file.
///
/// Skips duplicate content (same content_hash already in buffer).
/// Returns Ok(true) if the buffer now exceeds the trigger threshold.
pub fn append_to_buffer(buffers_dir: &Path, packet: &CanonicalPacket) -> Result<bool, String> {
    let buffer_path = buffers_dir.join(format!("{}.md", packet.source_kind));

    // Check for duplicate content hash in existing buffer to prevent
    // re-scanned packets from growing the buffer unboundedly.
    if buffer_path.exists() {
        if let Ok(existing) = std::fs::read_to_string(&buffer_path) {
            if existing.contains(&packet.content_hash) {
                // Already in buffer, skip
                let buffer_size = existing.len() as f32;
                let buffer_tokens = (buffer_size / TOKEN_CHARS_DIVISOR).ceil() as u32;
                return Ok(buffer_tokens >= PACKET_TRIGGER_TOKENS);
            }
        }
    }

    // Build the packet header with mechanical metadata
    let header = format!(
        "<!-- packet_id:{} source_paths:{} content_hash:{} estimated_tokens:{} -->\n",
        packet.packet_id,
        packet.source_paths.join(","),
        packet.content_hash,
        packet.estimated_tokens,
    );

    let entry = format!("{}\n{}\n\n", header, packet.body);

    // Append to buffer
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&buffer_path)
        .map_err(|e| format!("open buffer failed: {e}"))?;
    file.write_all(entry.as_bytes())
        .map_err(|e| format!("write buffer failed: {e}"))?;

    // Check if buffer exceeds trigger using file size instead of full read.
    let buffer_size = std::fs::metadata(&buffer_path)
        .map(|m| m.len())
        .unwrap_or(0);
    let buffer_tokens = (buffer_size as f32 / TOKEN_CHARS_DIVISOR).ceil() as u32;

    Ok(buffer_tokens >= PACKET_TRIGGER_TOKENS)
}

/// Read a buffer file and return its content.
pub fn read_buffer(buffers_dir: &Path, source_kind: &str) -> Result<Option<String>, String> {
    let buffer_path = buffers_dir.join(format!("{}.md", source_kind));
    if !buffer_path.exists() {
        return Ok(None);
    }
    let content =
        std::fs::read_to_string(&buffer_path).map_err(|e| format!("read buffer failed: {e}"))?;
    Ok(Some(content))
}

/// Clear a buffer file after successful digestion.
pub fn clear_buffer(buffers_dir: &Path, source_kind: &str) -> Result<(), String> {
    let buffer_path = buffers_dir.join(format!("{}.md", source_kind));
    if buffer_path.exists() {
        std::fs::write(&buffer_path, "").map_err(|e| format!("clear buffer failed: {e}"))?;
    }
    Ok(())
}

/// Append a packet to the time-segmented backlog queue.
///
/// Creates a new segment or appends to the current pending segment.
/// Segments are organized as:
///   `<backlog_dir>/<source_kind>/<YYYY-MM-DD>/<segment_id>.md`
///   `<backlog_dir>/<source_kind>/<YYYY-MM-DD>/<segment_id>.json`
///
/// Dedup by content_hash within the same source_kind + date (pending/running segments).
/// Segment rolls over when it would exceed MODEL_INPUT_HARD_REJECT_TOKENS.
#[deprecated(note = "RP-4: backlog queue is deprecated; use direct Bronze reads instead")]
pub fn append_to_backlog_segment(
    backlog_dir: &Path,
    packet: &CanonicalPacket,
) -> Result<BacklogAppendResult, String> {
    let date = if packet.created_at.len() >= 10 {
        &packet.created_at[..10]
    } else {
        "unknown"
    };

    let segment_dir = backlog_dir.join(&packet.source_kind).join(date);
    std::fs::create_dir_all(&segment_dir)
        .map_err(|e| format!("create backlog segment dir failed: {e}"))?;

    // Find current pending segment for this source_kind + date
    let (segment_id, segment_md_path, segment_json_path, is_new) =
        find_or_create_pending_segment(&segment_dir, &packet.source_kind, date, packet)?;

    // Check for duplicate content hash in the segment
    if segment_md_path.exists() {
        if let Ok(existing) = std::fs::read_to_string(&segment_md_path) {
            if existing.contains(&packet.content_hash) {
                return Ok(BacklogAppendResult {
                    segment_md_path,
                    segment_json_path,
                    segment_id,
                    is_new_segment: false,
                });
            }
        }
    }

    // Build the packet header with mechanical metadata
    let header = format!(
        "<!-- packet_id:{} source_paths:{} content_hash:{} estimated_tokens:{} -->\n",
        packet.packet_id,
        packet.source_paths.join(","),
        packet.content_hash,
        packet.estimated_tokens,
    );

    let entry = format!("{}\n{}\n\n", header, packet.body);

    // Append to segment md file
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&segment_md_path)
        .map_err(|e| format!("open backlog segment failed: {e}"))?;
    file.write_all(entry.as_bytes())
        .map_err(|e| format!("write backlog segment failed: {e}"))?;

    // Update segment metadata
    update_segment_meta(
        &segment_json_path,
        &segment_id,
        &packet.source_kind,
        date,
        packet,
    )?;

    Ok(BacklogAppendResult {
        segment_md_path,
        segment_json_path,
        segment_id,
        is_new_segment: is_new,
    })
}

/// Find an existing pending segment or create a new one.
///
/// Returns (segment_id, md_path, json_path, is_new).
#[allow(unused_variables)]
fn find_or_create_pending_segment(
    segment_dir: &Path,
    source_kind: &str,
    date: &str,
    packet: &CanonicalPacket,
) -> Result<(String, std::path::PathBuf, std::path::PathBuf, bool), String> {
    use super::budget::MODEL_INPUT_HARD_REJECT_TOKENS;

    // List existing segments in date directory
    let mut segments: Vec<(String, std::path::PathBuf)> = Vec::new();
    if segment_dir.exists() {
        for entry in
            std::fs::read_dir(segment_dir).map_err(|e| format!("read segment dir failed: {e}"))?
        {
            let entry = entry.map_err(|e| format!("read segment entry failed: {e}"))?;
            let path = entry.path();
            if path.extension().map(|e| e == "json").unwrap_or(false) {
                if let Ok(meta) = load_segment_meta(&path) {
                    if meta.status == BacklogSegmentStatus::Pending
                        || meta.status == BacklogSegmentStatus::Running
                    {
                        segments.push((meta.segment_id, path));
                    }
                }
            }
        }
    }

    segments.sort_by(|a, b| a.0.cmp(&b.0));

    // Only check the last N segments to avoid O(n²) performance
    let check_limit = 10;
    let start_idx = segments.len().saturating_sub(check_limit);
    let segments_to_check = &segments[start_idx..];

    // Try to find a segment that can accept this packet
    for (seg_id, json_path) in segments_to_check {
        if let Ok(meta) = load_segment_meta(json_path) {
            // Check if adding this packet would exceed the limit
            let new_tokens = meta.estimated_tokens + packet.estimated_tokens;
            if new_tokens <= MODEL_INPUT_HARD_REJECT_TOKENS {
                // Check for duplicate hash
                let md_path = segment_dir.join(format!("{}.md", seg_id));
                if md_path.exists() {
                    if let Ok(existing) = std::fs::read_to_string(&md_path) {
                        if existing.contains(&packet.content_hash) {
                            // Already in this segment
                            return Ok((seg_id.clone(), md_path, json_path.clone(), false));
                        }
                    }
                }
                // Can append to this segment
                return Ok((seg_id.clone(), md_path, json_path.clone(), false));
            }
        }
    }

    // Create new segment
    let next_id = next_segment_id(segment_dir)?;
    let md_path = segment_dir.join(format!("{}.md", next_id));
    let json_path = segment_dir.join(format!("{}.json", next_id));

    Ok((next_id, md_path, json_path, true))
}

/// Generate the next segment ID (zero-padded 6 digits).
fn next_segment_id(segment_dir: &Path) -> Result<String, String> {
    let mut max_id = 0u64;
    if segment_dir.exists() {
        for entry in std::fs::read_dir(segment_dir).map_err(|e| format!("read segment dir: {e}"))? {
            let entry = entry.map_err(|e| format!("read entry: {e}"))?;
            let name = entry.file_name().to_string_lossy().to_string();
            // Strip extension and parse as number
            if let Some(stem) = name.split('.').next() {
                if let Ok(n) = stem.parse::<u64>() {
                    max_id = max_id.max(n);
                }
            }
        }
    }
    Ok(format!("{:06}", max_id + 1))
}

/// Load segment metadata from a JSON file.
pub fn load_segment_meta(json_path: &Path) -> Result<PacketBacklogSegmentMeta, String> {
    let content =
        std::fs::read_to_string(json_path).map_err(|e| format!("read segment meta failed: {e}"))?;
    serde_json::from_str(&content).map_err(|e| format!("parse segment meta failed: {e}"))
}

/// Save segment metadata to a JSON file. Atomic write via tmp+rename.
pub fn save_segment_meta(json_path: &Path, meta: &PacketBacklogSegmentMeta) -> Result<(), String> {
    let json = serde_json::to_string_pretty(meta)
        .map_err(|e| format!("serialize segment meta failed: {e}"))?;
    let tmp_path = json_path.with_extension("json.tmp");
    std::fs::write(&tmp_path, &json).map_err(|e| format!("write segment meta tmp failed: {e}"))?;
    std::fs::rename(&tmp_path, json_path)
        .map_err(|e| format!("rename segment meta failed: {e}"))?;
    Ok(())
}

/// Update segment metadata with a new packet's data.
fn update_segment_meta(
    json_path: &Path,
    segment_id: &str,
    source_kind: &str,
    date: &str,
    packet: &CanonicalPacket,
) -> Result<(), String> {
    let mut meta = if json_path.exists() {
        load_segment_meta(json_path)?
    } else {
        PacketBacklogSegmentMeta {
            segment_id: segment_id.to_string(),
            source_kind: source_kind.to_string(),
            date: date.to_string(),
            created_at: chrono::Utc::now().to_rfc3339(),
            time_start: packet.time_start.clone(),
            time_end: packet.time_end.clone(),
            source_paths: Vec::new(),
            packet_ids: Vec::new(),
            content_hashes: Vec::new(),
            source_refs: Vec::new(),
            byte_count: 0,
            estimated_tokens: 0,
            status: BacklogSegmentStatus::Pending,
        }
    };

    // Append packet data (avoid duplicates)
    if !meta.packet_ids.contains(&packet.packet_id) {
        meta.packet_ids.push(packet.packet_id.clone());
    }
    if !meta.content_hashes.contains(&packet.content_hash) {
        meta.content_hashes.push(packet.content_hash.clone());
    }
    for sp in &packet.source_paths {
        if !meta.source_paths.contains(sp) {
            meta.source_paths.push(sp.clone());
        }
    }
    for sr in &packet.source_refs {
        if !meta.source_refs.contains(sr) {
            meta.source_refs.push(sr.clone());
        }
    }
    meta.byte_count += packet.body.len() as u64;
    meta.estimated_tokens += packet.estimated_tokens;

    // Update time range
    if let Some(ref start) = packet.time_start {
        match &meta.time_start {
            None => meta.time_start = Some(start.clone()),
            Some(existing) if start < existing => meta.time_start = Some(start.clone()),
            _ => {}
        }
    }
    if let Some(ref end) = packet.time_end {
        match &meta.time_end {
            None => meta.time_end = Some(end.clone()),
            Some(existing) if end > existing => meta.time_end = Some(end.clone()),
            _ => {}
        }
    }

    save_segment_meta(json_path, &meta)
}

/// List all pending backlog segments across all source kinds and dates.
///
/// Returns segments sorted by date (oldest first) then segment_id (lowest first).
#[deprecated(note = "RP-4: backlog queue is deprecated; use direct Bronze reads instead")]
pub fn list_pending_backlog_segments(
    backlog_dir: &Path,
) -> Result<Vec<(std::path::PathBuf, PacketBacklogSegmentMeta)>, String> {
    let mut result = Vec::new();
    if !backlog_dir.exists() {
        return Ok(result);
    }

    for source_entry in
        std::fs::read_dir(backlog_dir).map_err(|e| format!("read backlog dir: {e}"))?
    {
        let source_entry = source_entry.map_err(|e| format!("read source entry: {e}"))?;
        if !source_entry.path().is_dir() {
            continue;
        }
        for date_entry in
            std::fs::read_dir(source_entry.path()).map_err(|e| format!("read date dir: {e}"))?
        {
            let date_entry = date_entry.map_err(|e| format!("read date entry: {e}"))?;
            if !date_entry.path().is_dir() {
                continue;
            }
            for seg_entry in std::fs::read_dir(date_entry.path())
                .map_err(|e| format!("read segment dir: {e}"))?
            {
                let seg_entry = seg_entry.map_err(|e| format!("read segment entry: {e}"))?;
                let path = seg_entry.path();
                if path.extension().map(|e| e == "json").unwrap_or(false) {
                    if let Ok(meta) = load_segment_meta(&path) {
                        if meta.status == BacklogSegmentStatus::Pending
                            || meta.status == BacklogSegmentStatus::Running
                            || meta.status == BacklogSegmentStatus::FailedWaitingRetry
                            || meta.status == BacklogSegmentStatus::NeedsFinalize
                        {
                            result.push((path, meta));
                        }
                    }
                }
            }
        }
    }

    // Sort by date (oldest first), then segment_id (lowest first)
    result.sort_by(|a, b| {
        a.1.date
            .cmp(&b.1.date)
            .then(a.1.segment_id.cmp(&b.1.segment_id))
    });

    Ok(result)
}

/// Split a large packet body by paragraphs to stay under the model input limit.
///
/// Returns Vec of (body, source_refs) pairs. Each chunk stays under
/// MODEL_INPUT_HARD_REJECT_TOKENS. If a single paragraph exceeds the
/// limit, it is split by lines. If a single line still exceeds
/// PACKET_HARD_REJECT_TOKENS, the packet is rejected.
pub fn split_large_packet(
    body: &str,
    source_refs: &[String],
) -> Result<Vec<(String, Vec<String>)>, String> {
    let body_tokens = estimate_tokens(body);
    if body_tokens <= MODEL_INPUT_HARD_REJECT_TOKENS {
        return Ok(vec![(body.to_string(), source_refs.to_vec())]);
    }

    // Split by paragraphs
    let paragraphs: Vec<&str> = body.split("\n\n").collect();
    let mut result = Vec::new();
    let mut current_chunk = String::new();

    for para in &paragraphs {
        let para_tokens = estimate_tokens(para);
        if para_tokens > PACKET_HARD_REJECT_TOKENS {
            // Try splitting by lines
            let lines: Vec<&str> = para.split('\n').collect();
            for line in &lines {
                let line_tokens = estimate_tokens(line);
                if line_tokens > PACKET_HARD_REJECT_TOKENS {
                    return Err(format!(
                        "single line exceeds hard reject: ~{line_tokens} tokens"
                    ));
                }
                let test = if current_chunk.is_empty() {
                    line.to_string()
                } else {
                    format!("{current_chunk}\n{line}")
                };
                if estimate_tokens(&test) > MODEL_INPUT_HARD_REJECT_TOKENS
                    && !current_chunk.is_empty()
                {
                    result.push((current_chunk.clone(), source_refs.to_vec()));
                    current_chunk = line.to_string();
                } else {
                    current_chunk = test;
                }
            }
        } else {
            let test = if current_chunk.is_empty() {
                para.to_string()
            } else {
                format!("{current_chunk}\n\n{para}")
            };
            if estimate_tokens(&test) > MODEL_INPUT_HARD_REJECT_TOKENS && !current_chunk.is_empty()
            {
                result.push((current_chunk.clone(), source_refs.to_vec()));
                current_chunk = para.to_string();
            } else {
                current_chunk = test;
            }
        }
    }

    if !current_chunk.is_empty() {
        result.push((current_chunk, source_refs.to_vec()));
    }

    Ok(result)
}

/// Compute a content hash for a text (first 16 hex chars of sha256).
pub fn content_hash(text: &str) -> String {
    use sha2::Digest;
    let mut hasher = sha2::Sha256::new();
    hasher.update(text.as_bytes());
    let result = hasher.finalize();
    hex::encode(result)[..16].to_string()
}

// --- Internal scanning helpers ---

fn scan_session_files(
    sessions_dir: &Path,
    packets: &mut Vec<CanonicalPacket>,
    cursor: &mut PacketCursor,
) -> Result<(), String> {
    let mut entries: Vec<_> = std::fs::read_dir(sessions_dir)
        .map_err(|e| format!("read sessions dir failed: {e}"))?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().map(|ext| ext == "md").unwrap_or(false))
        .collect();

    entries.sort_by_key(|e| e.file_name());

    let legacy_latest_path = cursor.latest_session_path.clone();
    let legacy_latest_offset = cursor.latest_session_byte_offset;
    let allow_legacy_backfill_skip =
        legacy_latest_path.is_some() && cursor.session_byte_offsets.is_empty();

    for entry in entries {
        let path = entry.path();
        let path_str = path.to_string_lossy().to_string();
        let last_offset = byte_offset_for_source_file(
            &mut cursor.session_byte_offsets,
            legacy_latest_path.as_deref(),
            legacy_latest_offset,
            allow_legacy_backfill_skip,
            &path,
            &path_str,
        )?;

        let file_len = std::fs::metadata(&path)
            .map_err(|e| format!("read session file metadata failed: {e}"))?
            .len();
        if last_offset >= file_len {
            cursor
                .session_byte_offsets
                .insert(path_str.clone(), file_len);
            cursor.latest_session_path = Some(path_str);
            cursor.latest_session_byte_offset = file_len;
            continue;
        }

        let content =
            std::fs::read_to_string(&path).map_err(|e| format!("read session file failed: {e}"))?;
        let offset = clamp_to_char_boundary(&content, last_offset);
        let new_content = &content[offset..];

        if new_content.is_empty() {
            continue;
        }

        let packet_id = format!(
            "session-{}-{}",
            path.file_stem().unwrap().to_string_lossy(),
            content_hash(new_content)
        );
        let tokens = estimate_tokens(new_content);

        if tokens > PACKET_HARD_REJECT_TOKENS {
            // Split large session content
            let refs = extract_source_refs(new_content);
            let chunks = split_large_packet(new_content, &refs)?;
            for (i, (body, src_refs)) in chunks.into_iter().enumerate() {
                let body_tokens = estimate_tokens(&body);
                packets.push(CanonicalPacket {
                    packet_id: format!("{packet_id}-part{i}"),
                    created_at: chrono::Utc::now().to_rfc3339(),
                    source_kind: "world-session".to_string(),
                    source_paths: vec![path_str.clone()],
                    source_refs: src_refs,
                    time_start: None,
                    time_end: None,
                    body,
                    content_hash: content_hash(new_content),
                    estimated_tokens: body_tokens,
                });
            }
        } else {
            packets.push(CanonicalPacket {
                packet_id,
                created_at: chrono::Utc::now().to_rfc3339(),
                source_kind: "world-session".to_string(),
                source_paths: vec![path_str.clone()],
                source_refs: extract_source_refs(new_content),
                time_start: None,
                time_end: None,
                body: new_content.to_string(),
                content_hash: content_hash(new_content),
                estimated_tokens: tokens,
            });
        }

        let content_len = content.len() as u64;
        cursor
            .session_byte_offsets
            .insert(path_str.clone(), content_len);
        cursor.latest_session_path = Some(path_str);
        cursor.latest_session_byte_offset = content_len;
    }

    Ok(())
}

fn scan_day_files(
    days_dir: &Path,
    packets: &mut Vec<CanonicalPacket>,
    cursor: &mut PacketCursor,
) -> Result<(), String> {
    let mut entries: Vec<_> = std::fs::read_dir(days_dir)
        .map_err(|e| format!("read days dir failed: {e}"))?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().map(|ext| ext == "md").unwrap_or(false))
        .collect();

    entries.sort_by_key(|e| e.file_name());

    let legacy_latest_path = cursor.latest_day_path.clone();
    let legacy_latest_offset = cursor.latest_day_byte_offset;
    let allow_legacy_backfill_skip =
        legacy_latest_path.is_some() && cursor.day_byte_offsets.is_empty();

    for entry in entries {
        let path = entry.path();
        let path_str = path.to_string_lossy().to_string();
        let last_offset = byte_offset_for_source_file(
            &mut cursor.day_byte_offsets,
            legacy_latest_path.as_deref(),
            legacy_latest_offset,
            allow_legacy_backfill_skip,
            &path,
            &path_str,
        )?;

        let file_len = std::fs::metadata(&path)
            .map_err(|e| format!("read day file metadata failed: {e}"))?
            .len();
        if last_offset >= file_len {
            cursor.day_byte_offsets.insert(path_str.clone(), file_len);
            cursor.latest_day_path = Some(path_str);
            cursor.latest_day_byte_offset = file_len;
            continue;
        }

        let content =
            std::fs::read_to_string(&path).map_err(|e| format!("read day file failed: {e}"))?;
        let offset = clamp_to_char_boundary(&content, last_offset);
        let new_content = &content[offset..];

        if new_content.is_empty() {
            continue;
        }

        let date = path.file_stem().unwrap().to_string_lossy().to_string();
        let packet_id = format!("day-{date}-{}", content_hash(new_content));
        let tokens = estimate_tokens(new_content);

        if tokens > PACKET_HARD_REJECT_TOKENS {
            let refs = extract_source_refs(new_content);
            let chunks = split_large_packet(new_content, &refs)?;
            for (i, (body, src_refs)) in chunks.into_iter().enumerate() {
                let body_tokens = estimate_tokens(&body);
                packets.push(CanonicalPacket {
                    packet_id: format!("{packet_id}-part{i}"),
                    created_at: chrono::Utc::now().to_rfc3339(),
                    source_kind: "world-day".to_string(),
                    source_paths: vec![path_str.clone()],
                    source_refs: src_refs,
                    time_start: Some(format!("{date}T00:00:00")),
                    time_end: Some(format!("{date}T23:59:59")),
                    body,
                    content_hash: content_hash(new_content),
                    estimated_tokens: body_tokens,
                });
            }
        } else {
            packets.push(CanonicalPacket {
                packet_id,
                created_at: chrono::Utc::now().to_rfc3339(),
                source_kind: "world-day".to_string(),
                source_paths: vec![path_str.clone()],
                source_refs: extract_source_refs(new_content),
                time_start: Some(format!("{date}T00:00:00")),
                time_end: Some(format!("{date}T23:59:59")),
                body: new_content.to_string(),
                content_hash: content_hash(new_content),
                estimated_tokens: tokens,
            });
        }

        let content_len = content.len() as u64;
        cursor
            .day_byte_offsets
            .insert(path_str.clone(), content_len);
        cursor.latest_day_path = Some(path_str);
        cursor.latest_day_byte_offset = content_len;
    }

    Ok(())
}

fn scan_trace_files(
    traces_dir: &Path,
    packets: &mut Vec<CanonicalPacket>,
    cursor: &mut PacketCursor,
) -> Result<(), String> {
    let mut entries: Vec<_> = std::fs::read_dir(traces_dir)
        .map_err(|e| format!("read traces dir failed: {e}"))?
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.path()
                .extension()
                .map(|ext| ext == "jsonl")
                .unwrap_or(false)
        })
        .collect();

    entries.sort_by_key(|e| e.file_name());

    for entry in entries {
        let path = entry.path();
        let path_str = path.to_string_lossy().to_string();
        let start_line = if cursor.latest_model_trace_path.as_deref() == Some(&path_str) {
            cursor.latest_model_trace_line
        } else {
            0
        };

        let file =
            std::fs::File::open(&path).map_err(|e| format!("open trace file failed: {e}"))?;
        let reader = std::io::BufReader::new(file);
        let lines: Vec<String> = reader
            .lines()
            .collect::<std::io::Result<_>>()
            .map_err(|e| format!("read trace lines failed: {e}"))?;

        let new_lines = &lines[start_line..];
        if new_lines.is_empty() {
            continue;
        }

        // Group lines into packets (one packet per 50 lines or per model run)
        let chunk_size = 50;
        for (i, chunk) in new_lines.chunks(chunk_size).enumerate() {
            let body = chunk.join("\n");
            let tokens = estimate_tokens(&body);
            if tokens > PACKET_HARD_REJECT_TOKENS {
                continue; // skip oversized trace chunks
            }
            let hash = content_hash(&body);
            let packet_id = format!(
                "trace-{}-{}-{}",
                path.file_stem().unwrap().to_string_lossy(),
                start_line + i * chunk_size,
                hash
            );
            packets.push(CanonicalPacket {
                packet_id,
                created_at: chrono::Utc::now().to_rfc3339(),
                source_kind: "model-trace".to_string(),
                source_paths: vec![path_str.clone()],
                source_refs: vec![],
                time_start: None,
                time_end: None,
                body,
                content_hash: hash,
                estimated_tokens: tokens,
            });
        }

        cursor.latest_model_trace_path = Some(path_str);
        cursor.latest_model_trace_line = lines.len();
    }

    Ok(())
}

fn scan_current_file(
    current_path: &Path,
    packets: &mut Vec<CanonicalPacket>,
    cursor: &mut PacketCursor,
) -> Result<(), String> {
    let content = std::fs::read_to_string(current_path)
        .map_err(|e| format!("read current.md failed: {e}"))?;

    let hash = content_hash(&content);
    if cursor.world_current_hash.as_deref() == Some(&hash) {
        return Ok(()); // no change
    }

    let tokens = estimate_tokens(&content);
    if tokens == 0 {
        return Ok(());
    }

    let packet_id = format!("current-{}", &hash);
    packets.push(CanonicalPacket {
        packet_id,
        created_at: chrono::Utc::now().to_rfc3339(),
        source_kind: "world-current".to_string(),
        source_paths: vec![current_path.to_string_lossy().to_string()],
        source_refs: extract_source_refs(&content),
        time_start: None,
        time_end: None,
        body: content,
        content_hash: hash.clone(),
        estimated_tokens: tokens,
    });

    cursor.world_current_hash = Some(hash);
    Ok(())
}

/// Extract `[frame_id:...]` and `[segment_id:...]` refs from text.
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

/// RP-5: Scan screen_memory.db for recent frames and produce bounded packets.
///
/// Reads frames since the last cursor position. Each packet contains
/// frame_id, segment_id, process, window_title, and bounded OCR text.
/// Source kind is `screen-memory`.
///
/// Range reads cap returned text by token budget. When more rows exist
/// than fit, continuation facts are included.
fn scan_screen_memory_refs(
    db_path: &Path,
    packets: &mut Vec<CanonicalPacket>,
    cursor: &mut PacketCursor,
) -> Result<(), String> {
    use cozmio_perception::storage::reader::ScreenMemoryReader;

    let reader = ScreenMemoryReader::new(db_path);

    // Read frames since last cursor position. Default: last 30 minutes.
    let now_ms = chrono::Utc::now().timestamp_millis();
    let from_ms = cursor
        .latest_screen_memory_time_end_ms
        .unwrap_or(now_ms - 30 * 60 * 1000);

    // Use frames_in_range (returns FrameFact with segment_id) not read_frames_in_range.
    let frames = reader
        .frames_in_range(from_ms, now_ms)
        .map_err(|e| format!("screen_memory frames_in_range: {e}"))?;

    if frames.is_empty() {
        return Ok(());
    }

    // Build bounded packet body. Cap at ~2000 tokens (≈7000 chars).
    let max_chars = 7000usize;
    let mut body = String::new();
    let mut frame_count = 0;
    let mut last_ts_ms = from_ms;
    let mut last_frame_id = String::new();
    let mut last_segment_id = String::new();
    let mut source_refs = Vec::new();

    for frame in &frames {
        use chrono::{Local, TimeZone};
        let time_str = Local
            .timestamp_opt(
                frame.timestamp_ms / 1000,
                ((frame.timestamp_ms % 1000) * 1_000_000) as u32,
            )
            .single()
            .map(|dt| dt.format("%H:%M:%S").to_string())
            .unwrap_or_default();

        // Read OCR text for this frame (bounded).
        let ocr_text = reader
            .ocr_hits_for_frame(&frame.frame_id)
            .ok()
            .map(|hits| {
                hits.iter()
                    .map(|h| h.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();

        let entry = format!(
            "[frame_id:{}] [segment_id:{}] {} (ocr_chars={})\n",
            frame.frame_id,
            frame.segment_id,
            time_str,
            ocr_text.len(),
        );

        let ocr_excerpt = bounded_ocr_excerpt(&ocr_text, 200);

        if body.len() + entry.len() + ocr_excerpt.len() > max_chars {
            // Budget exceeded — include continuation note and stop.
            body.push_str(&format!(
                "… ({} more frames in range, use screen_memory:range:{}:{} for full data)\n",
                frames.len() - frame_count,
                from_ms,
                now_ms,
            ));
            break;
        }

        body.push_str(&entry);
        if !ocr_excerpt.is_empty() {
            body.push_str(&ocr_excerpt);
        }
        body.push('\n');

        source_refs.push(format!("[frame_id:{}]", frame.frame_id));
        last_ts_ms = frame.timestamp_ms;
        last_frame_id = frame.frame_id.clone();
        last_segment_id = frame.segment_id.clone();
        frame_count += 1;
    }

    if frame_count == 0 {
        return Ok(());
    }

    let tokens = estimate_tokens(&body);
    let hash = content_hash(&body);
    // Dedup: skip if same hash as last scan.
    if cursor.latest_screen_memory_hash.as_deref() == Some(&hash) {
        return Ok(());
    }

    let packet_id = format!("sm-{}", &hash);
    let time_start = chrono::DateTime::from_timestamp_millis(from_ms)
        .map(|dt| dt.to_rfc3339())
        .unwrap_or_default();
    let time_end = chrono::DateTime::from_timestamp_millis(last_ts_ms)
        .map(|dt| dt.to_rfc3339())
        .unwrap_or_default();

    source_refs.dedup();

    packets.push(CanonicalPacket {
        packet_id,
        created_at: chrono::Utc::now().to_rfc3339(),
        source_kind: "screen-memory".to_string(),
        source_paths: vec![db_path.to_string_lossy().to_string()],
        source_refs,
        time_start: Some(time_start),
        time_end: Some(time_end),
        body,
        content_hash: hash.clone(),
        estimated_tokens: tokens,
    });

    // Update cursor
    cursor.latest_screen_memory_time_end_ms = Some(last_ts_ms);
    cursor.latest_screen_memory_frame_id = Some(last_frame_id);
    cursor.latest_screen_memory_segment_id = Some(last_segment_id);
    cursor.latest_screen_memory_hash = Some(hash);

    Ok(())
}

fn bounded_ocr_excerpt(ocr_text: &str, max_chars: usize) -> String {
    if ocr_text.chars().count() > max_chars {
        let truncated: String = ocr_text.chars().take(max_chars).collect();
        format!("{}…\n", truncated)
    } else if ocr_text.is_empty() {
        String::new()
    } else {
        format!("{}\n", ocr_text)
    }
}

#[cfg(test)]
#[allow(deprecated)] // RP-4: tests exercise deprecated CanonicalPacket/backlog functions
mod tests {
    use super::*;

    #[test]
    fn default_cursor_starts_empty() {
        let cursor = PacketCursor::default();
        assert!(cursor.world_current_hash.is_none());
        assert!(cursor.latest_day_path.is_none());
    }

    #[test]
    fn save_and_load_cursor_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let cursor_path = dir.path().join("cursor.json");
        let mut cursor = PacketCursor::default();
        cursor.world_current_hash = Some("abc123".to_string());
        cursor.latest_session_byte_offset = 100;
        cursor
            .day_byte_offsets
            .insert("world/days/2026-06-01.md".to_string(), 42);
        save_cursor(&cursor_path, &cursor).unwrap();
        let loaded = load_cursor(&cursor_path);
        assert_eq!(loaded.world_current_hash, Some("abc123".to_string()));
        assert_eq!(loaded.latest_session_byte_offset, 100);
        assert_eq!(
            loaded
                .day_byte_offsets
                .get("world/days/2026-06-01.md")
                .copied(),
            Some(42)
        );
    }

    #[test]
    fn content_hash_is_deterministic() {
        let hash1 = content_hash("test content");
        let hash2 = content_hash("test content");
        assert_eq!(hash1, hash2);
        assert_eq!(hash1.len(), 16);
    }

    #[test]
    fn content_hash_differs_for_different_text() {
        let hash1 = content_hash("content A");
        let hash2 = content_hash("content B");
        assert_ne!(hash1, hash2);
    }

    #[test]
    fn extract_source_refs_finds_frame_and_segment() {
        let text = "Some text [frame_id:ABC12345] and [segment_id:XYZ98765]";
        let refs = extract_source_refs(text);
        assert_eq!(refs.len(), 2);
        assert!(refs.contains(&"[frame_id:ABC12345]".to_string()));
        assert!(refs.contains(&"[segment_id:XYZ98765]".to_string()));
    }

    #[test]
    fn extract_source_refs_deduplicates() {
        let text = "[frame_id:ABC12345] text [frame_id:ABC12345]";
        let refs = extract_source_refs(text);
        assert_eq!(refs.len(), 1);
    }

    #[test]
    fn split_large_packet_small_input_unchanged() {
        let body = "small content";
        let refs = vec!["[frame_id:ABC]".to_string()];
        let result = split_large_packet(body, &refs).unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].0, body);
    }

    #[test]
    fn append_and_read_buffer_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let buffers_dir = dir.path().join("buffers");
        std::fs::create_dir_all(&buffers_dir).unwrap();

        let packet = CanonicalPacket {
            packet_id: "test-001".to_string(),
            created_at: "2026-06-01T00:00:00Z".to_string(),
            source_kind: "world-session".to_string(),
            source_paths: vec!["test.md".to_string()],
            source_refs: vec![],
            time_start: None,
            time_end: None,
            body: "# Test\nSome content\n".to_string(),
            content_hash: "abc123".to_string(),
            estimated_tokens: 5,
        };

        let triggered = append_to_buffer(&buffers_dir, &packet).unwrap();
        assert!(!triggered); // small buffer, no trigger

        let content = read_buffer(&buffers_dir, "world-session").unwrap().unwrap();
        assert!(content.contains("test-001"));
        assert!(content.contains("# Test"));
    }

    #[test]
    fn clear_buffer_removes_content() {
        let dir = tempfile::tempdir().unwrap();
        let buffers_dir = dir.path().join("buffers");
        std::fs::create_dir_all(&buffers_dir).unwrap();

        let buffer_path = buffers_dir.join("test.md");
        std::fs::write(&buffer_path, "content").unwrap();
        clear_buffer(&buffers_dir, "test").unwrap();
        let content = std::fs::read_to_string(&buffer_path).unwrap();
        assert!(content.is_empty());
    }

    #[test]
    fn screen_memory_ocr_excerpt_truncates_multibyte_text_on_char_boundary() {
        let ocr_text = "已".repeat(201);
        let ocr_excerpt = bounded_ocr_excerpt(&ocr_text, 200);

        assert!(ocr_excerpt.ends_with("…\n"));
        assert_eq!(ocr_excerpt.chars().count(), 202);
    }

    #[test]
    fn scan_bronze_sources_returns_empty_on_missing_dirs() {
        let dir = tempfile::tempdir().unwrap();
        let cursor = PacketCursor::default();
        let (packets, _) = scan_bronze_sources(dir.path(), &cursor).unwrap();
        assert!(packets.is_empty());
    }

    #[test]
    fn scan_current_file_detects_changes() {
        let dir = tempfile::tempdir().unwrap();
        let world_dir = dir.path().join("state").join("world");
        std::fs::create_dir_all(&world_dir).unwrap();
        std::fs::write(world_dir.join("current.md"), "# Current\nContent\n").unwrap();

        let mut cursor = PacketCursor::default();
        let mut packets = Vec::new();
        scan_current_file(&world_dir.join("current.md"), &mut packets, &mut cursor).unwrap();
        assert_eq!(packets.len(), 1);
        assert!(cursor.world_current_hash.is_some());

        // Second scan with same content should not produce a packet
        let mut packets2 = Vec::new();
        scan_current_file(&world_dir.join("current.md"), &mut packets2, &mut cursor).unwrap();
        assert_eq!(packets2.len(), 0);
    }

    #[test]
    fn scan_day_files_migrates_legacy_cursor_without_replaying_old_days() {
        let dir = tempfile::tempdir().unwrap();
        let days_dir = dir.path().join("state").join("world").join("days");
        std::fs::create_dir_all(&days_dir).unwrap();

        let old_path = days_dir.join("2026-06-08.md");
        let latest_path = days_dir.join("2026-06-09.md");
        std::fs::write(&old_path, "old day already handled\n").unwrap();
        std::fs::write(&latest_path, "latest day already handled\n").unwrap();

        let mut cursor = PacketCursor {
            latest_day_path: Some(latest_path.to_string_lossy().to_string()),
            latest_day_byte_offset: "latest day already handled\n".len() as u64,
            ..PacketCursor::default()
        };
        let mut packets = Vec::new();

        scan_day_files(&days_dir, &mut packets, &mut cursor).unwrap();

        assert!(packets.is_empty());
        assert_eq!(
            cursor
                .day_byte_offsets
                .get(&old_path.to_string_lossy().to_string())
                .copied(),
            Some("old day already handled\n".len() as u64)
        );
        assert_eq!(
            cursor
                .day_byte_offsets
                .get(&latest_path.to_string_lossy().to_string())
                .copied(),
            Some("latest day already handled\n".len() as u64)
        );
    }

    #[test]
    fn scan_day_files_uses_per_file_offsets_for_appends() {
        let dir = tempfile::tempdir().unwrap();
        let days_dir = dir.path().join("state").join("world").join("days");
        std::fs::create_dir_all(&days_dir).unwrap();

        let day_path = days_dir.join("2026-06-09.md");
        std::fs::write(&day_path, "already handled\n").unwrap();

        let mut cursor = PacketCursor::default();
        cursor.day_byte_offsets.insert(
            day_path.to_string_lossy().to_string(),
            "already handled\n".len() as u64,
        );
        std::fs::write(&day_path, "already handled\nnew material\n").unwrap();

        let mut packets = Vec::new();
        scan_day_files(&days_dir, &mut packets, &mut cursor).unwrap();

        assert_eq!(packets.len(), 1);
        assert_eq!(packets[0].body, "new material\n");

        let mut packets2 = Vec::new();
        scan_day_files(&days_dir, &mut packets2, &mut cursor).unwrap();
        assert!(packets2.is_empty());
    }

    #[test]
    fn scan_day_files_processes_new_older_file_after_cursor_migration() {
        let dir = tempfile::tempdir().unwrap();
        let days_dir = dir.path().join("state").join("world").join("days");
        std::fs::create_dir_all(&days_dir).unwrap();

        let migrated_path = days_dir.join("2026-06-09.md");
        let new_older_path = days_dir.join("2026-06-08.md");
        std::fs::write(&migrated_path, "already migrated\n").unwrap();
        std::fs::write(&new_older_path, "late backfill should be read\n").unwrap();

        let mut cursor = PacketCursor {
            latest_day_path: Some(migrated_path.to_string_lossy().to_string()),
            latest_day_byte_offset: "already migrated\n".len() as u64,
            ..PacketCursor::default()
        };
        cursor.day_byte_offsets.insert(
            migrated_path.to_string_lossy().to_string(),
            "already migrated\n".len() as u64,
        );

        let mut packets = Vec::new();
        scan_day_files(&days_dir, &mut packets, &mut cursor).unwrap();

        assert_eq!(packets.len(), 1);
        assert_eq!(packets[0].body, "late backfill should be read\n");
    }

    #[test]
    fn backlog_segment_status_display() {
        assert_eq!(BacklogSegmentStatus::Pending.to_string(), "pending");
        assert_eq!(BacklogSegmentStatus::Running.to_string(), "running");
        assert_eq!(BacklogSegmentStatus::Consumed.to_string(), "consumed");
        assert_eq!(
            BacklogSegmentStatus::FailedWaitingRetry.to_string(),
            "failed_waiting_retry"
        );
        assert_eq!(
            BacklogSegmentStatus::NeedsFinalize.to_string(),
            "needs_finalize"
        );
        assert_eq!(BacklogSegmentStatus::Archived.to_string(), "archived");
    }

    #[test]
    fn append_to_backlog_creates_segment() {
        let dir = tempfile::tempdir().unwrap();
        let backlog_dir = dir.path().join("backlog");

        let packet = CanonicalPacket {
            packet_id: "test-001".to_string(),
            created_at: "2026-06-02T10:00:00Z".to_string(),
            source_kind: "world-session".to_string(),
            source_paths: vec!["test.md".to_string()],
            source_refs: vec![],
            time_start: None,
            time_end: None,
            body: "# Test\nSome content\n".to_string(),
            content_hash: "abc123".to_string(),
            estimated_tokens: 5,
        };

        let result = append_to_backlog_segment(&backlog_dir, &packet).unwrap();
        assert!(result.is_new_segment);
        assert_eq!(result.segment_id, "000001");
        assert!(result.segment_md_path.exists());
        assert!(result.segment_json_path.exists());

        // Verify metadata
        let meta = load_segment_meta(&result.segment_json_path).unwrap();
        assert_eq!(meta.source_kind, "world-session");
        assert_eq!(meta.date, "2026-06-02");
        assert_eq!(meta.status, BacklogSegmentStatus::Pending);
        assert_eq!(meta.packet_ids.len(), 1);
        assert_eq!(meta.estimated_tokens, 5);
    }

    #[test]
    fn append_to_backlog_same_date_appends_to_existing() {
        let dir = tempfile::tempdir().unwrap();
        let backlog_dir = dir.path().join("backlog");

        let packet1 = CanonicalPacket {
            packet_id: "test-001".to_string(),
            created_at: "2026-06-02T10:00:00Z".to_string(),
            source_kind: "world-session".to_string(),
            source_paths: vec!["test.md".to_string()],
            source_refs: vec![],
            time_start: None,
            time_end: None,
            body: "Content 1\n".to_string(),
            content_hash: "hash1".to_string(),
            estimated_tokens: 5,
        };

        let packet2 = CanonicalPacket {
            packet_id: "test-002".to_string(),
            created_at: "2026-06-02T11:00:00Z".to_string(),
            source_kind: "world-session".to_string(),
            source_paths: vec!["test.md".to_string()],
            source_refs: vec![],
            time_start: None,
            time_end: None,
            body: "Content 2\n".to_string(),
            content_hash: "hash2".to_string(),
            estimated_tokens: 5,
        };

        let r1 = append_to_backlog_segment(&backlog_dir, &packet1).unwrap();
        assert!(r1.is_new_segment);

        let r2 = append_to_backlog_segment(&backlog_dir, &packet2).unwrap();
        assert!(!r2.is_new_segment);
        assert_eq!(r1.segment_id, r2.segment_id);

        // Verify metadata has both packets
        let meta = load_segment_meta(&r2.segment_json_path).unwrap();
        assert_eq!(meta.packet_ids.len(), 2);
        assert_eq!(meta.estimated_tokens, 10);
    }

    #[test]
    fn append_to_backlog_different_dates_creates_new_segment() {
        let dir = tempfile::tempdir().unwrap();
        let backlog_dir = dir.path().join("backlog");

        let packet1 = CanonicalPacket {
            packet_id: "test-001".to_string(),
            created_at: "2026-06-01T10:00:00Z".to_string(),
            source_kind: "world-session".to_string(),
            source_paths: vec![],
            source_refs: vec![],
            time_start: None,
            time_end: None,
            body: "Day 1\n".to_string(),
            content_hash: "hash1".to_string(),
            estimated_tokens: 5,
        };

        let packet2 = CanonicalPacket {
            packet_id: "test-002".to_string(),
            created_at: "2026-06-02T10:00:00Z".to_string(),
            source_kind: "world-session".to_string(),
            source_paths: vec![],
            source_refs: vec![],
            time_start: None,
            time_end: None,
            body: "Day 2\n".to_string(),
            content_hash: "hash2".to_string(),
            estimated_tokens: 5,
        };

        let r1 = append_to_backlog_segment(&backlog_dir, &packet1).unwrap();
        let r2 = append_to_backlog_segment(&backlog_dir, &packet2).unwrap();

        // Different dates → different segments
        assert_ne!(r1.segment_id, r2.segment_id);
        assert!(r2.is_new_segment);
    }

    #[test]
    fn append_to_backlog_dedup_same_hash() {
        let dir = tempfile::tempdir().unwrap();
        let backlog_dir = dir.path().join("backlog");

        let packet = CanonicalPacket {
            packet_id: "test-001".to_string(),
            created_at: "2026-06-02T10:00:00Z".to_string(),
            source_kind: "world-session".to_string(),
            source_paths: vec![],
            source_refs: vec![],
            time_start: None,
            time_end: None,
            body: "Same content\n".to_string(),
            content_hash: "samehash".to_string(),
            estimated_tokens: 5,
        };

        let r1 = append_to_backlog_segment(&backlog_dir, &packet).unwrap();
        let r2 = append_to_backlog_segment(&backlog_dir, &packet).unwrap();

        // Same hash → dedup, no duplicate append
        assert!(!r2.is_new_segment);
        let meta = load_segment_meta(&r2.segment_json_path).unwrap();
        assert_eq!(meta.packet_ids.len(), 1);
    }

    #[test]
    fn list_pending_backlog_segments_sorted() {
        let dir = tempfile::tempdir().unwrap();
        let backlog_dir = dir.path().join("backlog");

        // Add packets in reverse date order
        for i in 0..3 {
            let packet = CanonicalPacket {
                packet_id: format!("test-{:03}", i),
                created_at: format!("2026-06-{:02}T10:00:00Z", 3 - i),
                source_kind: "world-session".to_string(),
                source_paths: vec![],
                source_refs: vec![],
                time_start: None,
                time_end: None,
                body: format!("Content {}\n", i),
                content_hash: format!("hash{}", i),
                estimated_tokens: 5,
            };
            append_to_backlog_segment(&backlog_dir, &packet).unwrap();
        }

        let pending = list_pending_backlog_segments(&backlog_dir).unwrap();
        assert_eq!(pending.len(), 3);
        // Should be sorted by date (oldest first)
        assert_eq!(pending[0].1.date, "2026-06-01");
        assert_eq!(pending[1].1.date, "2026-06-02");
        assert_eq!(pending[2].1.date, "2026-06-03");
    }

    #[test]
    fn next_segment_id_increments() {
        let dir = tempfile::tempdir().unwrap();
        let seg_dir = dir.path().join("segments");
        std::fs::create_dir_all(&seg_dir).unwrap();

        assert_eq!(next_segment_id(&seg_dir).unwrap(), "000001");

        // Create some segment files
        std::fs::write(seg_dir.join("000001.json"), "{}").unwrap();
        assert_eq!(next_segment_id(&seg_dir).unwrap(), "000002");

        std::fs::write(seg_dir.join("000005.json"), "{}").unwrap();
        assert_eq!(next_segment_id(&seg_dir).unwrap(), "000006");
    }
}
