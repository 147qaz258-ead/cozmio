//! Tauri command stubs.
//!
//! These functions were `#[tauri::command]` in src-tauri. In the independent
//! context crate they are plain `pub fn`. The `runtime::config` and
//! `reqwest::blocking` dependencies are not available here; the commands
//! are stubbed until the integration layer wires them back up.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use serde_json::Value;

/// List available models from Ollama.
///
/// TODO: rewire through the integration layer when the context crate is
/// connected to the tauri runtime.
#[tauri::command]
pub fn list_models() -> Result<Vec<String>, String> {
    Err("list_models: not available outside tauri runtime".to_string())
}

/// List available models from cloud API (OpenAI-compatible endpoint).
///
/// TODO: rewire through the integration layer.
#[tauri::command]
pub fn list_cloud_models() -> Result<Vec<String>, String> {
    Err("list_cloud_models: not available outside tauri runtime".to_string())
}

/// Return the effective model route snapshot for one agent key.
///
/// TODO: rewire through the integration layer.
#[tauri::command]
pub fn get_agent_route_snapshot(
    agent_key: String,
) -> Result<crate::model_route::AgentRouteSnapshot, String> {
    let config = load_runtime_route_config()?;
    Ok(crate::model_route::resolve_agent_route_snapshot(
        &config, &agent_key,
    ))
}

fn runtime_config_path() -> Result<PathBuf, String> {
    let data_dir =
        dirs::data_local_dir().ok_or_else(|| "Could not find local data directory".to_string())?;
    Ok(data_dir.join("cozmio").join("cozmio.json"))
}

fn load_runtime_route_config() -> Result<crate::config::Config, String> {
    let path = runtime_config_path()?;
    if !path.exists() {
        return Ok(crate::config::Config::default());
    }
    let content =
        fs::read_to_string(&path).map_err(|e| format!("Failed to read cozmio.json: {}", e))?;
    let value: Value =
        serde_json::from_str(&content).map_err(|e| format!("Failed to parse cozmio.json: {}", e))?;
    Ok(config_from_runtime_json(&value))
}

fn config_from_runtime_json(value: &Value) -> crate::config::Config {
    let mut config = crate::config::Config::default();
    let models = value.get("models").and_then(Value::as_object);
    if let Some(models) = models {
        config.providers = models
            .get("providers")
            .cloned()
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        config.model_routes = models
            .get("routes")
            .cloned()
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
    }

    let agents = value.get("agents").and_then(Value::as_object);
    if let Some(agents) = agents {
        config.agent_routes.routes = agents
            .get("routes")
            .cloned()
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_else(HashMap::new);
        config.agent_routes.default_route = agents
            .get("default_route")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned);
    }

    config
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_from_runtime_json_maps_route_sections() {
        let value = serde_json::json!({
            "models": {
                "providers": {
                    "local_ollama": {
                        "provider_type": "ollama",
                        "endpoint": "http://127.0.0.1:11434",
                        "api_key_env": null
                    }
                },
                "routes": {
                    "local_vision": {
                        "provider": "local_ollama",
                        "model": "qwen3-vl:4b",
                        "timeout_secs": 600
                    }
                },
                "default_route": "local_vision"
            },
            "agents": {
                "routes": {
                    "recall_agent": "local_vision"
                },
                "default_route": "local_vision"
            }
        });

        let config = config_from_runtime_json(&value);
        let snapshot = crate::model_route::resolve_agent_route_snapshot(&config, "recall_agent");
        assert_eq!(snapshot.status, "green");
        assert_eq!(snapshot.route_key.as_deref(), Some("local_vision"));
        assert_eq!(snapshot.provider_key.as_deref(), Some("local_ollama"));
    }
}
