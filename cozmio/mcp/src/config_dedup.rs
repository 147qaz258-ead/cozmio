//! MCP server deduplication: CCR proxy URL unwrapping, signature computation,
//! and content-based duplicate filtering for plugin and claude.ai servers.

use crate::types::{McpServerConfig, ScopedMcpServerConfig};
use serde_json;
use std::collections::HashMap;
use tracing::debug;

// ---------------------------------------------------------------------------
// CCR proxy URL unwrapping
// ---------------------------------------------------------------------------

/// CCR proxy URL path markers. In remote sessions, claude.ai connectors arrive
/// via --mcp-config with URLs rewritten to route through the CCR/session-ingress
/// SHTTP proxy. The original vendor URL is preserved in the mcp_url query param
/// so the proxy knows where to forward.
const CCR_PROXY_PATH_MARKERS: &[&str] = &["/v2/session_ingress/shttp/mcp/", "/v2/ccr-sessions/"];

/// If the URL is a CCR proxy URL, extract the original vendor URL from the
/// `mcp_url` query parameter. Otherwise return the URL unchanged. This lets
/// signature-based dedup match a plugin's raw vendor URL against a connector's
/// rewritten proxy URL when both point at the same MCP server.
pub fn unwrap_ccr_proxy_url(url: &str) -> String {
    if !CCR_PROXY_PATH_MARKERS.iter().any(|m| url.contains(m)) {
        return url.to_string();
    }
    match url::Url::parse(url) {
        Ok(parsed) => match parsed.query_pairs().find(|(k, _)| k == "mcp_url") {
            Some((_, original)) => original.into_owned(),
            None => url.to_string(),
        },
        Err(_) => url.to_string(),
    }
}

// ---------------------------------------------------------------------------
// Server signature helpers
// ---------------------------------------------------------------------------

/// Extract command array from server config (stdio servers only).
/// Returns `None` for non-stdio servers.
pub fn get_server_command_array(config: &McpServerConfig) -> Option<Vec<String>> {
    match config {
        McpServerConfig::Stdio(stdio) => {
            let mut cmd = vec![stdio.command.clone()];
            cmd.extend(stdio.args.iter().cloned());
            Some(cmd)
        }
        _ => None,
    }
}

/// Check if two command arrays match exactly.
pub fn command_arrays_match(a: &[String], b: &[String]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b.iter()).all(|(x, y)| x == y)
}

/// Extract URL from server config (remote servers only).
/// Returns `None` for stdio/sdk servers.
pub fn get_server_url(config: &McpServerConfig) -> Option<&str> {
    config.url()
}

/// Compute a dedup signature for an MCP server config.
///
/// Two configs with the same signature are considered "the same server" for
/// plugin deduplication. Ignores env (plugins always inject CLAUDE_PLUGIN_ROOT)
/// and headers (same URL = same server regardless of auth).
/// Returns `None` only for configs with neither command nor url (sdk type).
pub fn get_mcp_server_signature(config: &McpServerConfig) -> Option<String> {
    if let Some(cmd) = get_server_command_array(config) {
        return Some(format!(
            "stdio:{}",
            serde_json::to_string(&cmd).unwrap_or_default()
        ));
    }
    if let Some(url) = get_server_url(config) {
        return Some(format!("url:{}", unwrap_ccr_proxy_url(url)));
    }
    None
}

// ---------------------------------------------------------------------------
// Dedup result types
// ---------------------------------------------------------------------------

/// Record of a server that was suppressed during dedup.
#[derive(Debug, Clone)]
pub struct DedupSuppressed {
    pub name: String,
    pub duplicate_of: String,
}

/// Result of dedup operation: surviving servers and suppressed entries.
#[derive(Debug, Clone)]
pub struct DedupResult {
    pub servers: HashMap<String, ScopedMcpServerConfig>,
    pub suppressed: Vec<DedupSuppressed>,
}

// ---------------------------------------------------------------------------
// Plugin dedup
// ---------------------------------------------------------------------------

/// Filter plugin MCP servers, dropping any whose signature matches a
/// manually-configured server or an earlier-loaded plugin server.
/// Manual wins over plugin; between plugins, first-loaded wins.
///
/// Plugin servers are namespaced `plugin:name:server` so they never key-collide
/// with manual servers in the merge — this content-based check catches the case
/// where both actually launch the same underlying process/connection.
pub fn dedup_plugin_mcp_servers(
    plugin_servers: HashMap<String, ScopedMcpServerConfig>,
    manual_servers: HashMap<String, ScopedMcpServerConfig>,
) -> DedupResult {
    // Map signature -> server name so we can report which server a dup matches
    let mut manual_sigs: HashMap<String, String> = HashMap::new();
    for (name, config) in &manual_servers {
        if let Some(sig) = get_mcp_server_signature(&config.config) {
            manual_sigs.entry(sig).or_insert_with(|| name.clone());
        }
    }

    let mut servers: HashMap<String, ScopedMcpServerConfig> = HashMap::new();
    let mut suppressed: Vec<DedupSuppressed> = Vec::new();
    let mut seen_plugin_sigs: HashMap<String, String> = HashMap::new();

    for (name, config) in plugin_servers {
        let sig = get_mcp_server_signature(&config.config);
        if sig.is_none() {
            servers.insert(name, config);
            continue;
        }
        let sig = sig.unwrap_or_default();

        if let Some(manual_dup) = manual_sigs.get(&sig) {
            debug!(
                "Suppressing plugin MCP server \"{}\": duplicates manually-configured \"{}\"",
                name, manual_dup
            );
            suppressed.push(DedupSuppressed {
                name,
                duplicate_of: manual_dup.clone(),
            });
            continue;
        }
        if let Some(plugin_dup) = seen_plugin_sigs.get(&sig) {
            debug!(
                "Suppressing plugin MCP server \"{}\": duplicates earlier plugin server \"{}\"",
                name, plugin_dup
            );
            suppressed.push(DedupSuppressed {
                name,
                duplicate_of: plugin_dup.clone(),
            });
            continue;
        }
        seen_plugin_sigs.insert(sig, name.clone());
        servers.insert(name, config);
    }

    DedupResult {
        servers,
        suppressed,
    }
}

// ---------------------------------------------------------------------------
// Claude.ai connector dedup
// ---------------------------------------------------------------------------

/// Filter claude.ai connectors, dropping any whose signature matches an enabled
/// manually-configured server. Manual wins: a user who wrote .mcp.json or ran
/// `claude mcp add` expressed higher intent than a connector toggled in the web UI.
///
/// Connector keys are `claude.ai <DisplayName>` so they never key-collide with
/// manual servers in the merge — this content-based check catches the case where
/// both point at the same underlying URL.
///
/// Only enabled manual servers count as dedup targets — a disabled manual server
/// mustn't suppress its connector twin, or neither runs.
///
/// `is_server_disabled_fn` is a closure that checks whether a given server name
/// is disabled. This decouples this module from the project-config read.
pub fn dedup_claude_ai_mcp_servers(
    claude_ai_servers: HashMap<String, ScopedMcpServerConfig>,
    manual_servers: HashMap<String, ScopedMcpServerConfig>,
    is_server_disabled_fn: impl Fn(&str) -> bool,
) -> DedupResult {
    let mut manual_sigs: HashMap<String, String> = HashMap::new();
    for (name, config) in &manual_servers {
        if is_server_disabled_fn(name) {
            continue;
        }
        if let Some(sig) = get_mcp_server_signature(&config.config) {
            manual_sigs.entry(sig).or_insert_with(|| name.clone());
        }
    }

    let mut servers: HashMap<String, ScopedMcpServerConfig> = HashMap::new();
    let mut suppressed: Vec<DedupSuppressed> = Vec::new();

    for (name, config) in claude_ai_servers {
        if let Some(sig) = get_mcp_server_signature(&config.config) {
            if let Some(manual_dup) = manual_sigs.get(&sig) {
                debug!(
                    "Suppressing claude.ai connector \"{}\": duplicates manually-configured \"{}\"",
                    name, manual_dup
                );
                suppressed.push(DedupSuppressed {
                    name,
                    duplicate_of: manual_dup.clone(),
                });
                continue;
            }
        }
        servers.insert(name, config);
    }

    DedupResult {
        servers,
        suppressed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{ConfigScope, McpStdioServerConfig};

    fn make_stdio_config(command: &str, args: Vec<&str>) -> ScopedMcpServerConfig {
        ScopedMcpServerConfig {
            config: McpServerConfig::Stdio(McpStdioServerConfig {
                command: command.to_string(),
                args: args.into_iter().map(String::from).collect(),
                env: None,
            }),
            scope: ConfigScope::User,
            plugin_source: None,
        }
    }

    #[test]
    fn test_unwrap_ccr_proxy_url_no_marker() {
        assert_eq!(
            unwrap_ccr_proxy_url("https://example.com/api"),
            "https://example.com/api"
        );
    }

    #[test]
    fn test_unwrap_ccr_proxy_url_with_marker() {
        let url = "https://proxy.example.com/v2/session_ingress/shttp/mcp/abc?mcp_url=https%3A%2F%2Freal.server.com%2Fapi";
        assert_eq!(unwrap_ccr_proxy_url(url), "https://real.server.com/api");
    }

    #[test]
    fn test_get_mcp_server_signature_stdio() {
        let config = McpServerConfig::Stdio(McpStdioServerConfig {
            command: "npx".to_string(),
            args: vec!["-y".to_string(), "my-server".to_string()],
            env: None,
        });
        let sig = get_mcp_server_signature(&config);
        assert!(sig.is_some());
        assert!(sig.unwrap().starts_with("stdio:"));
    }

    #[test]
    fn test_dedup_plugin_mcp_servers() {
        let manual = {
            let mut m = HashMap::new();
            m.insert(
                "my-server".to_string(),
                make_stdio_config("npx", vec!["my-server"]),
            );
            m
        };
        let plugin = {
            let mut m = HashMap::new();
            m.insert(
                "plugin:my-plugin:my-server".to_string(),
                make_stdio_config("npx", vec!["my-server"]),
            );
            m
        };
        let result = dedup_plugin_mcp_servers(plugin, manual);
        assert!(result.servers.is_empty());
        assert_eq!(result.suppressed.len(), 1);
        assert_eq!(result.suppressed[0].duplicate_of, "my-server");
    }
}
