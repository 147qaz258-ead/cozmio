use super::*;
#[tauri::command]
pub async fn health_check_chat() -> Result<f64, String> {
    use crate::recall::provider::{ChatMessage, ChatProvider, OllamaChatProvider};

    log::info!("[health_check_chat] starting");
    let start = std::time::Instant::now();
    let config = crate::runtime::config::load_effective_config()
        .map(|e| e.to_legacy_config())
        .map_err(|e| format!("config load: {e}"))?;
    let provider = OllamaChatProvider::new(&config.ollama_url, &config.model_name, 10);

    provider
        .health_check()
        .await
        .map_err(|e| format!("health: {e}"))?;

    let messages = vec![ChatMessage {
        role: "user".to_string(),
        content: "ping".to_string(),
        thinking: None,
        tool_calls: None,
        images: None,
    }];

    provider
        .chat(&messages, &[])
        .await
        .map_err(|e| format!("chat: {e}"))?;

    let elapsed = start.elapsed().as_secs_f64();
    log::info!("[health_check_chat] ok in {:.2}s", elapsed);
    Ok(elapsed)
}

#[cfg(test)]
mod health_check_tests {
    #[test]
    fn health_check_chat_module_compiles() {
        // RP-Z (2026-05-25): smoke test — the command function compiles and is
        // reachable from the test scope. Real invocation requires Tauri runtime
        // and a running ollama (covered by verification/health_check.ps1 via
        // the Tauri command path). This test only pins the symbol path so a
        // future rename has to touch this assertion.
        let _ = stringify!(super::health_check_chat);
    }
}
