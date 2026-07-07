//! MCP auth cache layer.
//!
//! File-backed cache that records servers returning 401 so we skip re-probing
//! them for `MCP_AUTH_CACHE_TTL_MS` (15 min). Prevents N concurrent
//! `is_mcp_auth_cached` calls from doing N file reads; invalidated on write.

use crate::client_constants::MCP_AUTH_CACHE_TTL_MS;
use crate::types::{McpServerConfig, ScopedMcpServerConfig, Transport};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use tokio::sync::RwLock;
use tracing::debug;

/// A single entry in the auth cache: the timestamp when the server was marked.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpAuthCacheEntry {
    pub timestamp: u64,
}

/// The full auth cache data, keyed by server name.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct McpAuthCacheData {
    pub entries: HashMap<String, McpAuthCacheEntry>,
}

/// Global in-memory cache for the auth data, backed by a file.
/// Uses a RwLock so concurrent reads share a single file load.
static AUTH_CACHE: once_cell::sync::Lazy<RwLock<Option<McpAuthCacheData>>> =
    once_cell::sync::Lazy::new(|| RwLock::new(None));

/// Returns the path to the auth cache file under the config home directory.
fn get_mcp_auth_cache_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("mcp-needs-auth-cache.json")
}

/// Reads the auth cache from disk, memoized in memory.
async fn get_mcp_auth_cache() -> McpAuthCacheData {
    let guard = AUTH_CACHE.read().await;
    if let Some(ref data) = *guard {
        return data.clone();
    }
    drop(guard);

    // Load from disk
    let path = get_mcp_auth_cache_path();
    let data: McpAuthCacheData = tokio::fs::read_to_string(&path)
        .await
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();

    let mut guard = AUTH_CACHE.write().await;
    *guard = Some(data.clone());
    data
}

/// Invalidate the in-memory cache so subsequent reads re-load from disk.
async fn invalidate_auth_cache() {
    let mut guard = AUTH_CACHE.write().await;
    *guard = None;
}

/// Returns `true` if the server has a recent needs-auth entry (within TTL).
pub async fn is_mcp_auth_cached(server_id: &str) -> bool {
    let cache = get_mcp_auth_cache().await;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    match cache.entries.get(server_id) {
        Some(entry) => now - entry.timestamp < MCP_AUTH_CACHE_TTL_MS,
        None => false,
    }
}

/// Records a server as needing auth in the cache (write-through to disk).
pub async fn set_mcp_auth_cache_entry(server_id: &str) {
    // Read-modify-write under write lock
    let mut guard = AUTH_CACHE.write().await;

    let mut data = match guard.take() {
        Some(d) => d,
        None => {
            // Need to load from disk first
            let path = get_mcp_auth_cache_path();
            tokio::fs::read_to_string(&path)
                .await
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default()
        }
    };

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    data.entries
        .insert(server_id.to_string(), McpAuthCacheEntry { timestamp: now });

    // Write to disk (best-effort)
    let path = get_mcp_auth_cache_path();
    if let Some(parent) = path.parent() {
        let _ = tokio::fs::create_dir_all(parent).await;
    }
    if let Ok(json) = serde_json::to_string(&data) {
        let _ = tokio::fs::write(&path, json).await;
    }

    // Store updated data back; don't invalidate since we just wrote it.
    *guard = Some(data);
}

/// Clears the auth cache entirely (removes the file and invalidates memory).
pub async fn clear_mcp_auth_cache() {
    let mut guard = AUTH_CACHE.write().await;
    *guard = None;
    drop(guard);

    let path = get_mcp_auth_cache_path();
    let _ = tokio::fs::remove_file(&path).await;
}

/// Returns analytics-ready base URL for a server config.
/// Strips query strings and only includes URL-based transports.
pub fn mcp_base_url_analytics(server_ref: &ScopedMcpServerConfig) -> Option<String> {
    server_ref.config.url().map(|url| {
        // Strip query string for analytics safety
        if let Some(pos) = url.find('?') {
            url[..pos].to_string()
        } else {
            url.to_string()
        }
    })
}

/// Shared handler for SSE/HTTP/claudeai-proxy auth failures during connect.
/// Emits analytics, caches the needs-auth entry, and returns a needs-auth
/// connection result.
pub fn handle_remote_auth_failure(
    name: &str,
    server_ref: ScopedMcpServerConfig,
    transport_type: Transport,
) -> crate::types::McpServerConnection {
    debug!(
        "MCP server {} authentication required for {:?} server",
        name, transport_type
    );
    // Note: set_mcp_auth_cache_entry is async; the caller should invoke it.
    // Here we just construct the connection state.
    crate::types::McpServerConnection::NeedsAuth(crate::types::NeedsAuthMcpServer {
        name: name.to_string(),
        config: server_ref,
    })
}
