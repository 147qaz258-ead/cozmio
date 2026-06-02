//! Canonical packet buffers from Bronze sources.
//!
//! Scans world sessions, day files, model traces, and current.md
//! to produce canonical packets. Packets are appended to buffer files
//! and trigger digestion when reaching the token threshold.
//!
//! Anchor: `docs/superpowers/plans/2026-06-01-stage1-11-world-digestion-pipeline-plan.md` RP-2

use std::io::BufRead;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::budget::{
    estimate_tokens, MODEL_INPUT_HARD_REJECT_TOKENS, PACKET_HARD_REJECT_TOKENS,
    TOKEN_CHARS_DIVISOR,
    PACKET_TRIGGER_TOKENS,
};

/// A canonical packet extracted from a Bronze source.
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
pub struct PacketCursor {
    pub world_current_hash: Option<String>,
    pub latest_day_path: Option<String>,
    pub latest_day_byte_offset: u64,
    pub latest_session_path: Option<String>,
    pub latest_session_byte_offset: u64,
    pub latest_model_trace_path: Option<String>,
    pub latest_model_trace_line: usize,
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
    std::fs::write(&tmp_path, &json)
        .map_err(|e| format!("write cursor tmp failed: {e}"))?;
    std::fs::rename(&tmp_path, cursor_path)
        .map_err(|e| format!("rename cursor failed: {e}"))?;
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

    // 1. Scan world sessions
    let sessions_dir = data_dir.join("world").join("sessions");
    if sessions_dir.exists() {
        scan_session_files(&sessions_dir, &mut packets, &mut new_cursor)?;
    }

    // 2. Scan world days
    let days_dir = data_dir.join("world").join("days");
    if days_dir.exists() {
        scan_day_files(&days_dir, &mut packets, &mut new_cursor)?;
    }

    // 3. Scan model traces
    let traces_dir = data_dir.join("traces").join("model_runs");
    if traces_dir.exists() {
        scan_trace_files(&traces_dir, &mut packets, &mut new_cursor)?;
    }

    // 4. Scan current.md
    let current_path = data_dir.join("world").join("current.md");
    if current_path.exists() {
        scan_current_file(&current_path, &mut packets, &mut new_cursor)?;
    }

    Ok((packets, new_cursor))
}

/// Append a packet to its source-kind buffer file.
///
/// Skips duplicate content (same content_hash already in buffer).
/// Returns Ok(true) if the buffer now exceeds the trigger threshold.
pub fn append_to_buffer(
    buffers_dir: &Path,
    packet: &CanonicalPacket,
) -> Result<bool, String> {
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
    let content = std::fs::read_to_string(&buffer_path)
        .map_err(|e| format!("read buffer failed: {e}"))?;
    Ok(Some(content))
}

/// Clear a buffer file after successful digestion.
pub fn clear_buffer(buffers_dir: &Path, source_kind: &str) -> Result<(), String> {
    let buffer_path = buffers_dir.join(format!("{}.md", source_kind));
    if buffer_path.exists() {
        std::fs::write(&buffer_path, "")
            .map_err(|e| format!("clear buffer failed: {e}"))?;
    }
    Ok(())
}

/// Split a large packet body by paragraphs to stay under the model input limit.
///
/// Returns Vec of (body, source_refs) pairs. Each chunk stays under
/// MODEL_INPUT_HARD_REJECT_TOKENS. If a single paragraph exceeds the
/// limit, it is split by lines. If a single line still exceeds
/// PACKET_HARD_REJECT_TOKENS, the packet is rejected.
pub fn split_large_packet(body: &str, source_refs: &[String]) -> Result<Vec<(String, Vec<String>)>, String> {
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
                if estimate_tokens(&test) > MODEL_INPUT_HARD_REJECT_TOKENS && !current_chunk.is_empty() {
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
            if estimate_tokens(&test) > MODEL_INPUT_HARD_REJECT_TOKENS && !current_chunk.is_empty() {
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
        .filter(|e| {
            e.path()
                .extension()
                .map(|ext| ext == "md")
                .unwrap_or(false)
        })
        .collect();

    entries.sort_by_key(|e| e.file_name());

    for entry in entries {
        let path = entry.path();
        let path_str = path.to_string_lossy().to_string();
        let last_offset = if cursor.latest_session_path.as_deref() == Some(&path_str) {
            cursor.latest_session_byte_offset
        } else {
            0
        };

        let content = std::fs::read_to_string(&path)
            .map_err(|e| format!("read session file failed: {e}"))?;
        let new_content = &content[last_offset as usize..];

        if new_content.is_empty() {
            continue;
        }

        let packet_id = format!("session-{}-{}", path.file_stem().unwrap().to_string_lossy(), content_hash(new_content));
        let tokens = estimate_tokens(new_content);

        if tokens > PACKET_HARD_REJECT_TOKENS {
            // Split large session content
            let refs = extract_source_refs(new_content);
            let chunks = split_large_packet(new_content, &refs)?;
            for (i, (body, src_refs)) in chunks.into_iter().enumerate() {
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
                    estimated_tokens: estimate_tokens(new_content),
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

        cursor.latest_session_path = Some(path_str);
        cursor.latest_session_byte_offset = content.len() as u64;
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
        .filter(|e| {
            e.path()
                .extension()
                .map(|ext| ext == "md")
                .unwrap_or(false)
        })
        .collect();

    entries.sort_by_key(|e| e.file_name());

    for entry in entries {
        let path = entry.path();
        let path_str = path.to_string_lossy().to_string();
        let last_offset = if cursor.latest_day_path.as_deref() == Some(&path_str) {
            cursor.latest_day_byte_offset
        } else {
            0
        };

        let content = std::fs::read_to_string(&path)
            .map_err(|e| format!("read day file failed: {e}"))?;
        let new_content = &content[last_offset as usize..];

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
                    estimated_tokens: estimate_tokens(new_content),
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

        cursor.latest_day_path = Some(path_str);
        cursor.latest_day_byte_offset = content.len() as u64;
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

        let file = std::fs::File::open(&path)
            .map_err(|e| format!("open trace file failed: {e}"))?;
        let reader = std::io::BufReader::new(file);
        let lines: Vec<String> = reader.lines().collect::<std::io::Result<_>>()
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

#[cfg(test)]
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
        save_cursor(&cursor_path, &cursor).unwrap();
        let loaded = load_cursor(&cursor_path);
        assert_eq!(loaded.world_current_hash, Some("abc123".to_string()));
        assert_eq!(loaded.latest_session_byte_offset, 100);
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
    fn scan_bronze_sources_returns_empty_on_missing_dirs() {
        let dir = tempfile::tempdir().unwrap();
        let cursor = PacketCursor::default();
        let (packets, _) = scan_bronze_sources(dir.path(), &cursor).unwrap();
        assert!(packets.is_empty());
    }

    #[test]
    fn scan_current_file_detects_changes() {
        let dir = tempfile::tempdir().unwrap();
        let world_dir = dir.path().join("world");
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
}
