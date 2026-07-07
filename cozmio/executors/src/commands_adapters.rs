use super::*;

pub fn list_executor_adapters() -> Result<Vec<ExecutorAdapterInfo>, String> {
    Ok(refresh_executor_adapters()?.adapters)
}

pub fn refresh_executor_adapters() -> Result<ExecutorAdapterSnapshot, String> {
    let registry = ExecutorRegistry::default_registry();
    let facts = ExecutorRuntimeFacts {
        relay: RelayRuntimeFacts::default(),
        claude: ClaudeRuntimeFacts::default(),
    };
    Ok(registry.snapshot(facts))
}

pub fn control_executor_adapter(
    adapter_id: String,
    action: String,
) -> Result<ExecutorControlResult, String> {
    let adapter = adapter_id.trim().to_ascii_lowercase();
    let action_value = action.trim().to_ascii_lowercase();
    let snapshot = refresh_executor_adapters()?;
    let supported_actions = supported_actions_for_adapter(&adapter, &snapshot);

    Ok(ExecutorControlResult {
        adapter_id: adapter,
        action: action_value,
        accepted: false,
        status: String::from("unsupported"),
        detail: String::from(
            "No runtime consumer is registered for this adapter action in the current build",
        ),
        session_id: None,
        event_ref: None,
        process_ref: None,
        supported_actions,
    })
}

pub fn summon_executor_adapter(adapter_id: String) -> Result<ExecutorControlResult, String> {
    let adapter = adapter_id.trim().to_ascii_lowercase();
    let snapshot = refresh_executor_adapters()?;
    let supported_actions = supported_actions_for_adapter(&adapter, &snapshot);
    if !supported_actions.iter().any(|a| a == "summon") {
        let detail = "Adapter did not report a summon action in supported_actions";
        let event = crate::events::record_summon_event(&adapter, false, detail);
        return Ok(ExecutorControlResult {
            adapter_id: adapter,
            action: String::from("summon"),
            accepted: false,
            status: event.status,
            detail: detail.to_string(),
            session_id: event.session_id,
            event_ref: Some(format!("executor-event:{}", event.event_id)),
            process_ref: event.process_ref,
            supported_actions,
        });
    }
    let config = crate::DiscoveryConfig::default();
    let event_result = match adapter.as_str() {
        "codex" => crate::adapters::codex::summon(&config),
        "ollama" => crate::adapters::ollama::summon(&config),
        _ => Ok(
            crate::events::record_summon_event(
                &adapter,
                false,
                "No physical summon implementation is registered for this adapter",
            ),
        ),
    };
    let event = event_result.unwrap_or_else(|error| {
        crate::events::record_event(
            crate::types::ExecutorEvent {
                event_id: String::new(),
                adapter_id: adapter.clone(),
                event_kind: String::from("summon"),
                timestamp_ms: 0,
                process_ref: None,
                session_id: None,
                status: String::from("failed"),
                detail: Some(error),
                artifact_ref: None,
            },
        )
    });
    let accepted = matches!(event.status.as_str(), "started" | "connected" | "accepted");
    let detail = event.detail.clone().unwrap_or_default();
    Ok(ExecutorControlResult {
        adapter_id: adapter,
        action: String::from("summon"),
        accepted,
        status: event.status,
        detail,
        session_id: event.session_id,
        event_ref: Some(format!("executor-event:{}", event.event_id)),
        process_ref: event.process_ref,
        supported_actions,
    })
}
