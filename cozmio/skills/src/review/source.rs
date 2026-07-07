use std::collections::VecDeque;
use std::io::BufRead;
use std::path::{Path, PathBuf};

use cozmio_memory::utils::paths::AppPaths;
use cozmio_recall::trace::TraceEventOwned;

use super::types::{ReviewDraftSourceEvent, ReviewDraftSourcePacket, ReviewDraftSourceRef};

const DEFAULT_MAX_EVENTS: usize = 120;
const MAX_EVENTS_CAP: usize = 500;

pub fn collect_recall_source_packet(
    data_dir: &Path,
    session_id: &str,
    turn_id: Option<String>,
    max_events: Option<usize>,
) -> Result<ReviewDraftSourcePacket, String> {
    if session_id.trim().is_empty() {
        return Err("session_id must not be empty".to_string());
    }

    let (trace_path, display_path) = find_session_trace(data_dir, session_id)?;
    let limit = max_events
        .unwrap_or(DEFAULT_MAX_EVENTS)
        .clamp(1, MAX_EVENTS_CAP);
    let (events, first_index, _source_line_count, truncated, malformed) =
        read_bounded_trace(&trace_path, limit)?;
    if events.is_empty() {
        return Err("recall trace has no readable events".to_string());
    }

    let selected = build_source_events(events, first_index)?;
    if !selected.iter().any(is_substantive_event) {
        return Err("recall trace has no substantive source events".to_string());
    }

    let joined_hash_input = selected
        .iter()
        .map(|event| event.hash.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let packet_hash = format!("sha256:{}", sha256::digest(joined_hash_input.as_bytes()));
    let span = if selected.is_empty() {
        "events=0".to_string()
    } else {
        format!(
            "events={}..{}",
            selected.first().map(|e| e.event_index).unwrap_or(0),
            selected.last().map(|e| e.event_index).unwrap_or(0)
        )
    };

    Ok(ReviewDraftSourcePacket {
        packet_version: 1,
        input_kind: "recall_session_trace".to_string(),
        session_id: session_id.to_string(),
        turn_id,
        source_refs: vec![ReviewDraftSourceRef {
            kind: "trace".to_string(),
            display_path,
            span,
            hash: packet_hash,
        }],
        event_count: selected.len(),
        truncated: malformed || truncated,
        events: selected,
    })
}

fn find_session_trace(data_dir: &Path, session_id: &str) -> Result<(PathBuf, String), String> {
    let app_paths = AppPaths::new(data_dir);
    let paths = &app_paths.memory_runtime.recall;
    let entries = std::fs::read_dir(&paths.traces_dir)
        .map_err(|e| format!("read recall traces dir {}: {e}", paths.traces_dir.display()))?;

    let mut candidates = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let date = path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("")
            .to_string();
        let trace = path.join(format!("{session_id}.jsonl"));
        if trace.exists() {
            candidates.push((date, trace));
        }
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    let Some((date, trace)) = candidates.into_iter().next() else {
        return Err(format!(
            "recall trace not found for session_id={session_id}"
        ));
    };
    Ok((
        trace,
        format!("recall_agent/traces/{date}/{session_id}.jsonl"),
    ))
}

fn read_bounded_trace(
    trace_path: &Path,
    limit: usize,
) -> Result<(Vec<TraceEventOwned>, usize, usize, bool, bool), String> {
    let file = std::fs::File::open(trace_path)
        .map_err(|e| format!("open recall trace {}: {e}", trace_path.display()))?;
    let reader = std::io::BufReader::new(file);
    let mut window: VecDeque<(usize, TraceEventOwned)> = VecDeque::new();
    let mut total = 0usize;
    let mut malformed = false;
    let mut truncated = false;

    for (idx, line_result) in reader.lines().enumerate() {
        total = idx + 1;
        let line = match line_result {
            Ok(line) => line,
            Err(_) => {
                malformed = true;
                break;
            }
        };
        match serde_json::from_str::<TraceEventOwned>(&line) {
            Ok(event) => {
                window.push_back((idx, event));
                while window.len() > limit {
                    truncated = true;
                    window.pop_front();
                }
            }
            Err(_) => {
                malformed = true;
                break;
            }
        }
    }

    let first_index = window.front().map(|(idx, _)| *idx).unwrap_or(0);
    Ok((
        window.into_iter().map(|(_, event)| event).collect(),
        first_index,
        total,
        truncated,
        malformed,
    ))
}

fn build_source_events(
    events: Vec<TraceEventOwned>,
    first_index: usize,
) -> Result<Vec<ReviewDraftSourceEvent>, String> {
    let mut out = Vec::with_capacity(events.len());
    for (offset, event) in events.into_iter().enumerate() {
        let body =
            serde_json::to_value(&event).map_err(|e| format!("serialize trace event: {e}"))?;
        let event_kind = body
            .get("event")
            .and_then(|value| value.as_str())
            .unwrap_or("Unknown")
            .to_string();
        let ts_ms = body.get("ts_ms").and_then(|value| value.as_i64());
        let canonical =
            serde_json::to_string(&body).map_err(|e| format!("serialize event body: {e}"))?;
        out.push(ReviewDraftSourceEvent {
            event_index: first_index + offset,
            event_kind,
            ts_ms,
            hash: format!("sha256:{}", sha256::digest(canonical.as_bytes())),
            body,
        });
    }
    Ok(out)
}

fn is_substantive_event(event: &ReviewDraftSourceEvent) -> bool {
    matches!(
        event.event_kind.as_str(),
        "UserMessage"
            | "ModelStreamEnd"
            | "ToolCall"
            | "ToolResult"
            | "AgentResponse"
            | "Abstain"
            | "UserFeedback"
            | "Error"
    )
}
