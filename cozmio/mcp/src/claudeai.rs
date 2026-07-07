//! Claude.ai proxy MCP server configuration fetcher.
//!
//! Fetches MCP server configurations from Claude.ai org configs.
//! Results are memoized for the session lifetime (fetch once per CLI session).

use once_cell::sync::Lazy;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use thiserror::Error;
use tracing::debug;

use super::normalization::normalize_name_for_mcp;

/// Configuration scope for an MCP server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConfigScope {
    Local,
    User,
    Project,
    Dynamic,
    Enterprise,
    Claudeai,
    Managed,
}

/// A Claude.ai proxy MCP server configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClaudeAiProxyConfig {
    #[serde(rename = "type")]
    pub config_type: String,
    pub url: String,
    pub id: String,
    pub scope: ConfigScope,
}

impl ClaudeAiProxyConfig {
    pub fn claudeai_proxy(url: String, id: String) -> Self {
        Self {
            config_type: "claudeai-proxy".to_string(),
            url,
            id,
            scope: ConfigScope::Claudeai,
        }
    }
}

/// A scoped MCP server configuration (claude.ai variant).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScopedMcpServerConfig {
    #[serde(flatten)]
    pub inner: ClaudeAiProxyConfig,
}

const FETCH_TIMEOUT_MS: u64 = 5000;
const MCP_SERVERS_BETA_HEADER: &str = "mcp-servers-2025-12-04";

/// Errors for Claude.ai MCP operations.
#[derive(Debug, Error)]
pub enum ClaudeAiMcpError {
    #[error("Disabled via env var")]
    DisabledEnvVar,
    #[error("No access token")]
    NoAccessToken,
    #[error("Missing user:mcp_servers scope")]
    MissingScope,
    #[error("HTTP request failed: {0}")]
    HttpError(#[from] reqwest::Error),
    #[error("Cache error: {0}")]
    CacheError(String),
}

/// A single MCP server from the Claude.ai API.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClaudeAiMcpServer {
    #[serde(rename = "type")]
    pub server_type: String,
    pub id: String,
    pub display_name: String,
    pub url: String,
    pub created_at: String,
}

/// Paginated response from the Claude.ai MCP servers API.
#[derive(Debug, Deserialize)]
pub struct ClaudeAiMcpServersResponse {
    pub data: Vec<ClaudeAiMcpServer>,
    pub has_more: bool,
    pub next_page: Option<String>,
}

/// OAuth tokens for Claude.ai API access.
#[derive(Debug, Clone)]
pub struct ClaudeAiOAuthTokens {
    pub access_token: String,
    pub scopes: Vec<String>,
}

/// Configuration needed to fetch Claude.ai MCP servers.
#[derive(Debug, Clone)]
pub struct ClaudeAiConfig {
    pub base_api_url: String,
    pub enabled: bool,
    pub tokens: Option<ClaudeAiOAuthTokens>,
}

/// Memoized cache for Claude.ai MCP server configs.
static CONFIG_CACHE: Lazy<Mutex<Option<HashMap<String, ScopedMcpServerConfig>>>> =
    Lazy::new(|| Mutex::new(None));

/// Fetches MCP server configurations from Claude.ai org configs.
///
/// Results are memoized for the session lifetime (fetch once per CLI session).
/// Returns an empty map if the user is not eligible or on any error.
pub async fn fetch_claude_ai_mcp_configs(
    config: &ClaudeAiConfig,
) -> Result<HashMap<String, ScopedMcpServerConfig>, ClaudeAiMcpError> {
    // Check memoized cache first.
    {
        let cache = CONFIG_CACHE
            .lock()
            .map_err(|e| ClaudeAiMcpError::CacheError(e.to_string()))?;
        if cache.is_some() {
            return Ok(cache.clone().unwrap());
        }
    }

    // Eligibility checks.
    if !config.enabled {
        debug!("[claudeai-mcp] Disabled via env var");
        return Err(ClaudeAiMcpError::DisabledEnvVar);
    }

    let tokens = match &config.tokens {
        Some(t) if !t.access_token.is_empty() => t,
        _ => {
            debug!("[claudeai-mcp] No access token");
            return Err(ClaudeAiMcpError::NoAccessToken);
        }
    };

    if !tokens.scopes.iter().any(|s| s == "user:mcp_servers") {
        debug!(
            scopes = ?tokens.scopes,
            "[claudeai-mcp] Missing user:mcp_servers scope"
        );
        return Err(ClaudeAiMcpError::MissingScope);
    }

    let url = format!("{}/v1/mcp_servers?limit=1000", config.base_api_url);
    debug!(url = %url, "[claudeai-mcp] Fetching from API");

    let client = Client::builder()
        .timeout(std::time::Duration::from_millis(FETCH_TIMEOUT_MS))
        .build()?;

    let response: ClaudeAiMcpServersResponse = client
        .get(&url)
        .header("Authorization", format!("Bearer {}", tokens.access_token))
        .header("Content-Type", "application/json")
        .header("anthropic-beta", MCP_SERVERS_BETA_HEADER)
        .header("anthropic-version", "2023-06-01")
        .send()
        .await?
        .json()
        .await?;

    let configs = build_server_configs(&response.data);
    debug!(count = configs.len(), "[claudeai-mcp] Fetched servers");

    // Store in cache.
    {
        let mut cache = CONFIG_CACHE
            .lock()
            .map_err(|e| ClaudeAiMcpError::CacheError(e.to_string()))?;
        *cache = Some(configs.clone());
    }

    Ok(configs)
}

/// Build the server config map from API response data, handling name collisions.
fn build_server_configs(servers: &[ClaudeAiMcpServer]) -> HashMap<String, ScopedMcpServerConfig> {
    let mut configs = HashMap::new();
    let mut used_normalized_names = HashSet::new();

    for server in servers {
        let base_name = format!("claude.ai {}", server.display_name);

        // Try without suffix first, then increment until we find an unused normalized name.
        let mut final_name = base_name.clone();
        let mut final_normalized = normalize_name_for_mcp(&final_name);
        let mut count = 1;
        while used_normalized_names.contains(&final_normalized) {
            count += 1;
            final_name = format!("{} ({})", base_name, count);
            final_normalized = normalize_name_for_mcp(&final_name);
        }
        used_normalized_names.insert(final_normalized);

        configs.insert(
            final_name,
            ScopedMcpServerConfig {
                inner: ClaudeAiProxyConfig::claudeai_proxy(server.url.clone(), server.id.clone()),
            },
        );
    }

    configs
}

/// Clears the memoized cache for Claude.ai MCP server configs.
/// Call this after login so the next fetch will use the new auth tokens.
pub fn clear_claude_ai_mcp_configs_cache() {
    if let Ok(mut cache) = CONFIG_CACHE.lock() {
        *cache = None;
    }
}

/// Record that a claude.ai connector successfully connected. Idempotent.
///
/// Gates the "N connectors unavailable/need auth" startup notifications.
pub fn mark_claude_ai_mcp_connected(ever_connected: &mut Vec<String>, name: &str) -> bool {
    if ever_connected.iter().any(|n| n == name) {
        return false;
    }
    ever_connected.push(name.to_string());
    true
}

/// Check if a claude.ai connector has ever successfully connected.
pub fn has_claude_ai_mcp_ever_connected(ever_connected: &[String], name: &str) -> bool {
    ever_connected.iter().any(|n| n == name)
}
