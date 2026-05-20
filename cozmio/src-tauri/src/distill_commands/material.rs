use crate::ledger::{event_type, ContentRef, ContentResolver, LedgerEvent};

use super::types::*;

/// Maximum bytes of resolved content material included per content reference.
const MAX_RESOLVED_CONTENT_BYTES: usize = 16 * 1024;

#[derive(Debug, Clone)]
pub(super) struct MaterialAssembly {
    pub(super) material: DistillationMaterial,
    pub(super) events: Vec<LedgerEvent>,
    pub(super) input_event_ids: Vec<String>,
    pub(super) input_content_refs: Vec<String>,
}

pub(super) fn content_ref_range_metadata(content_ref: &ContentRef) -> Option<String> {
    match (content_ref.byte_range, content_ref.line_range) {
        (Some((start, end)), Some((line_start, line_end))) => Some(format!(
            "{} bytes:{}-{} lines:{}-{}",
            content_ref.content_ref, start, end, line_start, line_end
        )),
        (Some((start, end)), None) => Some(format!(
            "{} bytes:{}-{}",
            content_ref.content_ref, start, end
        )),
        (None, Some((start, end))) => Some(format!(
            "{} lines:{}-{}",
            content_ref.content_ref, start, end
        )),
        (None, None) => None,
    }
}

fn truncate_to_byte_limit(text: &str, max_bytes: usize) -> (String, bool) {
    if text.len() <= max_bytes {
        return (text.to_string(), false);
    }

    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }

    (text[..end].to_string(), true)
}

fn append_resolved_content_material(content: &mut String, content_ref: &ContentRef) {
    match ContentResolver::resolve(content_ref) {
        Ok(resolved) => {
            let original_bytes = resolved.text.len();
            let (bounded_text, truncated) =
                truncate_to_byte_limit(&resolved.text, MAX_RESOLVED_CONTENT_BYTES);
            content.push_str("\n\n[resolved_content]\n");
            content.push_str(&format!("content_ref: {}\n", content_ref.content_ref));
            content.push_str(&format!("content_type: {}\n", content_ref.content_type));
            content.push_str(&format!("path_or_key: {}\n", content_ref.path_or_key));
            if let Some((start, end)) = content_ref.byte_range {
                content.push_str(&format!("byte_range: {}-{}\n", start, end));
            }
            if let Some((start, end)) = content_ref.line_range {
                content.push_str(&format!("line_range: {}-{}\n", start, end));
            }
            content.push_str(&format!(
                "material_byte_limit: {}\noriginal_bytes: {}\ntruncated: {}\n",
                MAX_RESOLVED_CONTENT_BYTES, original_bytes, truncated
            ));
            content.push_str("text:\n");
            content.push_str(&bounded_text);
        }
        Err(error) => {
            content.push_str("\n\n[resolved_content_error]\n");
            content.push_str(&format!("content_ref: {}\n", content_ref.content_ref));
            content.push_str(&format!("error: {}", error));
        }
    }
}

/// Well-known event types for execution chain in a trace.
const EXECUTION_EVENT_TYPES: &[&str] = &[
    event_type::RELAY_DISPATCHED,
    event_type::EXECUTION_PROGRESS_RECEIVED,
    event_type::EXECUTION_RESULT_RECEIVED,
    event_type::EXECUTION_ERROR_RECEIVED,
];

/// Check if an event is part of the execution chain.
pub(super) fn is_execution_chain_event(event: &LedgerEvent) -> bool {
    EXECUTION_EVENT_TYPES.contains(&event.event_type.as_str())
}

/// Check if an event is a user confirmation event.
pub(super) fn is_user_confirmed_event(event: &LedgerEvent) -> bool {
    event.event_type == event_type::USER_CONFIRMED
}

/// Convert a LedgerEvent to a FactualEvent for distillation material.
fn ledger_event_to_factual(event: &LedgerEvent) -> FactualEvent {
    let mut content = event.raw_text.clone().unwrap_or_default();
    if let Some(content_ref) = &event.content_ref {
        append_resolved_content_material(&mut content, content_ref);
    }

    FactualEvent {
        event_id: event.event_id.clone(),
        timestamp: chrono::DateTime::from_timestamp(event.timestamp, 0)
            .map(|dt| dt.to_rfc3339())
            .unwrap_or_default(),
        source: event.source.clone(),
        window_title: event.window_title.clone(),
        content,
    }
}

/// Build DistillationMaterial from ledger events.
pub(super) fn build_distillation_material(trace_id: &str, events: &[LedgerEvent]) -> DistillationMaterial {
    let session_id = events.iter().find_map(|e| e.session_id.clone());
    let factual_events: Vec<FactualEvent> = events.iter().map(ledger_event_to_factual).collect();

    DistillationMaterial {
        trace_id: trace_id.to_string(),
        session_id,
        events: factual_events,
    }
}

pub(super) fn build_material_assembly(trace_id: &str, events: Vec<LedgerEvent>) -> MaterialAssembly {
    let input_event_ids: Vec<String> = events.iter().map(|e| e.event_id.clone()).collect();
    let input_content_refs: Vec<String> = events
        .iter()
        .filter_map(|e| e.content_ref.as_ref())
        .map(|c| c.content_ref.clone())
        .collect();
    let material = build_distillation_material(trace_id, &events);

    MaterialAssembly {
        material,
        events,
        input_event_ids,
        input_content_refs,
    }
}

/// Build signal_facts from ledger events.
pub(super) fn build_signal_facts(events: &[LedgerEvent]) -> serde_json::Value {
    let execution_status = if events
        .iter()
        .any(|e| e.event_type == event_type::EXECUTION_ERROR_RECEIVED)
    {
        "failure"
    } else if events
        .iter()
        .any(|e| e.event_type == event_type::EXECUTION_RESULT_RECEIVED)
    {
        "success"
    } else {
        "unknown"
    };

    let has_error_text = events.iter().any(|e| {
        e.event_type == event_type::EXECUTION_ERROR_RECEIVED
            || e.event_type == event_type::MODEL_ERROR
            || e.event_type == event_type::SYSTEM_ERROR
    });

    serde_json::json!({
        "execution_status": execution_status,
        "source_event_count": events.len(),
        "has_error_text": has_error_text,
        "user_confirmed_count": events.iter().filter(|e| is_user_confirmed_event(e)).count(),
    })
}
