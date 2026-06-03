use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;

use super::types::{PebbleEvent, PebbleSyncResult};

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
        let event: PebbleEvent =
            serde_json::from_str(trimmed).map_err(|e| format!("parse line {} failed: {}", line_no, e))?;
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
pub fn import_session(
    data_dir: &Path,
    source_path: &Path,
) -> Result<PebbleSyncResult, String> {
    let events = parse_events_jsonl(source_path)?;
    if events.is_empty() {
        return Err("no events in source file".to_string());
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

    // Create directory structure
    let sess_dir = super::paths::session_dir(data_dir, &device_id, &session_id);
    fs::create_dir_all(&sess_dir)
        .map_err(|e| format!("create session dir: {}", e))?;

    // Write canonical events.jsonl
    let dest_events = super::paths::events_jsonl_path(data_dir, &device_id, &session_id);
    {
        let mut file = fs::File::create(&dest_events)
            .map_err(|e| format!("create events.jsonl: {}", e))?;
        for event in &events {
            let line = serde_json::to_string(event)
                .map_err(|e| format!("serialize event: {}", e))?;
            writeln!(file, "{}", line)
                .map_err(|e| format!("write event: {}", e))?;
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
    md.push_str(&format!("- Privacy toggles: {} off, {} on\n", privacy_off, privacy_on));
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
