use cozmio_memory::{create_provider, MemoryCore, ProviderType, SearchQuery};

/// Chat with memory - ask a question and get an answer based on Cozmio's memory context
#[tauri::command]
pub async fn chat_with_memory(question: String) -> Result<String, String> {
    if question.trim().is_empty() {
        return Err("问题不能为空".to_string());
    }

    // Build memory context
    let memory_context = build_chat_memory_context(&question);

    // Build prompt
    let prompt = format!(
        "你是 Cozmio，一个观察用户屏幕的 AI 助手。以下是你的记忆上下文：\n\n{}\n\n用户问：{}\n\n请用自然语言回答。如果记忆中没有相关信息，如实说明。",
        memory_context, question
    );

    // Call local model
    let config = crate::config::Config::load().unwrap_or_default();
    let client = crate::model_client::ModelClient::new(config.clone());

    let model_name = client
        .consolidation_model_name()
        .to_string();

    let (response, _model, _duration_ms) = client
        .send_text_request_timed_from(&prompt, &model_name, "chat_with_memory")
        .map_err(|e| format!("模型调用失败: {}", e))?;

    Ok(response)
}

fn build_chat_memory_context(question: &str) -> String {
    let mut parts = Vec::new();

    // Hot stable context
    let hot_context = crate::memory_consolidation::get_hot_context();
    if !hot_context.trim().is_empty() {
        parts.push(format!("【长期记忆】\n{}", hot_context));
    }

    // Recent action log
    let action_log_path = dirs::data_local_dir()
        .unwrap_or_default()
        .join("cozmio")
        .join("action_log.json");
    if let Ok(log_content) = std::fs::read_to_string(&action_log_path) {
        if let Ok(records) = serde_json::from_str::<Vec<serde_json::Value>>(&log_content) {
            let recent: Vec<String> = records
                .iter()
                .rev()
                .take(10)
                .filter_map(|r| {
                    let status = r.get("status_label")?.as_str()?;
                    if status == "DIAG_ERROR" {
                        return None;
                    }
                    let summary = r.get("summary")?.as_str()?;
                    Some(format!("- {}", summary))
                })
                .collect();
            if !recent.is_empty() {
                parts.push(format!("【最近系统日志】\n{}", recent.join("\n")));
            }
        }
    }

    // Memory DB recall
    if let Ok(db) = crate::memory_consolidation::open_memory_db() {
        if let Ok(provider) = create_provider(ProviderType::FastEmbed) {
            let core = MemoryCore::new(&db, Some(provider));
            let search_engine = core.search_engine();
            let search_query = SearchQuery {
                text: Some(question.to_string()),
                time_range: None,
                thread_id: None,
                limit: 5,
            };
            if let Ok(results) = search_engine.search(&search_query) {
                if !results.events.is_empty() {
                    let recall: Vec<String> = results
                        .events
                        .iter()
                        .map(|r| format!("- {}", r.content))
                        .collect();
                    parts.push(format!("【记忆召回】\n{}", recall.join("\n")));
                }
            }
        }
    }

    if parts.is_empty() {
        "（记忆为空，尚未积累任何上下文）".to_string()
    } else {
        parts.join("\n\n")
    }
}
