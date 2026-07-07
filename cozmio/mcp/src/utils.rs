//! MCP utility functions: filtering, hashing, scope helpers, header parsing.

use crate::normalization::normalize_name_for_mcp;
use crate::types::{
    ConfigScope, McpServerConfig, McpServerConnection, ScopedMcpServerConfig, ServerResource,
};
use serde_json;
use sha2::{Digest, Sha256};
use std::collections::HashMap;

// ---------------------------------------------------------------------------
// Tool / command / resource filtering by server
// ---------------------------------------------------------------------------

/// Filter tool names belonging to a specific MCP server.
pub fn filter_tools_by_server<'a>(tools: &'a [String], server_name: &str) -> Vec<&'a String> {
    let prefix = format!("mcp__{}__", normalize_name_for_mcp(server_name));
    tools.iter().filter(|t| t.starts_with(&prefix)).collect()
}

/// True when a command name belongs to the given MCP server.
///
/// MCP prompts are named `mcp__<server>__<prompt>`.
/// MCP skills are named `<server>:<skill>`.
pub fn command_belongs_to_server(command_name: &str, server_name: &str) -> bool {
    if command_name.is_empty() {
        return false;
    }
    let normalized = normalize_name_for_mcp(server_name);
    command_name.starts_with(&format!("mcp__{normalized}__"))
        || command_name.starts_with(&format!("{normalized}:"))
}

/// Filter resources by MCP server name.
pub fn filter_resources_by_server<'a>(
    resources: &'a [ServerResource],
    server_name: &str,
) -> Vec<&'a ServerResource> {
    resources
        .iter()
        .filter(|r| r.server == server_name)
        .collect()
}

/// Remove tools belonging to a specific MCP server.
pub fn exclude_tools_by_server(tools: &[String], server_name: &str) -> Vec<String> {
    let prefix = format!("mcp__{}__", normalize_name_for_mcp(server_name));
    tools
        .iter()
        .filter(|t| !t.starts_with(&prefix))
        .cloned()
        .collect()
}

/// Remove commands belonging to a specific MCP server.
pub fn exclude_commands_by_server(commands: &[String], server_name: &str) -> Vec<String> {
    commands
        .iter()
        .filter(|c| !command_belongs_to_server(c, server_name))
        .cloned()
        .collect()
}

/// Remove resources belonging to a specific MCP server.
pub fn exclude_resources_by_server(
    resources: &HashMap<String, Vec<ServerResource>>,
    server_name: &str,
) -> HashMap<String, Vec<ServerResource>> {
    let mut result = resources.clone();
    result.remove(server_name);
    result
}

// ---------------------------------------------------------------------------
// Config hashing (for change detection)
// ---------------------------------------------------------------------------

/// Stable SHA-256 hash of an MCP server config, excluding `scope`.
/// Keys are sorted so `{a:1,b:2}` and `{b:2,a:1}` hash the same.
pub fn hash_mcp_config(config: &ScopedMcpServerConfig) -> String {
    // Serialize without scope.
    let mut value = serde_json::to_value(config).unwrap_or_default();
    if let Some(obj) = value.as_object_mut() {
        obj.remove("scope");
        // Sort keys for stable output.
        let sorted: serde_json::Map<String, serde_json::Value> = obj
            .keys()
            .collect::<Vec<_>>()
            .into_iter()
            .filter_map(|k| obj.get(k).map(|v| (k.clone(), v.clone())))
            .collect();
        *obj = sorted;
    }
    let stable = serde_json::to_string(&value).unwrap_or_default();
    let mut hasher = Sha256::new();
    hasher.update(stable.as_bytes());
    hex::encode(hasher.finalize()).chars().take(16).collect()
}

// ---------------------------------------------------------------------------
// Stale-client detection
// ---------------------------------------------------------------------------

/// Result of stale-client exclusion.
pub struct ExcludeStaleResult {
    pub clients: Vec<McpServerConnection>,
    pub tools: Vec<String>,
    pub commands: Vec<String>,
    pub resources: HashMap<String, Vec<ServerResource>>,
    pub stale: Vec<McpServerConnection>,
}

/// Identify and remove stale MCP clients whose config changed or whose scope
/// is `dynamic` and name is absent from the current configs.
pub fn exclude_stale_plugin_clients(
    clients: Vec<McpServerConnection>,
    tools: Vec<String>,
    commands: Vec<String>,
    resources: HashMap<String, Vec<ServerResource>>,
    configs: &HashMap<String, ScopedMcpServerConfig>,
) -> ExcludeStaleResult {
    // Collect stale names first (before consuming clients)
    let stale_names: Vec<String> = clients
        .iter()
        .filter(|c| {
            let fresh = configs.get(c.name());
            match fresh {
                None => c.config().scope == ConfigScope::Dynamic,
                Some(f) => hash_mcp_config(c.config()) != hash_mcp_config(f),
            }
        })
        .map(|c| c.name().to_string())
        .collect();

    if stale_names.is_empty() {
        return ExcludeStaleResult {
            clients,
            tools,
            commands,
            resources,
            stale: vec![],
        };
    }

    let mut filtered_tools = tools;
    let mut filtered_commands = commands;
    let mut filtered_resources = resources;

    for name in &stale_names {
        filtered_tools = exclude_tools_by_server(&filtered_tools, name);
        filtered_commands = exclude_commands_by_server(&filtered_commands, name);
        filtered_resources = exclude_resources_by_server(&filtered_resources, name);
    }

    // Partition clients into kept and stale
    let mut kept: Vec<McpServerConnection> = Vec::new();
    let mut stale_owned: Vec<McpServerConnection> = Vec::new();
    for c in clients {
        if stale_names.contains(&c.name().to_string()) {
            stale_owned.push(c);
        } else {
            kept.push(c);
        }
    }

    ExcludeStaleResult {
        clients: kept,
        tools: filtered_tools,
        commands: filtered_commands,
        resources: filtered_resources,
        stale: stale_owned,
    }
}

// ---------------------------------------------------------------------------
// MCP tool / command classification
// ---------------------------------------------------------------------------

/// Check if a tool name belongs to a specific MCP server.
pub fn is_tool_from_mcp_server(tool_name: &str, server_name: &str) -> bool {
    mcp_info_from_string(tool_name)
        .map(|(srv, _)| srv == server_name)
        .unwrap_or(false)
}

/// Check if a tool name belongs to any MCP server.
pub fn is_mcp_tool(tool_name: &str) -> bool {
    tool_name.starts_with("mcp__")
}

/// Check if a command name belongs to any MCP server.
pub fn is_mcp_command(command_name: &str) -> bool {
    command_name.starts_with("mcp__")
}

/// Parse `mcp__serverName__toolName` into (server, tool) parts.
/// Returns `None` if the string is not a valid MCP tool name.
/// Known limitation: server names containing `__` will be parsed incorrectly.
pub fn mcp_info_from_string(tool_string: &str) -> Option<(String, Option<String>)> {
    let parts: Vec<&str> = tool_string.split("__").collect();
    if parts.len() < 2 || parts[0] != "mcp" {
        return None;
    }
    let server_name = parts[1].to_string();
    let tool_name = if parts.len() > 2 {
        Some(parts[2..].join("__"))
    } else {
        None
    };
    Some((server_name, tool_name))
}

// ---------------------------------------------------------------------------
// Scope helpers
// ---------------------------------------------------------------------------

/// Human-readable description of where a config scope is stored.
pub fn describe_mcp_config_file_path(scope: &ConfigScope, cwd: &str, global_dir: &str) -> String {
    match scope {
        ConfigScope::User => global_dir.to_string(),
        ConfigScope::Project => format!("{cwd}/.mcp.json"),
        ConfigScope::Local => format!("{global_dir} [project: {cwd}]"),
        ConfigScope::Dynamic => "Dynamically configured".to_string(),
        ConfigScope::Enterprise => "Enterprise managed config".to_string(),
        ConfigScope::Claudeai => "claude.ai".to_string(),
        ConfigScope::Managed => "Managed config".to_string(),
    }
}

/// Human-readable label for a config scope.
pub fn scope_label(scope: &ConfigScope) -> &'static str {
    match scope {
        ConfigScope::Local => "Local config (private to you in this project)",
        ConfigScope::Project => "Project config (shared via .mcp.json)",
        ConfigScope::User => "User config (available in all your projects)",
        ConfigScope::Dynamic => "Dynamic config (from command line)",
        ConfigScope::Enterprise => "Enterprise config (managed by your organization)",
        ConfigScope::Claudeai => "claude.ai config",
        ConfigScope::Managed => "Managed config",
    }
}

/// Validate and return a `ConfigScope`, defaulting to `Local`.
pub fn ensure_config_scope(scope: Option<&str>) -> Result<ConfigScope, String> {
    let scope = scope.unwrap_or("local");
    serde_json::from_value(serde_json::Value::String(scope.to_string()))
        .map_err(|_| format!("Invalid scope: {scope}"))
}

/// Validate and return a user-facing transport type.
pub fn ensure_transport(transport: Option<&str>) -> Result<&'static str, String> {
    match transport.unwrap_or("stdio") {
        "stdio" => Ok("stdio"),
        "sse" => Ok("sse"),
        "http" => Ok("http"),
        other => Err(format!(
            "Invalid transport type: {other}. Must be one of: stdio, sse, http"
        )),
    }
}

// ---------------------------------------------------------------------------
// Header parsing
// ---------------------------------------------------------------------------

/// Parse `"Header-Name: value"` strings into a map.
pub fn parse_headers(header_array: &[String]) -> Result<HashMap<String, String>, String> {
    let mut headers = HashMap::new();
    for header in header_array {
        let colon_index = match header.find(':') {
            Some(i) => i,
            None => {
                return Err(format!(
                    "Invalid header format: \"{header}\". Expected format: \"Header-Name: value\""
                ))
            }
        };
        let key = header[..colon_index].trim().to_string();
        let value = header[colon_index + 1..].trim().to_string();
        if key.is_empty() {
            return Err(format!(
                "Invalid header: \"{header}\". Header name cannot be empty."
            ));
        }
        headers.insert(key, value);
    }
    Ok(headers)
}

// ---------------------------------------------------------------------------
// Logging-safe URL extraction
// ---------------------------------------------------------------------------

/// Extract the MCP server base URL (without query string) for analytics.
/// Query strings are stripped because they can contain access tokens.
/// Returns `None` for stdio/sdk servers or if URL parsing fails.
pub fn get_logging_safe_mcp_base_url(config: &McpServerConfig) -> Option<String> {
    let url = config.url()?;
    // Strip query params and trailing slash.
    match url::Url::parse(url) {
        Ok(mut parsed) => {
            parsed.set_query(None);
            let mut s = parsed.to_string();
            if s.ends_with('/') {
                s.pop();
            }
            Some(s)
        }
        Err(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_headers_valid() {
        let input = vec![
            "Content-Type: application/json".to_string(),
            "X-Custom: value".to_string(),
        ];
        let result = parse_headers(&input).unwrap();
        assert_eq!(result.get("Content-Type").unwrap(), "application/json");
        assert_eq!(result.get("X-Custom").unwrap(), "value");
    }

    #[test]
    fn test_parse_headers_invalid() {
        let input = vec!["NoColonHere".to_string()];
        assert!(parse_headers(&input).is_err());
    }

    #[test]
    fn test_mcp_info_from_string() {
        let (srv, tool) = mcp_info_from_string("mcp__github__create_issue").unwrap();
        assert_eq!(srv, "github");
        assert_eq!(tool.unwrap(), "create_issue");
    }

    #[test]
    fn test_mcp_info_non_mcp() {
        assert!(mcp_info_from_string("Write").is_none());
    }

    #[test]
    fn test_is_mcp_tool() {
        assert!(is_mcp_tool("mcp__server__tool"));
        assert!(!is_mcp_tool("Bash"));
    }

    #[test]
    fn test_normalize_and_filter() {
        let tools = vec![
            "mcp__my_server__tool1".to_string(),
            "mcp__other__tool2".to_string(),
            "Bash".to_string(),
        ];
        let filtered = filter_tools_by_server(&tools, "my_server");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0], "mcp__my_server__tool1");
    }
}
