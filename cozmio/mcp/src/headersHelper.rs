//! Helpers for obtaining MCP server headers (static + dynamic via headersHelper scripts).

use log::{debug, error, warn};
use serde_json::Value;
use std::collections::HashMap;
use std::process::Stdio;
use tokio::process::Command;

/// Feedback channel constant — replaces the TypeScript MACRO.FEEDBACK_CHANNEL reference.
const FEEDBACK_CHANNEL: &str = "https://github.com/anthropics/claude-code/issues";

/// Configuration scope for an MCP server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigScope {
    Local,
    User,
    Project,
    Dynamic,
    Enterprise,
    ClaudeAi,
    Managed,
}

/// Common config fields shared by SSE / HTTP / WebSocket server configs.
#[derive(Debug, Clone)]
pub struct NetworkServerConfig {
    pub url: String,
    pub headers: Option<HashMap<String, String>>,
    pub headers_helper: Option<String>,
    pub scope: Option<ConfigScope>,
}

/// Check if the MCP server config comes from project or local settings.
/// This is important for security checks.
fn is_mcp_server_from_project_or_local_settings(scope: Option<&ConfigScope>) -> bool {
    matches!(scope, Some(ConfigScope::Project) | Some(ConfigScope::Local))
}

/// Get dynamic headers for an MCP server using the headersHelper script.
///
/// Returns `None` if no helper is configured or if execution fails.
/// Dynamic headers override static headers when both are present.
pub async fn get_mcp_headers_from_helper(
    server_name: &str,
    config: &NetworkServerConfig,
    is_non_interactive: bool,
    has_trust: bool,
) -> Option<HashMap<String, String>> {
    if config.headers_helper.is_none() {
        return None;
    }

    let helper_path = config.headers_helper.as_ref().expect("checked above");

    // Security check for project/local settings.
    // Skip trust check in non-interactive mode (e.g., CI/CD, automation).
    if is_mcp_server_from_project_or_local_settings(config.scope.as_ref()) && !is_non_interactive {
        if !has_trust {
            warn!(
                "Security: headersHelper for MCP server '{}' executed before \
                 workspace trust is confirmed. If you see this message, post in {}.",
                server_name, FEEDBACK_CHANNEL
            );
            return None;
        }
    }

    match execute_helper(helper_path, server_name, &config.url).await {
        Ok(headers) => {
            debug!(
                "Successfully retrieved {} headers from headersHelper for '{}'",
                headers.len(),
                server_name
            );
            Some(headers)
        }
        Err(e) => {
            error!(
                "Error getting MCP headers from headersHelper for server '{}': {}",
                server_name, e
            );
            // Return None instead of throwing to avoid blocking the connection
            None
        }
    }
}

/// Execute the headersHelper script and parse its JSON output.
///
/// Passes `CLAUDE_CODE_MCP_SERVER_NAME` and `CLAUDE_CODE_MCP_SERVER_URL` as
/// environment variables so one helper script can serve multiple MCP servers
/// (git credential-helper style).
async fn execute_helper(
    helper_path: &str,
    server_name: &str,
    server_url: &str,
) -> Result<HashMap<String, String>, String> {
    let output = Command::new(helper_path)
        .env("CLAUDE_CODE_MCP_SERVER_NAME", server_name)
        .env("CLAUDE_CODE_MCP_SERVER_URL", server_url)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .await
        .map_err(|e| format!("Failed to execute headersHelper '{}': {}", helper_path, e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "headersHelper '{}' exited with status {}: {}",
            helper_path,
            output.status,
            stderr.trim()
        ));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let trimmed = stdout.trim();

    if trimmed.is_empty() {
        return Err(format!(
            "headersHelper '{}' did not return any output",
            helper_path
        ));
    }

    let parsed: Value = serde_json::from_str(trimmed)
        .map_err(|e| format!("headersHelper output is not valid JSON: {}", e))?;

    let map = parsed.as_object().ok_or_else(|| {
        "headersHelper must return a JSON object with string key-value pairs".to_string()
    })?;

    let mut headers = HashMap::new();
    for (key, value) in map {
        let val_str = value.as_str().ok_or_else(|| {
            format!(
                "headersHelper returned non-string value for key \"{}\"",
                key
            )
        })?;
        headers.insert(key.clone(), val_str.to_string());
    }

    Ok(headers)
}

/// Get combined headers for an MCP server (static + dynamic).
///
/// Dynamic headers override static headers if both are present.
pub async fn get_mcp_server_headers(
    server_name: &str,
    config: &NetworkServerConfig,
    is_non_interactive: bool,
    has_trust: bool,
) -> HashMap<String, String> {
    let mut combined = config.headers.clone().unwrap_or_default();

    if let Some(dynamic_headers) =
        get_mcp_headers_from_helper(server_name, config, is_non_interactive, has_trust).await
    {
        // Dynamic headers override static headers if both are present
        combined.extend(dynamic_headers);
    }

    combined
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_mcp_server_from_project_or_local_settings() {
        assert!(is_mcp_server_from_project_or_local_settings(Some(
            &ConfigScope::Project
        )));
        assert!(is_mcp_server_from_project_or_local_settings(Some(
            &ConfigScope::Local
        )));
        assert!(!is_mcp_server_from_project_or_local_settings(Some(
            &ConfigScope::User
        )));
        assert!(!is_mcp_server_from_project_or_local_settings(None));
    }

    #[test]
    fn test_get_mcp_server_headers_static_only() {
        let config = NetworkServerConfig {
            url: "http://example.com".to_string(),
            headers: Some(HashMap::from([(
                "Authorization".to_string(),
                "Bearer token".to_string(),
            )])),
            headers_helper: None,
            scope: None,
        };

        let rt = tokio::runtime::Runtime::new().unwrap();
        let headers = rt.block_on(get_mcp_server_headers("test", &config, false, false));
        assert_eq!(headers.get("Authorization").unwrap(), "Bearer token");
    }
}
