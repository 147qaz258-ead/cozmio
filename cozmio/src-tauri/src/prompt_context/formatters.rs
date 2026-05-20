use super::types::*;
use crate::logging::ActionRecord;
use crate::window_monitor::ProcessContext;

pub(super) fn format_process_context(context: &ProcessContext) -> String {
    let stay_text =
        if context.stay_duration_seconds <= crate::window_monitor::MAX_TRUSTED_STAY_DURATION_SECS {
            format!("当前窗口已停留约 {} 秒", context.stay_duration_seconds)
        } else {
            format!(
                "当前窗口已连续可见较久（原始计数超过 {} 秒，可能跨越暂停/重启/长时间断档）",
                crate::window_monitor::MAX_TRUSTED_STAY_DURATION_SECS
            )
        };
    format!(
        "{}，最近 1 分钟窗口切换约 {} 次。",
        stay_text, context.switches_in_last_minute
    )
}

fn compact_record(record: &ActionRecord) -> String {
    let age_seconds = chrono::Utc::now()
        .timestamp()
        .saturating_sub(record.timestamp)
        .max(0);
    let mut parts = vec![
        format!("timestamp={}", record.timestamp),
        format!("age_seconds={}", age_seconds),
        format!("window=\"{}\"", clip(&record.window_title, 80)),
        format!("status_label=\"{}\"", clip(&record.status_label, 40)),
        format!("system_action={}", record.system_action),
    ];

    if let Some(feedback) = non_empty_opt(record.user_feedback.as_deref()) {
        parts.push(format!("feedback=\"{}\"", clip(feedback, MAX_FIELD_CHARS)));
    }
    if let Some(content) = non_empty_opt(record.content_text.as_deref()) {
        parts.push(format!("content=\"{}\"", clip(content, MAX_FIELD_CHARS)));
    } else if !record.model_text.trim().is_empty() {
        parts.push(format!(
            "raw_model_text=\"{}\"",
            clip(&record.model_text, MAX_FIELD_CHARS)
        ));
    }
    if let Some(result) = non_empty_opt(record.result_text.as_deref()) {
        parts.push(format!("result=\"{}\"", clip(result, MAX_FIELD_CHARS)));
    }
    if let Some(error) = non_empty_opt(record.error_text.as_deref()) {
        parts.push(format!("error=\"{}\"", clip(error, MAX_FIELD_CHARS)));
    }

    parts.join(", ")
}

pub(super) fn format_action_log_tail(recent: &[ActionRecord], max_chars: usize) -> Option<String> {
    if recent.is_empty() || max_chars == 0 {
        return None;
    }

    let mut lines = vec![String::from("action_log_tail:")];
    for record in recent.iter().take(MAX_INCLUDED_RECORDS) {
        if record.status_label == "DIAG_ERROR" {
            continue;
        }
        lines.push(format!("- {}", compact_record(record)));
    }

    let tail = lines.join("\n");
    if tail.chars().count() <= max_chars {
        return Some(tail);
    }

    let header = "action_log_tail:\n";
    if max_chars <= header.chars().count() {
        return None;
    }

    Some(format!(
        "{}{}",
        header,
        clip(&tail[header.len()..], max_chars - header.chars().count())
    ))
}

pub(super) fn non_empty_opt(value: Option<&str>) -> Option<&str> {
    value.and_then(|v| {
        let trimmed = v.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    })
}

pub(super) fn format_recall_admission_block(admission: &RecallAdmissionResult) -> Option<String> {
    let has_feedback = !admission.feedback_facts.is_empty();
    let has_memory = !admission.memories.is_empty();
    let has_events = !admission.events.is_empty();
    let has_memory_recall_facts = admission
        .memory_recall_facts
        .as_ref()
        .map(|facts| facts.result_count == 0)
        .unwrap_or(false);
    if !has_feedback && !has_memory && !has_events && !has_memory_recall_facts {
        return None;
    }

    let mut lines = vec![
        String::from("recall_admission:"),
        format!(
            "budget: max_memories={}, max_memory_events={}, max_recent_feedback_facts={}, max_hot_context_chars={}, max_memory_chars={}",
            admission.budget.max_memories,
            admission.budget.max_memory_events,
            admission.budget.max_recent_feedback_facts,
            admission.budget.max_hot_context_chars,
            admission.budget.max_memory_chars
        ),
        String::from("这些是系统找回来的历史经验，只能当参考，不能覆盖你对当前屏幕的判断："),
    ];

    if let Some(facts) = &admission.memory_recall_facts {
        lines.push(format!(
            "memory_recall_facts: provider={}, vector_available={}, fallback_reason={}, result_count={}",
            facts.provider,
            facts.vector_available,
            facts.fallback_reason.as_deref().unwrap_or("none"),
            facts.result_count
        ));
    }
    if has_memory || has_events {
        for route in &admission.routes {
            lines.push(format!(
                "recall_route: route_name={}, source_table={}, provider={}, vector_available={}, fallback_reason={}, candidate_count={}, duration_ms={}",
                route.route_name,
                route.source_table,
                route.provider,
                route.vector_available,
                route.fallback_reason.as_deref().unwrap_or("none"),
                route.candidate_count,
                route.duration_ms
            ));
        }
    }

    if !admission.feedback_facts.is_empty() {
        lines.push(format_feedback_admission_section(
            &admission.feedback_facts,
            MAX_FEEDBACK_ADMISSION_BLOCK_CHARS,
        ));
    }

    if !admission.memories.is_empty() {
        lines.push(format_memory_admission_section(
            &admission.memories,
            MAX_MEMORY_ADMISSION_BLOCK_CHARS,
        ));
    }

    if !admission.events.is_empty() {
        lines.push(format_event_admission_section(
            &admission.events,
            MAX_MEMORY_ADMISSION_BLOCK_CHARS,
        ));
    }

    Some(lines.join("\n"))
}

fn format_feedback_admission_section(facts: &[FeedbackFactAdmission], max_chars: usize) -> String {
    let mut lines = vec![
        String::from("最近反馈："),
        String::from("recent_feedback_facts:"),
    ];
    for fact in facts {
        lines.push(format!(
            "- source_type={}, source_ref={}, event_kind={}, age_seconds={}, mechanical_score={}, mechanical_reason={}, factual_text=\"{}\"",
            fact.source_type,
            fact.source_ref,
            fact.event_kind,
            fact.age_seconds,
            fact.mechanical_score,
            fact.mechanical_reason,
            clip(&fact.factual_text, MAX_FIELD_CHARS),
        ));
    }
    clip(&lines.join("\n"), max_chars)
}

fn format_memory_admission_section(memories: &[MemoryAdmission], max_chars: usize) -> String {
    let mut lines = vec![
        String::from("相关历史经验："),
        String::from("admitted_memories:"),
    ];
    for memory in memories {
        let last_used = memory.last_used_at.as_deref().unwrap_or("未知时间");
        let fallback_reason = memory.fallback_reason.as_deref().unwrap_or("none");
        lines.push(format!(
            "- source_type={}, memory_id={}, layer={}, last_used_at={}, source_refs={}, score={:.4}, recall_source={}, provider={}, vector_available={}, fallback_reason={}, text_score={}, vector_score={}, mechanical_reason={}, body=\"{}\"",
            memory.source_type,
            memory.memory_id,
            memory.layer,
            last_used,
            format_source_refs(&memory.source_refs),
            memory.score,
            memory.retrieval_source,
            memory.provider,
            memory.vector_available,
            fallback_reason,
            memory.text_score,
            memory
                .vector_score
                .map(|score| format!("{score:.4}"))
                .unwrap_or_else(|| "none".to_string()),
            memory.mechanical_reason,
            clip(&memory.body, MAX_MEMORY_CHARS),
        ));
    }
    clip(&lines.join("\n"), max_chars)
}

fn format_event_admission_section(events: &[EventAdmission], max_chars: usize) -> String {
    let mut lines = vec![
        String::from("相关事实事件："),
        String::from("admitted_memory_events:"),
    ];
    for event in events {
        lines.push(format!(
            "- source_type={}, event_id={}, timestamp={}, window_title={}, evidence_source={}, score={:.4}, recall_source={}, mechanical_reason={}, content=\"{}\"",
            event.source_type,
            event.event_id,
            event.timestamp,
            event.window_title.as_deref().unwrap_or("none"),
            event.evidence_source,
            event.score,
            event.retrieval_source,
            event.mechanical_reason,
            clip(&event.content, MAX_EVENT_CHARS),
        ));
    }
    clip(&lines.join("\n"), max_chars)
}

pub(super) fn format_hot_stable_context_channel(admission: &HotStableContextAdmission) -> Option<String> {
    if admission.body.trim().is_empty() {
        return None;
    }
    Some(format!(
        "用户偏好: {}",
        clip(&admission.body, MAX_HOT_CONTEXT_CHARS)
    ))
}

pub(super) fn format_compact_run_guide_channel(run_guide: Option<&str>) -> Option<String> {
    let run_guide = run_guide?.trim();
    if run_guide.is_empty() {
        return None;
    }
    Some(format!(
        "操作指南: {}",
        clip(run_guide, MAX_COMPACT_RUN_GUIDE_CHARS)
    ))
}

pub(super) fn format_run_guide_channel(guide: &crate::run_guide::RunGuide) -> Option<String> {
    let channel = crate::run_guide::format_run_guide_channel(guide)?;
    Some(format!("当前目标: {}", clip(&channel, MAX_RUN_GUIDE_CHARS)))
}

fn format_source_refs(source_refs: &[String]) -> String {
    if source_refs.is_empty() {
        return "[]".to_string();
    }
    format!("[{}]", source_refs.join("|"))
}

pub(super) fn clip(value: &str, max_chars: usize) -> String {
    let mut clipped: String = value.chars().take(max_chars).collect();
    if value.chars().count() > max_chars {
        clipped.push_str("...");
    }
    clipped.replace('\n', " ")
}
