use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;

use super::types::{AudioChunkMeta, PebbleEvent, PebbleSyncResult};

/// Parse a JSONL file into a vector of PebbleEvent.
pub fn parse_events_jsonl(path: &Path) -> Result<Vec<PebbleEvent>, String> {
    let file = fs::File::open(path).map_err(|e| format!("open failed: {}", e))?;
    let reader = BufReader::new(file);
    let mut events = Vec::new();

    for (line_no, line_result) in reader.lines().enumerate() {
        let line = line_result.map_err(|e| format!("read line {} failed: {}", line_no, e))?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let event: PebbleEvent = serde_json::from_str(trimmed)
            .map_err(|e| format!("parse line {} failed: {}", line_no, e))?;
        events.push(event);
    }

    Ok(events)
}

/// Compute SHA-256 hash of a file's content (hex string, first 16 chars).
pub fn file_content_hash(path: &Path) -> Result<String, String> {
    let content = fs::read(path).map_err(|e| format!("read for hash: {}", e))?;
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(&content);
    let hash = format!("{:x}", hasher.finalize());
    Ok(hash[..16].to_string())
}

/// Import a Pebble session JSONL file into the canonical storage.
pub fn import_session(data_dir: &Path, source_path: &Path) -> Result<PebbleSyncResult, String> {
    let events = parse_events_jsonl(source_path)?;
    import_events(data_dir, events)
}

/// Import parsed Pebble events into canonical storage.
pub fn import_events(
    data_dir: &Path,
    events: Vec<PebbleEvent>,
) -> Result<PebbleSyncResult, String> {
    if events.is_empty() {
        return Err("no events to import".to_string());
    }

    // Extract device_id and session_id from first event
    let device_id = events
        .iter()
        .find_map(|e| e.device_id.clone())
        .unwrap_or_else(|| "unknown-device".to_string());
    let session_id = events
        .iter()
        .find_map(|e| e.session_id.clone())
        .unwrap_or_else(|| "unknown-session".to_string());

    import_events_for_session(data_dir, &device_id, &session_id, events)
}

/// Import parsed Pebble events and bind them to a known device/session.
pub fn import_events_for_session(
    data_dir: &Path,
    device_id: &str,
    session_id: &str,
    events: Vec<PebbleEvent>,
) -> Result<PebbleSyncResult, String> {
    if events.is_empty() {
        return Err("no events to import".to_string());
    }

    let device_id = super::paths::validate_storage_segment("device_id", device_id)?;
    let session_id = super::paths::validate_storage_segment("session_id", session_id)?;
    let mut bound_events = Vec::with_capacity(events.len());

    for mut event in events {
        if let Some(actual) = event.device_id.as_deref() {
            let actual = super::paths::validate_storage_segment("event device_id", actual)?;
            if actual != device_id {
                return Err(format!(
                    "event device_id mismatch: expected {}, got {}",
                    device_id, actual
                ));
            }
        } else {
            event.device_id = Some(device_id.clone());
        }

        if let Some(actual) = event.session_id.as_deref() {
            let actual = super::paths::validate_storage_segment("event session_id", actual)?;
            if actual != session_id {
                return Err(format!(
                    "event session_id mismatch: expected {}, got {}",
                    session_id, actual
                ));
            }
        } else {
            event.session_id = Some(session_id.clone());
        }

        bound_events.push(event);
    }

    write_events(data_dir, bound_events, &device_id, &session_id)
}

fn write_events(
    data_dir: &Path,
    events: Vec<PebbleEvent>,
    device_id: &str,
    session_id: &str,
) -> Result<PebbleSyncResult, String> {
    let device_id = super::paths::validate_storage_segment("device_id", device_id)?;
    let session_id = super::paths::validate_storage_segment("session_id", session_id)?;

    let sess_dir = super::paths::session_dir(data_dir, &device_id, &session_id);
    fs::create_dir_all(&sess_dir).map_err(|e| format!("create session dir: {}", e))?;

    // Write canonical events.jsonl
    let dest_events = super::paths::events_jsonl_path(data_dir, &device_id, &session_id);
    {
        let mut file =
            fs::File::create(&dest_events).map_err(|e| format!("create events.jsonl: {}", e))?;
        for event in &events {
            let line =
                serde_json::to_string(event).map_err(|e| format!("serialize event: {}", e))?;
            writeln!(file, "{}", line).map_err(|e| format!("write event: {}", e))?;
        }
    }

    // Compute hash of the written file
    let source_hash = file_content_hash(&dest_events)?;

    // Generate timeline.md
    let timeline_path = super::paths::timeline_md_path(data_dir, &device_id, &session_id);
    generate_timeline_md(&timeline_path, &events, &device_id, &session_id)?;

    Ok(PebbleSyncResult {
        device_id,
        session_id,
        events_count: events.len(),
        audio_chunk_count: 0,
        audio_bytes_total: 0,
        audio_manifest_path: None,
        audio_status: "not_available".to_string(),
        timeline_path: timeline_path.to_string_lossy().to_string(),
        events_jsonl_path: dest_events.to_string_lossy().to_string(),
        source_hash,
    })
}

/// Generate a human-readable timeline.md from events.
fn generate_timeline_md(
    path: &Path,
    events: &[PebbleEvent],
    device_id: &str,
    session_id: &str,
) -> Result<(), String> {
    let mut md = String::new();

    md.push_str(&format!("# Pebble Session Timeline\n\n"));
    md.push_str(&format!("- **Device**: `{}`\n", device_id));
    md.push_str(&format!("- **Session**: `{}`\n", session_id));
    md.push_str(&format!("- **Events**: {}\n\n", events.len()));

    md.push_str("## Events\n\n");
    md.push_str("| Time (ms) | Event | Details |\n");
    md.push_str("|---:|---|---|\n");

    for event in events {
        let ts = event.ts_ms.unwrap_or(0);
        let event_type = event.event_type.as_deref().unwrap_or("unknown");

        let details = match event_type {
            "audio_level" => {
                format!(
                    "frame={}, peak={}, rms={:.1}",
                    event.frame.unwrap_or(0),
                    event.peak.unwrap_or(0),
                    event.rms.unwrap_or(0.0)
                )
            }
            "battery_status" => {
                format!(
                    "vbat={:.2}V, {}%, charging={}, full={}",
                    event.vbat.unwrap_or(0.0),
                    event.percent_bucket.unwrap_or(0),
                    event.charging.unwrap_or(false),
                    event.full.unwrap_or(false)
                )
            }
            "hid_action_sent" => {
                format!("action={}", event.action.as_deref().unwrap_or("?"))
            }
            _ => String::new(),
        };

        md.push_str(&format!("| {} | `{}` | {} |\n", ts, event_type, details));
    }

    // Summary section
    md.push_str("\n## Summary\n\n");

    let mark_count = events
        .iter()
        .filter(|e| e.event_type.as_deref() == Some("mark_pressed"))
        .count();
    let privacy_off = events
        .iter()
        .filter(|e| e.event_type.as_deref() == Some("privacy_audio_disabled"))
        .count();
    let privacy_on = events
        .iter()
        .filter(|e| e.event_type.as_deref() == Some("privacy_audio_enabled"))
        .count();
    let battery_events: Vec<_> = events
        .iter()
        .filter(|e| e.event_type.as_deref() == Some("battery_status"))
        .collect();
    let audio_events = events
        .iter()
        .filter(|e| e.event_type.as_deref() == Some("audio_level"))
        .count();

    md.push_str(&format!("- Marks: {}\n", mark_count));
    md.push_str(&format!(
        "- Privacy toggles: {} off, {} on\n",
        privacy_off, privacy_on
    ));
    md.push_str(&format!("- Audio samples: {}\n", audio_events));

    if let Some(last_battery) = battery_events.last() {
        md.push_str(&format!(
            "- Last battery: {:.2}V, {}%\n",
            last_battery.vbat.unwrap_or(0.0),
            last_battery.percent_bucket.unwrap_or(0)
        ));
    }

    fs::write(path, md).map_err(|e| format!("write timeline.md: {}", e))?;
    Ok(())
}

/// Parse an audio_manifest.jsonl file into a vector of AudioChunkMeta.
pub fn parse_audio_manifest(path: &Path) -> Result<Vec<AudioChunkMeta>, String> {
    let file = fs::File::open(path).map_err(|e| format!("open manifest: {}", e))?;
    let reader = BufReader::new(file);
    parse_audio_manifest_lines(reader)
}

/// Parse JSONL audio manifest content into a vector of AudioChunkMeta.
pub fn parse_audio_manifest_text(body: &str) -> Result<Vec<AudioChunkMeta>, String> {
    parse_audio_manifest_lines(BufReader::new(body.as_bytes()))
}

fn parse_audio_manifest_lines<R: BufRead>(reader: R) -> Result<Vec<AudioChunkMeta>, String> {
    let mut chunks = Vec::new();

    for (line_no, line_result) in reader.lines().enumerate() {
        let line = line_result.map_err(|e| format!("read manifest line {}: {}", line_no, e))?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let meta: AudioChunkMeta = serde_json::from_str(trimmed)
            .map_err(|e| format!("parse manifest line {}: {}", line_no, e))?;
        chunks.push(meta);
    }

    Ok(chunks)
}

/// Import audio files from a device SD card dump into canonical storage.
///
/// The `audio_source_dir` should contain chunk_XXXX.raw files and an
/// audio_manifest.jsonl. All files are copied to the canonical audio
/// directory under the session.
pub fn import_audio(
    data_dir: &Path,
    device_id: &str,
    session_id: &str,
    audio_source_dir: &Path,
) -> Result<usize, String> {
    let device_id = super::paths::validate_storage_segment("device_id", device_id)?;
    let session_id = super::paths::validate_storage_segment("session_id", session_id)?;

    if !audio_source_dir.is_dir() {
        return Err(format!(
            "audio source dir not found: {}",
            audio_source_dir.display()
        ));
    }

    let dest_dir = super::paths::audio_dir(data_dir, &device_id, &session_id);
    fs::create_dir_all(&dest_dir).map_err(|e| format!("create audio dir: {}", e))?;

    let src_manifest = audio_source_dir.join("audio_manifest.jsonl");
    if !src_manifest.exists() {
        return Err("audio_manifest.jsonl not found in source directory".to_string());
    }

    let chunks = parse_audio_manifest(&src_manifest)?;

    let mut copied = 0;
    for chunk in &chunks {
        let expected_file = format!("chunk_{:04}.raw", chunk.chunk_id);
        if chunk.file != expected_file {
            return Err(format!(
                "manifest chunk {} file mismatch: expected {}, got {}",
                chunk.chunk_id, expected_file, chunk.file
            ));
        }

        let src_file = audio_source_dir.join(&chunk.file);
        if !src_file.exists() {
            return Err(format!("audio chunk not found: {}", src_file.display()));
        }

        let dest_file =
            super::paths::audio_chunk_path(data_dir, &device_id, &session_id, chunk.chunk_id);
        fs::copy(&src_file, &dest_file).map_err(|e| format!("copy chunk {}: {}", chunk.file, e))?;
        copied += 1;
    }

    let dest_manifest = super::paths::audio_manifest_path(data_dir, &device_id, &session_id);
    fs::copy(&src_manifest, &dest_manifest).map_err(|e| format!("copy manifest: {}", e))?;

    Ok(copied)
}

/// Import audio manifest and chunk bytes fetched directly from a Pebble HTTP endpoint.
pub fn import_audio_from_device(
    data_dir: &Path,
    device_id: &str,
    session_id: &str,
    chunks: &[AudioChunkMeta],
    chunk_payloads: Vec<(String, Vec<u8>)>,
) -> Result<(usize, u64, String), String> {
    let device_id = super::paths::validate_storage_segment("device_id", device_id)?;
    let session_id = super::paths::validate_storage_segment("session_id", session_id)?;

    if chunks.is_empty() {
        return Err("audio manifest is empty".to_string());
    }

    let mut payloads = BTreeMap::new();
    for (file_name, bytes) in chunk_payloads {
        let file_name = validate_audio_chunk_file(&file_name)?;
        payloads.insert(file_name, bytes);
    }

    let mut bytes_total = 0_u64;
    for chunk in chunks {
        let expected_file = format!("chunk_{:04}.raw", chunk.chunk_id);
        let file_name = validate_audio_chunk_file(&chunk.file)?;
        if file_name != expected_file {
            return Err(format!(
                "manifest chunk {} file mismatch: expected {}, got {}",
                chunk.chunk_id, expected_file, file_name
            ));
        }

        let payload = payloads
            .get(&file_name)
            .ok_or_else(|| format!("audio chunk payload missing: {}", file_name))?;
        bytes_total = bytes_total.saturating_add(write_audio_chunk_from_device(
            data_dir,
            &device_id,
            &session_id,
            chunk,
            payload,
        )?);
    }

    let manifest_path =
        write_audio_manifest_from_device(data_dir, &device_id, &session_id, chunks)?;

    Ok((chunks.len(), bytes_total, manifest_path))
}

/// Write one fetched raw audio chunk and verify its local size.
pub fn write_audio_chunk_from_device(
    data_dir: &Path,
    device_id: &str,
    session_id: &str,
    chunk: &AudioChunkMeta,
    payload: &[u8],
) -> Result<u64, String> {
    let device_id = super::paths::validate_storage_segment("device_id", device_id)?;
    let session_id = super::paths::validate_storage_segment("session_id", session_id)?;
    let expected_file = format!("chunk_{:04}.raw", chunk.chunk_id);
    let file_name = validate_audio_chunk_file(&chunk.file)?;
    if file_name != expected_file {
        return Err(format!(
            "manifest chunk {} file mismatch: expected {}, got {}",
            chunk.chunk_id, expected_file, file_name
        ));
    }
    if let Some(expected_bytes) = chunk.byte_size {
        if expected_bytes != payload.len() as u64 {
            return Err(format!(
                "chunk {} byte_size mismatch: manifest {}, payload {}",
                file_name,
                expected_bytes,
                payload.len()
            ));
        }
    }
    if let Some(expected_crc32) = chunk.crc32.as_deref() {
        let actual_crc32 = format!("{:08x}", crc32(payload));
        if !actual_crc32.eq_ignore_ascii_case(expected_crc32.trim()) {
            return Err(format!(
                "chunk {} crc32 mismatch: manifest {}, payload {}",
                file_name, expected_crc32, actual_crc32
            ));
        }
    }

    let dest_dir = super::paths::audio_dir(data_dir, &device_id, &session_id);
    fs::create_dir_all(&dest_dir).map_err(|e| format!("create audio dir: {}", e))?;
    let dest_file =
        super::paths::audio_chunk_path(data_dir, &device_id, &session_id, chunk.chunk_id);
    fs::write(&dest_file, payload).map_err(|e| format!("write chunk {}: {}", file_name, e))?;

    let read_back = fs::metadata(&dest_file)
        .map_err(|e| format!("read-back chunk {} metadata: {}", file_name, e))?;
    if read_back.len() != payload.len() as u64 {
        return Err(format!(
            "chunk {} read-back mismatch: wrote {}, read {}",
            file_name,
            payload.len(),
            read_back.len()
        ));
    }

    Ok(read_back.len())
}

/// Write and read back the fetched audio manifest.
pub fn write_audio_manifest_from_device(
    data_dir: &Path,
    device_id: &str,
    session_id: &str,
    chunks: &[AudioChunkMeta],
) -> Result<String, String> {
    let device_id = super::paths::validate_storage_segment("device_id", device_id)?;
    let session_id = super::paths::validate_storage_segment("session_id", session_id)?;
    let dest_dir = super::paths::audio_dir(data_dir, &device_id, &session_id);
    fs::create_dir_all(&dest_dir).map_err(|e| format!("create audio dir: {}", e))?;

    let dest_manifest = super::paths::audio_manifest_path(data_dir, &device_id, &session_id);
    let mut manifest_file =
        fs::File::create(&dest_manifest).map_err(|e| format!("create manifest: {}", e))?;
    for chunk in chunks {
        let line =
            serde_json::to_string(chunk).map_err(|e| format!("serialize manifest: {}", e))?;
        writeln!(manifest_file, "{}", line).map_err(|e| format!("write manifest: {}", e))?;
    }
    drop(manifest_file);

    let read_back_manifest = parse_audio_manifest(&dest_manifest)?;
    if read_back_manifest.len() != chunks.len() {
        return Err(format!(
            "manifest read-back mismatch: wrote {}, read {}",
            chunks.len(),
            read_back_manifest.len()
        ));
    }

    Ok(dest_manifest.to_string_lossy().to_string())
}

fn validate_audio_chunk_file(value: &str) -> Result<String, String> {
    let file_name = super::paths::validate_storage_segment("audio chunk file", value)?;
    if !file_name.starts_with("chunk_") || !file_name.ends_with(".raw") {
        return Err(format!(
            "audio chunk file is not a raw chunk: {}",
            file_name
        ));
    }
    Ok(file_name)
}

fn crc32(payload: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for byte in payload {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            let mask = 0_u32.wrapping_sub(crc & 1);
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    crc ^ 0xFFFF_FFFF_u32
}
