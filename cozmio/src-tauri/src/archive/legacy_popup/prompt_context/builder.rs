use super::admission::build_recall_admission;
use super::formatters::{
    clip, format_action_log_tail, format_compact_run_guide_channel,
    format_hot_stable_context_channel, format_recall_admission_block,
    format_recent_window_activity, format_run_guide_channel,
};
use super::trace::persist_runtime_recall_trace;
use super::types::*;
use crate::archive::legacy_popup::context_compiler::{compile_observer_context, ContextCompilerInput};
use crate::logging::{ActionLogger, ActionRecord};
use cozmio_memory::{create_provider, AgentMemoryStore, Database, EmbeddingProvider, ProviderType};

pub fn build_popup_context_debug(
    logger: &ActionLogger,
    window_title: &str,
    process_name: &str,
    recent_window_activity: &str,
) -> PopupContextDebug {
    let recent = logger
        .get_recent_tail(MAX_RECENT_RECORDS, ACTION_LOG_TAIL_BYTES)
        .unwrap_or_else(|error| {
            log::warn!("Failed to load recent action history for popup context: {error}");
            Vec::new()
        });
    let hot_context = load_hot_stable_context();
    let compact_run_guide = load_compact_run_guide();
    let run_guide = crate::run_guide::load_run_guide();
    let db = match crate::memory_consolidation::open_memory_db() {
        Ok(db) => Some(db),
        Err(e) => {
            log::warn!("[recall] failed to open memory DB: {}", e);
            None
        }
    };
    let store = db.as_ref().map(AgentMemoryStore::new);
    let embedding_provider = match create_provider(ProviderType::FastEmbed) {
        Ok(p) => Some(p),
        Err(e) => {
            log::warn!("[recall] failed to create embedding provider: {}", e);
            None
        }
    };

    build_popup_context_debug_with_recent_and_store(
        &recent,
        window_title,
        process_name,
        recent_window_activity,
        &hot_context,
        compact_run_guide.as_deref(),
        &run_guide,
        store.as_ref(),
        db.as_ref(),
        embedding_provider.as_deref(),
    )
}

pub fn build_popup_context(
    logger: &ActionLogger,
    window_title: &str,
    process_name: &str,
    recent_window_activity: &str,
) -> String {
    build_popup_context_debug(logger, window_title, process_name, recent_window_activity)
        .final_context
}

pub(super) fn build_popup_context_with_recent_and_store(
    recent: &[ActionRecord],
    window_title: &str,
    process_name: &str,
    recent_window_activity: &str,
    hot_context: &str,
    compact_run_guide: Option<&str>,
    run_guide: &crate::run_guide::RunGuide,
    store: Option<&AgentMemoryStore<'_>>,
    db: Option<&Database>,
    embedding_provider: Option<&dyn EmbeddingProvider>,
) -> String {
    build_popup_context_debug_with_recent_and_store(
        recent,
        window_title,
        process_name,
        recent_window_activity,
        hot_context,
        compact_run_guide,
        run_guide,
        store,
        db,
        embedding_provider,
    )
    .final_context
}

pub(super) fn build_popup_context_debug_with_recent_and_store(
    recent: &[ActionRecord],
    window_title: &str,
    process_name: &str,
    recent_window_activity: &str,
    hot_context: &str,
    compact_run_guide: Option<&str>,
    run_guide: &crate::run_guide::RunGuide,
    store: Option<&AgentMemoryStore<'_>>,
    db: Option<&Database>,
    embedding_provider: Option<&dyn EmbeddingProvider>,
) -> PopupContextDebug {
    let memory_query = build_memory_query(window_title, process_name, recent);
    let admission = build_recall_admission(
        &memory_query,
        recent,
        hot_context,
        store,
        db,
        embedding_provider,
    );
    persist_runtime_recall_trace(window_title, process_name, &memory_query, &admission);

    let current_screen_block = vec![
        format_recent_window_activity(recent_window_activity),
        format!(
            "窗口标题: {}\n进程名: {}",
            clip(window_title, 120),
            clip(process_name, 80)
        ),
    ]
    .join("\n");

    let mut memory_section = Vec::new();
    if let Some(channel) = format_hot_stable_context_channel(&admission.hot_context) {
        memory_section.push(channel);
    }
    if let Some(channel) = format_compact_run_guide_channel(compact_run_guide) {
        memory_section.push(channel);
    }
    if let Some(channel) = format_run_guide_channel(run_guide) {
        memory_section.push(channel);
    }
    let long_term_memory_block = memory_section.join("\n");
    let recall_memory_block = format_recall_admission_block(&admission).unwrap_or_default();

    let compiled = compile_observer_context(
        ContextCompilerInput {
            current_screen: current_screen_block,
            task_context: load_runtime_task_context_prompt_packet(),
            long_term_memory: long_term_memory_block,
            recall_memory: recall_memory_block,
        },
        MAX_CONTEXT_CHARS,
    );
    let mut channels = compiled.channels;
    let mut context = compiled.final_context;

    if let Some(tail) = format_action_log_tail(recent, MAX_CONTEXT_CHARS) {
        channels.push(("diagnostic_log_not_sent_to_model".to_string(), tail));
    }

    append_memory_suggestion_instruction(&mut context);

    PopupContextDebug {
        final_context: clip(&context, MAX_CONTEXT_CHARS),
        channels,
    }
}

fn load_runtime_task_context_prompt_packet(
) -> Option<crate::archive::legacy_decision_layer::task_context_protocol::TaskContextPromptPacket> {
    if cfg!(test) && std::env::var("COZMIO_TASK_CONTEXT_DATA_DIR").is_err() {
        return None;
    }
    crate::archive::legacy_decision_layer::task_context_protocol::load_current_task_context_prompt_packet()
}

fn build_memory_query(window_title: &str, process_name: &str, recent: &[ActionRecord]) -> String {
    use super::formatters::non_empty_opt;
    let mut parts = vec![window_title.to_string(), process_name.to_string()];
    for record in recent.iter().take(3) {
        parts.push(record.window_title.clone());
        if let Some(content) = non_empty_opt(record.content_text.as_deref()) {
            parts.push(content.to_string());
        }
        if let Some(feedback) = non_empty_opt(record.user_feedback.as_deref()) {
            parts.push(feedback.to_string());
        }
    }
    parts.join(" ")
}

fn load_hot_stable_context() -> String {
    crate::memory_consolidation::hot_context_path()
        .map(std::fs::read_to_string)
        .and_then(Result::ok)
        .unwrap_or_default()
}

fn load_compact_run_guide() -> Option<String> {
    crate::archive::legacy_memory_v1::memory_compaction::read_existing_compact_run_guide()
}

fn append_memory_suggestion_instruction(context: &mut String) {
    if context.is_empty() {
        return;
    }
    context.push_str("\n\nmemory_suggestion_instruction: 如果这次任务产生了下次值得复用的经验，请在最终回复末尾追加：\nCozmio 记忆建议：\n- ...\n只写你能从本次会话证据支持的内容。如果没有值得记住的内容，可以不写这一段。");
}
