//! MCP configuration loading and management.
//!
//! Loads MCP server configs from settings.json (global + project),
//! resolves transport parameters, and provides the merged config
//! for the connection manager.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

use super::types::{ConfigScope, McpServerConfig, ScopedMcpServerConfig};

// ---------------------------------------------------------------------------
// Configuration structs
// ---------------------------------------------------------------------------

/// Full MCP configuration: all servers from all scopes, merged.
#[derive(Debug, Clone, Default)]
pub struct McpConfig {
    /// Server name → scoped config
    pub servers: HashMap<String, ScopedMcpServerConfig>,
    /// Whether MCP is globally enabled
    pub enabled: bool,
}

/// Settings JSON structure for MCP servers section.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpSettingsJson {
    #[serde(default)]
    pub mcp_servers: HashMap<String, McpServerConfig>,
}

// ---------------------------------------------------------------------------
// Config loading
// ---------------------------------------------------------------------------

/// Load MCP config from global + project settings.
pub async fn load_mcp_config(
    global_settings_path: &PathBuf,
    project_settings_path: &PathBuf,
) -> Result<McpConfig, McpConfigError> {
    let mut config = McpConfig::default();

    // Load global settings
    if let Ok(global) = load_settings_file(global_settings_path) {
        for (name, server) in global.mcp_servers {
            config.servers.insert(
                name,
                ScopedMcpServerConfig {
                    config: server,
                    scope: ConfigScope::User,
                    plugin_source: None,
                },
            );
        }
    }

    // Load project settings (override global)
    if let Ok(project) = load_settings_file(project_settings_path) {
        for (name, server) in project.mcp_servers {
            config.servers.insert(
                name,
                ScopedMcpServerConfig {
                    config: server,
                    scope: ConfigScope::Project,
                    plugin_source: None,
                },
            );
        }
    }

    Ok(config)
}

/// Load a single settings file.
fn load_settings_file(path: &PathBuf) -> Result<McpSettingsJson, McpConfigError> {
    if !path.exists() {
        return Ok(McpSettingsJson::default());
    }
    let content = std::fs::read_to_string(path).map_err(|e| McpConfigError::Io(e.to_string()))?;
    let settings: McpSettingsJson =
        serde_json::from_str(&content).map_err(|e| McpConfigError::Parse(e.to_string()))?;
    Ok(settings)
}

/// Expand environment variables in server config fields.
pub fn expand_env_vars(config: &mut McpServerConfig) {
    match config {
        McpServerConfig::Stdio(stdio_cfg) => {
            stdio_cfg.command = expand_env_vars_in_string(&stdio_cfg.command);
            for arg in stdio_cfg.args.iter_mut() {
                *arg = expand_env_vars_in_string(arg);
            }
            if let Some(env) = &mut stdio_cfg.env {
                for (_key, val) in env.iter_mut() {
                    *val = expand_env_vars_in_string(val);
                }
            }
        }
        McpServerConfig::Sse(sse_cfg) => {
            sse_cfg.url = expand_env_vars_in_string(&sse_cfg.url);
        }
        McpServerConfig::SseIde(sse_ide_cfg) => {
            sse_ide_cfg.url = expand_env_vars_in_string(&sse_ide_cfg.url);
        }
        McpServerConfig::WsIde(ws_ide_cfg) => {
            ws_ide_cfg.url = expand_env_vars_in_string(&ws_ide_cfg.url);
        }
        McpServerConfig::Http(http_cfg) => {
            http_cfg.url = expand_env_vars_in_string(&http_cfg.url);
        }
        McpServerConfig::Ws(ws_cfg) => {
            ws_cfg.url = expand_env_vars_in_string(&ws_cfg.url);
        }
        McpServerConfig::Sdk(_) | McpServerConfig::ClaudeaiProxy(_) => {}
    }
}

/// Expand `$VAR` and `${VAR}` in a string using environment variables.
fn expand_env_vars_in_string(s: &str) -> String {
    // Simple expansion: replace $VAR and ${VAR} with env var values
    // TODO: implement full expansion
    s.to_string()
}

/// Get the path to the managed (enterprise) MCP configuration file.
pub fn get_enterprise_mcp_file_path(managed_dir: &PathBuf) -> PathBuf {
    managed_dir.join("managed-mcp.json")
}

/// Add scope to a map of server configs.
pub fn add_scope_to_servers(
    servers: HashMap<String, McpServerConfig>,
    scope: ConfigScope,
) -> HashMap<String, ScopedMcpServerConfig> {
    servers
        .into_iter()
        .map(|(name, config)| {
            (
                name,
                ScopedMcpServerConfig {
                    config,
                    scope: scope.clone(),
                    plugin_source: None,
                },
            )
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

#[derive(Debug, thiserror::Error)]
pub enum McpConfigError {
    #[error("IO error: {0}")]
    Io(String),
    #[error("Parse error: {0}")]
    Parse(String),
    #[error("Validation error: {0}")]
    Validation(String),
    #[error("Server not found: {0}")]
    NotFound(String),
}
