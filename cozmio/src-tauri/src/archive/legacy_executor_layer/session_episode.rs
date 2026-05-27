use crate::archive::legacy_executor_layer::executor_adapter::{
    ExecutorEvent, ExecutorSession, SourceRef,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionEpisode {
    pub session_id: String,
    pub cozmio_session_id: String,
    pub executor_id: String,
    pub provider: String,
    pub provider_session_id: Option<String>,
    pub title: String,
    pub evidence_summary: String,
    pub actions_summary: String,
    pub result_summary: Option<String>,
    pub failure_summary: Option<String>,
    pub source_refs: Vec<String>,
    pub updated_at: i64,
}

#[derive(Debug, Default)]
struct EpisodeCounts {
    assistant_messages: usize,
    tool_calls: usize,
    tool_results: usize,
    stdout_events: usize,
    stderr_events: usize,
    file_refs: usize,
    artifact_refs: usize,
    errors: usize,
}

pub fn build_session_episode(
    session: &ExecutorSession,
    events: &[ExecutorEvent],
) -> SessionEpisode {
    let counts = count_events(events);
    let updated_at = events
        .iter()
        .map(|event| event.timestamp)
        .max()
        .or(session.updated_at)
        .or(session.started_at)
        .unwrap_or_default();
    let first_at = events
        .iter()
        .map(|event| event.timestamp)
        .min()
        .or(session.started_at);
    let last_event = events.last();
    let last_error = events
        .iter()
        .rev()
        .find(|event| event.kind == "error" || event.severity == "error");
    let title = session
        .task_summary
        .as_deref()
        .map(clip)
        .filter(|value| !value.is_empty())
        .or_else(|| last_event.map(|event| clip(&event.title)))
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| format!("Executor session {}", session.cozmio_session_id));

    let evidence_summary = format!(
        "Observed {} executor events{}: {} assistant messages, {} tool calls, {} tool results, {} stdout events, {} stderr events, {} error events.",
        events.len(),
        time_window_text(first_at, Some(updated_at)),
        counts.assistant_messages,
        counts.tool_calls,
        counts.tool_results,
        counts.stdout_events,
        counts.stderr_events,
        counts.errors
    );

    let actions_summary = build_actions_summary(&counts, events);
    let result_summary = build_result_summary(session, last_event, counts.errors);
    let failure_summary = last_error.map(|event| {
        format!(
            "Last error event: {}{}",
            clip(&event.title),
            body_suffix(&event.body)
        )
    });

    SessionEpisode {
        session_id: session.cozmio_session_id.clone(),
        cozmio_session_id: session.cozmio_session_id.clone(),
        executor_id: session.executor_id.clone(),
        provider: session.executor_id.clone(),
        provider_session_id: non_empty(session.provider_session_id.clone()),
        title,
        evidence_summary,
        actions_summary,
        result_summary,
        failure_summary,
        source_refs: build_source_refs(session, events),
        updated_at,
    }
}

fn count_events(events: &[ExecutorEvent]) -> EpisodeCounts {
    let mut counts = EpisodeCounts::default();
    for event in events {
        match event.kind.as_str() {
            "assistant_message" => counts.assistant_messages += 1,
            "tool_call" => counts.tool_calls += 1,
            "tool_result" => counts.tool_results += 1,
            "stdout" => counts.stdout_events += 1,
            "stderr" => counts.stderr_events += 1,
            "file_changed" => counts.file_refs += 1,
            "artifact_created" => counts.artifact_refs += 1,
            "error" => counts.errors += 1,
            _ => {}
        }
        if event.severity == "error" && event.kind != "error" {
            counts.errors += 1;
        }
    }
    counts
}

fn build_actions_summary(counts: &EpisodeCounts, events: &[ExecutorEvent]) -> String {
    let mut parts = Vec::new();
    if counts.tool_calls > 0 || counts.tool_results > 0 {
        parts.push(format!(
            "{} tool calls and {} tool results were recorded",
            counts.tool_calls, counts.tool_results
        ));
    }
    if counts.stdout_events > 0 || counts.stderr_events > 0 {
        parts.push(format!(
            "{} stdout and {} stderr events were recorded",
            counts.stdout_events, counts.stderr_events
        ));
    }
    if counts.file_refs > 0 || counts.artifact_refs > 0 {
        parts.push(format!(
            "{} file-change and {} artifact events were recorded",
            counts.file_refs, counts.artifact_refs
        ));
    }
    if parts.is_empty() {
        parts.push(String::from(
            "No tool, stdout, stderr, file, or artifact events were recorded",
        ));
    }

    let last_action = events
        .iter()
        .rev()
        .find(|event| {
            matches!(
                event.kind.as_str(),
                "tool_call"
                    | "tool_result"
                    | "stdout"
                    | "stderr"
                    | "file_changed"
                    | "artifact_created"
                    | "verification_started"
                    | "verification_result"
            )
        })
        .map(|event| {
            format!(
                " Last action event: {}{}.",
                clip(&event.title),
                body_suffix(&event.body)
            )
        })
        .unwrap_or_default();

    format!("{}.{}", parts.join("; "), last_action)
}

fn build_result_summary(
    session: &ExecutorSession,
    last_event: Option<&ExecutorEvent>,
    error_count: usize,
) -> Option<String> {
    if error_count > 0 {
        return None;
    }
    if session.status == "completed"
        || last_event.map(|event| event.kind.as_str()) == Some("session_ended")
    {
        return Some(match last_event {
            Some(event) => format!(
                "Last recorded event: {}{}.",
                clip(&event.title),
                body_suffix(&event.body)
            ),
            None => String::from("Session status is completed; no executor events were returned."),
        });
    }
    last_event.map(|event| {
        format!(
            "Last recorded event: {}{}.",
            clip(&event.title),
            body_suffix(&event.body)
        )
    })
}

fn build_source_refs(session: &ExecutorSession, events: &[ExecutorEvent]) -> Vec<String> {
    let mut refs = Vec::new();
    push_ref(&mut refs, format!("session:{}", session.cozmio_session_id));
    push_ref(&mut refs, format!("executor:{}", session.executor_id));
    if !session.provider_session_id.trim().is_empty() {
        push_ref(
            &mut refs,
            format!("provider_session:{}", session.provider_session_id),
        );
    }
    if let Some(trace_id) = &session.trace_id {
        push_ref(&mut refs, format!("trace:{trace_id}"));
    }
    if let Some(source_ref) = &session.source_ref {
        push_source_ref(&mut refs, source_ref);
    }
    for event in events.iter().take(40) {
        push_ref(&mut refs, format!("executor_event:{}", event.event_id));
        if !event.trace_id.trim().is_empty() {
            push_ref(&mut refs, format!("trace:{}", event.trace_id));
        }
        if let Some(raw_ref) = &event.raw_ref {
            push_source_ref(&mut refs, raw_ref);
        }
    }
    refs
}

fn push_source_ref(refs: &mut Vec<String>, source_ref: &SourceRef) {
    if source_ref.locator.trim().is_empty() {
        return;
    }
    push_ref(
        refs,
        format!(
            "{}:{}",
            source_ref.source_type.trim(),
            source_ref.locator.trim()
        ),
    );
}

fn push_ref(refs: &mut Vec<String>, value: String) {
    let value = value.trim().to_string();
    if value.is_empty() || refs.contains(&value) {
        return;
    }
    refs.push(value);
}

fn time_window_text(first_at: Option<i64>, updated_at: Option<i64>) -> String {
    match (first_at, updated_at) {
        (Some(first), Some(last)) if first != last => format!(" from {first} to {last}"),
        (Some(first), _) => format!(" at {first}"),
        _ => String::new(),
    }
}

fn body_suffix(body: &str) -> String {
    let body = clip(body);
    if body.is_empty() || body == "-" {
        String::new()
    } else {
        format!(" - {body}")
    }
}

fn non_empty(value: String) -> Option<String> {
    let value = value.trim().to_string();
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

fn clip(value: &str) -> String {
    let text = value.trim().replace(['\r', '\n'], " ");
    let clipped = text.chars().take(220).collect::<String>();
    if text.chars().count() > 220 {
        format!("{clipped}...")
    } else {
        clipped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> ExecutorSession {
        ExecutorSession {
            cozmio_session_id: String::from("s1"),
            executor_id: String::from("claude-code"),
            provider_session_id: String::from("p1"),
            trace_id: Some(String::from("t1")),
            task_summary: Some(String::from("Implement requested change")),
            status: String::from("completed"),
            started_at: Some(10),
            updated_at: Some(20),
            source_ref: None,
        }
    }

    fn event(kind: &str, index: usize) -> ExecutorEvent {
        ExecutorEvent {
            event_id: format!("e{index}"),
            cozmio_session_id: String::from("s1"),
            executor_id: String::from("claude-code"),
            provider_session_id: String::from("p1"),
            trace_id: String::from("t1"),
            timestamp: 10 + index as i64,
            kind: kind.to_string(),
            title: format!("{kind} title"),
            body: format!("{kind} body"),
            severity: if kind == "error" { "error" } else { "info" }.to_string(),
            raw_ref: Some(SourceRef {
                source_type: String::from("transcript_jsonl"),
                locator: format!("file.jsonl:{index}"),
                timestamp: Some(10 + index as i64),
            }),
        }
    }

    #[test]
    fn episode_counts_events_and_keeps_source_refs() {
        let episode = build_session_episode(
            &session(),
            &[
                event("assistant_message", 1),
                event("tool_call", 2),
                event("stdout", 3),
            ],
        );

        assert!(episode.evidence_summary.contains("1 assistant messages"));
        assert!(episode.actions_summary.contains("1 tool calls"));
        assert!(episode.source_refs.contains(&String::from("session:s1")));
        assert!(episode
            .source_refs
            .contains(&String::from("executor_event:e1")));
        assert!(episode.result_summary.is_some());
        assert!(episode.failure_summary.is_none());
    }

    #[test]
    fn episode_reports_error_without_inferring_cause() {
        let episode = build_session_episode(&session(), &[event("error", 1)]);

        assert!(episode.evidence_summary.contains("1 error events"));
        assert!(episode.result_summary.is_none());
        assert!(episode.failure_summary.is_some());
    }
}
