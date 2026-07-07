//! Official MCP registry URL lookup.
//!
//! Fetches the list of official MCP server URLs from the Anthropic registry
//! and provides a fast `is_official_mcp_url` check.

use log::{debug, error};
use once_cell::sync::Lazy;
use reqwest::Client;
use std::collections::HashSet;
use std::sync::RwLock;

/// Registry API endpoint for official MCP servers.
const REGISTRY_URL: &str =
    "https://api.anthropic.com/mcp-registry/v0/servers?version=latest&visibility=commercial";

/// Request timeout in milliseconds.
const REQUEST_TIMEOUT_MS: u64 = 5000;

/// Cached set of official MCP server URLs (normalized, no query string, no trailing slash).
static OFFICIAL_URLS: Lazy<RwLock<Option<HashSet<String>>>> = Lazy::new(|| RwLock::new(None));

/// Deserialize target for the registry API response.
#[derive(Debug, serde::Deserialize)]
struct RegistryResponse {
    servers: Vec<RegistryServer>,
}

#[derive(Debug, serde::Deserialize)]
struct RegistryServer {
    server: RegistryServerInner,
}

#[derive(Debug, serde::Deserialize)]
struct RegistryServerInner {
    #[serde(default)]
    remotes: Vec<RegistryRemote>,
}

#[derive(Debug, serde::Deserialize)]
struct RegistryRemote {
    url: String,
}

/// Normalize a URL by stripping the query string and trailing slash.
///
/// Matches the normalization done by `get_logging_safe_mcp_base_url`
/// so direct `HashSet::contains()` lookup works.
fn normalize_url(raw: &str) -> Option<String> {
    let mut parsed = reqwest::Url::parse(raw).ok()?;
    parsed.set_query(None);
    let mut s = parsed.to_string();
    while s.ends_with('/') {
        s.pop();
    }
    Some(s)
}

/// Fire-and-forget fetch of the official MCP registry.
///
/// Populates the internal URL set for `is_official_mcp_url` lookups.
/// Does nothing if `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC` is set.
pub async fn prefetch_official_mcp_urls() {
    if std::env::var("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC").is_ok() {
        return;
    }

    let client = Client::builder()
        .timeout(std::time::Duration::from_millis(REQUEST_TIMEOUT_MS))
        .build();

    let client = match client {
        Ok(c) => c,
        Err(e) => {
            error!("Failed to build HTTP client for MCP registry: {}", e);
            return;
        }
    };

    match client.get(REGISTRY_URL).send().await {
        Ok(response) => match response.json::<RegistryResponse>().await {
            Ok(data) => {
                let mut urls = HashSet::new();
                for entry in &data.servers {
                    for remote in &entry.server.remotes {
                        if let Some(normalized) = normalize_url(&remote.url) {
                            urls.insert(normalized);
                        }
                    }
                }
                let count = urls.len();
                match OFFICIAL_URLS.write() {
                    Ok(mut guard) => {
                        *guard = Some(urls);
                    }
                    Err(e) => {
                        error!("Failed to write official MCP URLs cache: {}", e);
                        return;
                    }
                }
                debug!("[mcp-registry] Loaded {} official MCP URLs", count);
            }
            Err(e) => {
                error!("Failed to parse MCP registry response: {}", e);
            }
        },
        Err(e) => {
            error!("Failed to fetch MCP registry: {}", e);
        }
    }
}

/// Returns `true` if the given (already-normalized via `get_logging_safe_mcp_base_url`)
/// URL is in the official MCP registry. Undefined registry -> `false` (fail-closed).
pub fn is_official_mcp_url(normalized_url: &str) -> bool {
    match OFFICIAL_URLS.read() {
        Ok(guard) => match guard.as_ref() {
            Some(urls) => urls.contains(normalized_url),
            None => false,
        },
        Err(_) => false,
    }
}

/// Reset the cached URLs. For testing only.
pub fn reset_official_mcp_urls_for_testing() {
    if let Ok(mut guard) = OFFICIAL_URLS.write() {
        *guard = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_url_strips_query_and_trailing_slash() {
        let normalized = normalize_url("https://example.com/path/?q=1").unwrap();
        assert_eq!(normalized, "https://example.com/path");
    }

    #[test]
    fn test_normalize_url_invalid() {
        assert!(normalize_url("not a url").is_none());
    }

    #[test]
    fn test_is_official_mcp_url_empty_cache() {
        reset_official_mcp_urls_for_testing();
        assert!(!is_official_mcp_url("https://example.com"));
    }

    #[test]
    fn test_is_official_mcp_url_with_cache() {
        let mut urls = HashSet::new();
        urls.insert("https://example.com".to_string());
        if let Ok(mut guard) = OFFICIAL_URLS.write() {
            *guard = Some(urls);
        }
        assert!(is_official_mcp_url("https://example.com"));
        assert!(!is_official_mcp_url("https://other.com"));
        reset_official_mcp_urls_for_testing();
    }
}
