//! `RemoteTrigger` tool: manage scheduled remote Claude Code agents.
//!
//! Calls the claude.ai CCR API using reqwest. Auth token is read from
//! cozmio.json remote_trigger config and added automatically as a
//! Bearer header — never exposed to the shell.

use std::fs;

use once_cell::sync::Lazy;
use serde::Serialize;
use serde_json::Value;

use crate::tool_def::required_str;
use crate::{ToolCapability, ToolContext, ToolDef, ToolError, ToolExecutionKind};

use super::prompt::{REMOTE_TRIGGER_SPEC, REMOTE_TRIGGER_TOOL_NAME};

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TriggerAction {
    List,
    Get,
    Create,
    Update,
    Run,
}

#[derive(Debug, Clone, Serialize)]
pub struct RemoteTriggerOutput {
    pub status: &'static str,
    pub action: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

// ---------------------------------------------------------------------------
// Config helpers
// ---------------------------------------------------------------------------

/// Read the remote_trigger configuration from cozmio.json.
fn read_remote_trigger_config(data_dir: &std::path::PathBuf) -> Result<Value, ToolError> {
    let config_path = data_dir.join("cozmio.json");
    if !config_path.exists() {
        return Ok(serde_json::json!({}));
    }
    let content = fs::read_to_string(&config_path).map_err(|e| {
        ToolError::new(
            "config_read_failed",
            format!("Failed to read cozmio.json: {}", e),
        )
    })?;
    let config: Value = serde_json::from_str(&content).map_err(|e| {
        ToolError::new(
            "config_parse_failed",
            format!("Failed to parse cozmio.json: {}", e),
        )
    })?;
    Ok(config
        .get("remote_trigger")
        .cloned()
        .unwrap_or(serde_json::json!({})))
}

/// Get the base URL from the remote_trigger config.
fn get_base_url(config: &Value) -> Result<String, ToolError> {
    config
        .get("base_url")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| {
            ToolError::new(
                "remote_trigger_not_configured",
                "remote_trigger.base_url not found in cozmio.json",
            )
        })
}

/// Get the auth token from the remote_trigger config.
fn get_auth_token(config: &Value) -> Result<String, ToolError> {
    config
        .get("auth_token")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| {
            ToolError::new(
                "remote_trigger_not_configured",
                "remote_trigger.auth_token not found in cozmio.json",
            )
        })
}

// ---------------------------------------------------------------------------
// HTTP client
// ---------------------------------------------------------------------------

/// Build a reqwest client with the auth token as Bearer header.
fn build_client(auth_token: &str) -> reqwest::Client {
    reqwest::Client::builder()
        .default_headers({
            let mut headers = reqwest::header::HeaderMap::new();
            if let Ok(val) =
                reqwest::header::HeaderValue::from_str(&format!("Bearer {}", auth_token))
            {
                headers.insert(reqwest::header::AUTHORIZATION, val);
            }
            headers.insert(
                reqwest::header::CONTENT_TYPE,
                reqwest::header::HeaderValue::from_static("application/json"),
            );
            headers
        })
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

/// Execute an HTTP request using tokio runtime.
fn execute_http_request(request: reqwest::RequestBuilder) -> Result<Value, ToolError> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| {
            ToolError::new(
                "runtime_error",
                format!("Failed to create tokio runtime: {}", e),
            )
        })?;

    rt.block_on(async {
        let response = request.send().await.map_err(|e| {
            ToolError::new(
                "remote_trigger_request_failed",
                format!("HTTP request failed: {}", e),
            )
        })?;

        let status = response.status();
        let body = response.text().await.map_err(|e| {
            ToolError::new(
                "remote_trigger_response_failed",
                format!("Failed to read response body: {}", e),
            )
        })?;

        if !status.is_success() {
            return Err(ToolError::new(
                "remote_trigger_http_error",
                format!("HTTP {} : {}", status, body),
            ));
        }

        // Try to parse as JSON; fall back to raw string.
        let json_val: Result<Value, _> = serde_json::from_str(&body);
        Ok(json_val.unwrap_or_else(|_| serde_json::json!({ "raw": body })))
    })
}

// ---------------------------------------------------------------------------
// Tool struct
// ---------------------------------------------------------------------------

pub struct RemoteTriggerTool;

impl ToolDef for RemoteTriggerTool {
    fn name(&self) -> &'static str {
        REMOTE_TRIGGER_TOOL_NAME
    }

    fn description(&self) -> &'static str {
        super::prompt::DESCRIPTION
    }

    fn spec(&self) -> &'static Lazy<Value> {
        &REMOTE_TRIGGER_SPEC
    }

    fn execution(&self) -> ToolExecutionKind {
        ToolExecutionKind::InProcess
    }

    fn capability(&self) -> ToolCapability {
        ToolCapability::Write
    }

    fn is_concurrency_safe(&self) -> bool {
        true
    }

    fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<Value, ToolError> {
        let action = required_str(args, "action")?;

        // Validate action.
        match action {
            "list" | "get" | "create" | "update" | "run" => {}
            _ => {
                return Err(ToolError::new(
                    "invalid_argument",
                    format!(
                        "Invalid action '{}'. Must be list, get, create, update, or run.",
                        action
                    ),
                ));
            }
        }

        let trigger_id = args.get("trigger_id").and_then(|v| v.as_str());

        // Validate required fields per action.
        match action {
            "get" | "update" | "run" if trigger_id.is_none() => {
                return Err(ToolError::new(
                    "invalid_argument",
                    format!("{} requires trigger_id", action),
                ));
            }
            "create" | "update" if args.get("body").is_none() => {
                return Err(ToolError::new(
                    "invalid_argument",
                    format!("{} requires body", action),
                ));
            }
            _ => {}
        }

        // Read configuration.
        let config = read_remote_trigger_config(&ctx.data_dir)?;
        let base_url = get_base_url(&config)?;
        let auth_token = get_auth_token(&config)?;
        let client = build_client(&auth_token);

        // Build and execute the HTTP request.
        let request = match action {
            "list" => client.get(&format!("{}/v1/code/triggers", base_url)),
            "get" => {
                let tid = trigger_id.expect("validated above");
                client.get(&format!("{}/v1/code/triggers/{}", base_url, tid))
            }
            "create" => {
                let body = args.get("body").expect("validated above").clone();
                client
                    .post(&format!("{}/v1/code/triggers", base_url))
                    .json(&body)
            }
            "update" => {
                let tid = trigger_id.expect("validated above");
                let body = args.get("body").expect("validated above").clone();
                client
                    .post(&format!("{}/v1/code/triggers/{}", base_url, tid))
                    .json(&body)
            }
            "run" => {
                let tid = trigger_id.expect("validated above");
                client.post(&format!("{}/v1/code/triggers/{}/run", base_url, tid))
            }
            _ => unreachable!("validated above"),
        };

        match execute_http_request(request) {
            Ok(result) => {
                let output = RemoteTriggerOutput {
                    status: "remote_trigger_success",
                    action: action.to_string(),
                    result: Some(result),
                    error: None,
                };
                serde_json::to_value(output)
                    .map_err(|e| ToolError::new("serialization_failed", e.to_string()))
            }
            Err(e) => {
                let output = RemoteTriggerOutput {
                    status: "remote_trigger_error",
                    action: action.to_string(),
                    result: None,
                    error: Some(e.message.clone()),
                };
                serde_json::to_value(output)
                    .map_err(|e2| ToolError::new("serialization_failed", e2.to_string()))
            }
        }
    }
}
