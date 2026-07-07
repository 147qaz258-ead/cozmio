/// Chat with memory - ask a question and get an answer based on Cozmio's memory context
///
/// Note: This function is currently disabled due to cyclic dependency issues.
/// It requires runtime config and model client which live in src-tauri.
#[tauri::command]
pub async fn chat_with_memory(question: String) -> Result<String, String> {
    if question.trim().is_empty() {
        return Err("问题不能为空".to_string());
    }

    // This function is temporarily disabled due to cyclic dependency.
    // The runtime config and model client live in src-tauri which cannot be
    // depended on from cozmio_memory.
    Err("chat_with_memory is temporarily disabled due to architecture refactoring".to_string())
}

#[allow(dead_code)]
fn build_chat_memory_context(_question: &str) -> String {
    let mut parts = Vec::new();

    // Hot stable context
    let hot_context = String::new(); // TODO: Fix cyclic dependency - cozmio_consolidation::get_hot_context();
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
    // TODO: Fix cyclic dependency - cozmio_consolidation::open_memory_db()
    // Temporarily disabled due to cyclic dependency
    /*
    if let Ok(db) = cozmio_consolidation::open_memory_db() {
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
    */

    if parts.is_empty() {
        "（记忆为空，尚未积累任何上下文）".to_string()
    } else {
        parts.join("\n\n")
    }
}
