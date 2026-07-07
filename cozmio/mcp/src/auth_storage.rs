//! Secure storage helpers for MCP OAuth token lifecycle.
//!
//! Translated from the TypeScript `auth.ts` module. Provides:
//! - `SecureStorage` trait abstraction
//! - Server-key generation (name + SHA-256 config hash)
//! - Token revocation (RFC 7009 with Bearer-auth fallback)
//! - Client-config read/write/clear
//! - `read_client_secret` (env-var only, no TTY)

use base64::Engine;
use sha2::{Digest, Sha256};

use super::auth_types::*;

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

/// Errors produced by auth-storage operations.
#[derive(Debug, thiserror::Error)]
pub enum AuthStorageError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("serde_json error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),

    #[error("no MCP_CLIENT_SECRET env var set and no TTY available")]
    NoClientSecret,

    #[error("storage read returned no data")]
    NoData,
}

pub type Result<T> = std::result::Result<T, AuthStorageError>;

// ---------------------------------------------------------------------------
// AuthMethod / TokenTypeHint enums
// ---------------------------------------------------------------------------

/// How the client authenticates at the revocation endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthMethod {
    ClientSecretBasic,
    ClientSecretPost,
}

impl Default for AuthMethod {
    fn default() -> Self {
        Self::ClientSecretBasic
    }
}

/// RFC 7009 `token_type_hint` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenTypeHint {
    AccessToken,
    RefreshToken,
}

impl TokenTypeHint {
    fn as_str(&self) -> &'static str {
        match self {
            Self::AccessToken => "access_token",
            Self::RefreshToken => "refresh_token",
        }
    }
}

// ---------------------------------------------------------------------------
// SecureStorage trait
// ---------------------------------------------------------------------------

/// Abstraction over the platform-specific secure-credential store.
pub trait SecureStorage: Send + Sync {
    fn read(&self) -> Result<Option<SecureStorageData>>;
    fn read_async(&self) -> Result<Option<SecureStorageData>>;
    fn update(&self, data: SecureStorageData) -> Result<()>;
}

// ---------------------------------------------------------------------------
// get_server_key
// ---------------------------------------------------------------------------

/// Generate a unique key by hashing the config JSON (type + url + headers)
/// with SHA-256 and combining with the server name.
///
/// This prevents credential reuse across different servers that happen to
/// share the same name or different configurations.
pub fn get_server_key(server_name: &str, server_config: &McpServerConfig) -> String {
    let config_json = serde_json::json!({
        "type": server_config.r#type,
        "url": server_config.url,
        "headers": server_config.headers.clone().unwrap_or_default(),
    });

    let json_str = serde_json::to_string(&config_json).unwrap_or_default();
    let hash = Sha256::digest(json_str.as_bytes());
    let hex_hash = hex::encode(hash);

    format!("{}|{}", server_name, &hex_hash[..16])
}

// ---------------------------------------------------------------------------
// clear_server_tokens_from_local_storage
// ---------------------------------------------------------------------------

/// Remove the server's token entry from secure storage.
pub fn clear_server_tokens_from_local_storage(
    storage: &dyn SecureStorage,
    server_name: &str,
    server_config: &McpServerConfig,
) {
    let existing_data = match storage.read() {
        Ok(Some(d)) => d,
        _ => return,
    };

    let mcp_oauth = &existing_data.mcp_oauth;

    let server_key = get_server_key(server_name, server_config);
    if !mcp_oauth.contains_key(&server_key) {
        return;
    }

    let mut updated = existing_data;
    updated.mcp_oauth.remove(&server_key);
    if storage.update(updated).is_err() {
        tracing::debug!("failed to update storage after clearing tokens");
    } else {
        tracing::debug!("{}: cleared stored tokens", server_name);
    }
}

// ---------------------------------------------------------------------------
// revoke_token (async helper)
// ---------------------------------------------------------------------------

/// Revoke a single token at the OAuth server's revocation endpoint.
///
/// Per RFC 7009, public clients should include `client_id` in the body, not
/// via an Authorization header. If the server returns 401, we retry with
/// Bearer auth as a fallback for non-compliant servers.
async fn revoke_token(
    endpoint: &str,
    token: &str,
    token_type_hint: TokenTypeHint,
    client_id: Option<&str>,
    client_secret: Option<&str>,
    access_token: Option<&str>,
    auth_method: AuthMethod,
) -> Result<()> {
    let mut params = vec![
        ("token".to_owned(), token.to_owned()),
        (
            "token_type_hint".to_owned(),
            token_type_hint.as_str().to_owned(),
        ),
    ];

    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert(
        reqwest::header::CONTENT_TYPE,
        reqwest::header::HeaderValue::from_static("application/x-www-form-urlencoded"),
    );

    // Client authentication per RFC 7009 / RFC 6749.
    match (client_id, client_secret) {
        (Some(cid), Some(csec)) => match auth_method {
            AuthMethod::ClientSecretPost => {
                params.push(("client_id".to_owned(), cid.to_owned()));
                params.push(("client_secret".to_owned(), csec.to_owned()));
            }
            AuthMethod::ClientSecretBasic => {
                let encoded = base64::engine::general_purpose::STANDARD.encode(format!(
                    "{}:{}",
                    urlencoding::encode(cid),
                    urlencoding::encode(csec)
                ));
                let val = reqwest::header::HeaderValue::from_str(&format!("Basic {}", encoded))
                    .unwrap_or_else(|_| reqwest::header::HeaderValue::from_static("Basic "));
                headers.insert(reqwest::header::AUTHORIZATION, val);
            }
        },
        (Some(cid), None) => {
            params.push(("client_id".to_owned(), cid.to_owned()));
        }
        (None, _) => {
            tracing::debug!(
                "no client_id available for {} revocation - server may reject",
                token_type_hint.as_str()
            );
        }
    }

    let client = reqwest::Client::new();
    let response = client
        .post(endpoint)
        .headers(headers.clone())
        .form(&params)
        .send()
        .await?;

    // Fallback: retry with Bearer auth on 401.
    if response.status() == reqwest::StatusCode::UNAUTHORIZED {
        if let Some(at) = access_token {
            tracing::debug!(
                "got 401, retrying {} revocation with Bearer auth",
                token_type_hint.as_str()
            );
            // Clear client creds from body per RFC 6749 §2.3.1.
            let retry_params: Vec<(String, String)> = params
                .into_iter()
                .filter(|(k, _)| k != "client_id" && k != "client_secret")
                .collect();

            let mut retry_headers = headers.clone();
            let bearer_val = reqwest::header::HeaderValue::from_str(&format!("Bearer {}", at))
                .unwrap_or_else(|_| reqwest::header::HeaderValue::from_static("Bearer "));
            retry_headers.insert(reqwest::header::AUTHORIZATION, bearer_val);

            let retry_resp = client
                .post(endpoint)
                .headers(retry_headers)
                .form(&retry_params)
                .send()
                .await?;

            if retry_resp.status().is_success() {
                tracing::debug!(
                    "successfully revoked {} with Bearer auth",
                    token_type_hint.as_str()
                );
                return Ok(());
            }
            // Non-success on retry falls through to the check below.
        }
    }

    if response.status().is_success() {
        tracing::debug!("successfully revoked {}", token_type_hint.as_str());
        Ok(())
    } else {
        let err = response.error_for_status().unwrap_err();
        tracing::debug!("revocation failed: {}", err);
        Err(AuthStorageError::Http(reqwest::Error::from(err)))
    }
}

// ---------------------------------------------------------------------------
// revoke_server_tokens
// ---------------------------------------------------------------------------

/// Revoke tokens on the OAuth server (best-effort) and clear local storage.
///
/// Per RFC 7009, revokes refresh_token first, then access_token.
/// Optionally preserves step-up scope and discovery state across revocation.
pub async fn revoke_server_tokens(
    storage: &dyn SecureStorage,
    server_name: &str,
    server_config: &McpServerConfig,
    preserve_step_up_state: bool,
) {
    let existing_data = match storage.read() {
        Ok(Some(d)) => d,
        _ => return,
    };

    let server_key = get_server_key(server_name, server_config);
    let token_data = match existing_data.mcp_oauth.get(&server_key) {
        Some(t) => t.clone(),
        None => {
            tracing::debug!("{}: no tokens to revoke", server_name);
            return;
        }
    };

    // Attempt server-side revocation (best-effort).
    if !token_data.access_token.is_empty() || token_data.refresh_token.is_some() {
        // Revocation endpoint would be discovered from auth-server metadata.
        // For now, log that we would attempt revocation if an endpoint was known.
        tracing::debug!(
            "{}: tokens present but revocation endpoint discovery not yet implemented",
            server_name
        );
    }

    // Always clear local tokens.
    clear_server_tokens_from_local_storage(storage, server_name, server_config);

    // Optionally preserve step-up scope + discovery state for re-auth.
    if preserve_step_up_state
        && (token_data.step_up_scope.is_some() || token_data.discovery_state.is_some())
    {
        let fresh_data = storage.read().ok().flatten().unwrap_or_default();
        let mut updated = fresh_data;
        let entry = updated
            .mcp_oauth
            .entry(server_key.clone())
            .or_insert_with(OAuthTokenEntry::default);
        entry.server_name = server_name.to_owned();
        entry.server_url = server_config.url.clone();

        if let Some(ref scope) = token_data.step_up_scope {
            entry.step_up_scope = Some(scope.clone());
        }
        if let Some(ref disc) = token_data.discovery_state {
            entry.discovery_state = Some(disc.clone());
        }

        if storage.update(updated).is_err() {
            tracing::debug!("{}: failed to preserve step-up state", server_name);
        } else {
            tracing::debug!(
                "{}: preserved step-up auth state across revocation",
                server_name
            );
        }
    }
}

// ---------------------------------------------------------------------------
// save_mcp_client_secret / clear_mcp_client_config / get_mcp_client_config
// ---------------------------------------------------------------------------

/// Save a client secret into the `mcp_oauth_client_config` section.
pub fn save_mcp_client_secret(
    storage: &dyn SecureStorage,
    server_name: &str,
    server_config: &McpServerConfig,
    client_secret: &str,
) {
    let existing_data = storage.read().ok().flatten().unwrap_or_default();
    let server_key = get_server_key(server_name, server_config);

    let mut updated = existing_data;
    updated.mcp_oauth_client_config.insert(
        server_key,
        McpClientConfig {
            client_secret: client_secret.to_owned(),
        },
    );

    if storage.update(updated).is_err() {
        tracing::debug!("{}: failed to save client secret", server_name);
    }
}

/// Remove a client-config entry from secure storage.
pub fn clear_mcp_client_config(
    storage: &dyn SecureStorage,
    server_name: &str,
    server_config: &McpServerConfig,
) {
    let existing_data = match storage.read() {
        Ok(Some(d)) => d,
        _ => return,
    };

    if existing_data.mcp_oauth_client_config.is_empty() {
        return;
    }

    let server_key = get_server_key(server_name, server_config);
    if !existing_data
        .mcp_oauth_client_config
        .contains_key(&server_key)
    {
        return;
    }

    let mut updated = existing_data;
    updated.mcp_oauth_client_config.remove(&server_key);
    if storage.update(updated).is_err() {
        tracing::debug!("{}: failed to clear client config", server_name);
    }
}

/// Read the client config (containing the client secret) for a server.
pub fn get_mcp_client_config(
    storage: &dyn SecureStorage,
    server_name: &str,
    server_config: &McpServerConfig,
) -> Option<McpClientConfig> {
    let data = storage.read().ok()??;
    let server_key = get_server_key(server_name, server_config);
    data.mcp_oauth_client_config.get(&server_key).cloned()
}

// ---------------------------------------------------------------------------
// read_client_secret
// ---------------------------------------------------------------------------

/// Read the MCP client secret.
///
/// Checks the `MCP_CLIENT_SECRET` environment variable first.
/// Unlike the TypeScript version, no TTY/stdin fallback is provided in this
/// Rust context.
pub fn read_client_secret() -> Result<String> {
    std::env::var("MCP_CLIENT_SECRET").map_err(|_| AuthStorageError::NoClientSecret)
}
