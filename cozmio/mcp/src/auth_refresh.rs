//! OAuth token refresh logic for MCP servers.
//!
//! Translated from the TypeScript `auth.ts` module. Provides:
//! - `create_auth_fetch` — reqwest client with 30s timeout
//! - `normalize_oauth_error_body` — rewrite 200-with-error responses to 400
//! - `do_refresh` / `refresh_authorization` — token refresh with retry + lockfile
//! - `fetch_auth_server_metadata` — RFC 9728 / RFC 8414 discovery
//! - `get_scope_from_metadata` — scope extraction helpers
//! - Placeholder SDK trait definitions

use std::path::Path;

use super::auth_storage::{self, AuthStorageError, SecureStorage};
use super::auth_types::*;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Timeout for individual OAuth HTTP requests.
const AUTH_REQUEST_TIMEOUT_MS: u64 = 30_000;

/// Maximum attempts for token refresh with transient-error retry.
const MAX_ATTEMPTS: u8 = 3;

/// Maximum retries for acquiring the cross-process refresh lockfile.
const MAX_LOCK_RETRIES: u8 = 5;

/// Non-standard error codes that map to `invalid_grant`.
const NONSTANDARD_INVALID_GRANT_ALIASES: &[&str] = &[
    "invalid_refresh_token",
    "expired_refresh_token",
    "token_expired",
];

// ---------------------------------------------------------------------------
// NormalizedResponse
// ---------------------------------------------------------------------------

/// Result of normalizing an OAuth response body.
#[derive(Debug, Clone)]
pub struct NormalizedResponse {
    pub status: u16,
    pub body: String,
}

// ---------------------------------------------------------------------------
// OAuth error types (mirrors MCP SDK error classes)
// ---------------------------------------------------------------------------

/// Errors that can occur during OAuth token operations.
#[derive(Debug, thiserror::Error)]
pub enum OAuthError {
    #[error("invalid_grant: {0}")]
    InvalidGrant(String),

    #[error("server_error: {0}")]
    ServerError(String),

    #[error("temporarily_unavailable: {0}")]
    TemporarilyUnavailable(String),

    #[error("too_many_requests: {0}")]
    TooManyRequests(String),

    #[error("OAuth error: {0}")]
    Other(String),
}

impl OAuthError {
    /// Whether the error is retryable (transient).
    pub fn is_retryable(&self) -> bool {
        matches!(
            self,
            Self::ServerError(_) | Self::TemporarilyUnavailable(_) | Self::TooManyRequests(_)
        )
    }

    /// Whether the error looks like a timeout / connection reset.
    pub fn is_timeout_like(&self) -> bool {
        let msg = self.to_string().to_lowercase();
        msg.contains("timeout")
            || msg.contains("timed out")
            || msg.contains("etimedout")
            || msg.contains("econnreset")
    }
}

// ---------------------------------------------------------------------------
// create_auth_fetch
// ---------------------------------------------------------------------------

/// Build a `reqwest::Client` with the standard auth request timeout.
pub fn create_auth_fetch() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_millis(AUTH_REQUEST_TIMEOUT_MS))
        .build()
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// normalize_oauth_error_body
// ---------------------------------------------------------------------------

/// Peek at 2xx POST response bodies and rewrite ones that match the
/// OAuth error-response schema (but not valid tokens) to HTTP 400.
///
/// Some servers (notably Slack) return 200 for all responses, signalling
/// errors via JSON body. This normalizes non-standard `invalid_grant`
/// aliases as well.
pub fn normalize_oauth_error_body(body: &str, status: reqwest::StatusCode) -> NormalizedResponse {
    if !status.is_success() {
        return NormalizedResponse {
            status: status.as_u16(),
            body: body.to_owned(),
        };
    }

    let parsed: serde_json::Value = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(_) => {
            return NormalizedResponse {
                status: status.as_u16(),
                body: body.to_owned(),
            }
        }
    };

    // If it looks like valid tokens, pass through.
    if parsed.get("access_token").is_some() && parsed.get("token_type").is_some() {
        return NormalizedResponse {
            status: status.as_u16(),
            body: body.to_owned(),
        };
    }

    // If it has an `error` field, normalize.
    if let Some(error_val) = parsed.get("error").and_then(|v| v.as_str()) {
        let error_description = parsed
            .get("error_description")
            .and_then(|v| v.as_str())
            .map(|s| s.to_owned())
            .unwrap_or_else(|| format!("Server returned non-standard error code: {}", error_val));

        let normalized_error = if NONSTANDARD_INVALID_GRANT_ALIASES.contains(&error_val) {
            "invalid_grant".to_owned()
        } else {
            error_val.to_owned()
        };

        let normalized = serde_json::json!({
            "error": normalized_error,
            "error_description": error_description,
        });

        return NormalizedResponse {
            status: 400,
            body: serde_json::to_string(&normalized).unwrap_or_default(),
        };
    }

    NormalizedResponse {
        status: status.as_u16(),
        body: body.to_owned(),
    }
}

// ---------------------------------------------------------------------------
// Placeholder SDK trait
// ---------------------------------------------------------------------------

/// Result of the initial SDK auth call.
#[derive(Debug, Clone, PartialEq)]
pub enum AuthResult {
    Redirect,
    Authorized,
}

/// Discovery result from RFC 9728 / RFC 8414.
#[derive(Debug, Clone)]
pub struct DiscoveryResult {
    pub authorization_server_metadata: Option<AuthorizationServerMetadata>,
}

/// Placeholder trait for MCP SDK OAuth operations.
///
/// In production this would be implemented by bindings to the actual
/// `@modelcontextprotocol/sdk` Rust port or FFI layer.
#[async_trait::async_trait]
pub trait OAuthSdk: Send + Sync {
    async fn sdk_auth(
        &self,
        server_url: &str,
        options: SdkAuthOptions,
    ) -> Result<AuthResult, OAuthError>;

    async fn sdk_refresh_authorization(
        &self,
        server_url: &url::Url,
        options: SdkRefreshOptions,
    ) -> Result<Option<OAuthTokens>, OAuthError>;

    async fn discover_oauth_server_info(
        &self,
        server_url: &str,
        options: SdkDiscoveryOptions,
    ) -> Result<DiscoveryResult, OAuthError>;

    async fn discover_authorization_server_metadata(
        &self,
        server_url: &url::Url,
        options: SdkDiscoveryOptions,
    ) -> Result<Option<AuthorizationServerMetadata>, OAuthError>;
}

/// Options for `sdk_auth`.
#[derive(Debug, Clone, Default)]
pub struct SdkAuthOptions {
    pub scope: Option<String>,
    pub resource_metadata_url: Option<url::Url>,
    pub authorization_code: Option<String>,
}

/// Options for `sdk_refresh_authorization`.
#[derive(Debug, Clone)]
pub struct SdkRefreshOptions {
    pub metadata: AuthorizationServerMetadata,
    pub client_information: OAuthClientInformation,
    pub refresh_token: String,
    pub resource: url::Url,
    pub fetch_fn: Option<reqwest::Client>,
}

/// Options for discovery calls.
#[derive(Debug, Clone, Default)]
pub struct SdkDiscoveryOptions {
    pub fetch_fn: Option<reqwest::Client>,
    pub resource_metadata_url: Option<url::Url>,
}

// ---------------------------------------------------------------------------
// fetch_auth_server_metadata
// ---------------------------------------------------------------------------

/// Fetch authorization server metadata, using a configured URL if available,
/// otherwise performing RFC 9728 / RFC 8414 discovery.
pub async fn fetch_auth_server_metadata(
    server_name: &str,
    server_url: &str,
    configured_metadata_url: Option<&str>,
    fetch_fn: Option<reqwest::Client>,
    resource_metadata_url: Option<&url::Url>,
    sdk: &dyn OAuthSdk,
) -> Result<Option<AuthorizationServerMetadata>, AuthStorageError> {
    if let Some(metadata_url) = configured_metadata_url {
        if !metadata_url.starts_with("https://") {
            return Err(AuthStorageError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!(
                    "authServerMetadataUrl must use https:// (got: {})",
                    metadata_url
                ),
            )));
        }
        let client = fetch_fn.unwrap_or_else(create_auth_fetch);
        let resp = client
            .get(metadata_url)
            .header("Accept", "application/json")
            .send()
            .await?;

        if resp.status().is_success() {
            let metadata: AuthorizationServerMetadata = resp.json().await?;
            return Ok(Some(metadata));
        }
        return Err(AuthStorageError::Io(std::io::Error::new(
            std::io::ErrorKind::Other,
            format!(
                "HTTP {} fetching configured auth server metadata from {}",
                resp.status(),
                metadata_url
            ),
        )));
    }

    // RFC 9728 -> RFC 8414 discovery via SDK.
    let disc_opts = SdkDiscoveryOptions {
        fetch_fn: fetch_fn.clone(),
        resource_metadata_url: resource_metadata_url.cloned(),
    };
    match sdk.discover_oauth_server_info(server_url, disc_opts).await {
        Ok(result) => {
            if let Some(meta) = result.authorization_server_metadata {
                return Ok(Some(meta));
            }
        }
        Err(e) => {
            tracing::debug!(
                "{}: RFC 9728 discovery failed, falling back: {}",
                server_name,
                e
            );
        }
    }

    // Fallback: direct RFC 8414 if URL has a path component.
    let parsed = match url::Url::parse(server_url) {
        Ok(u) => u,
        Err(_) => return Ok(None),
    };
    if parsed.path() == "/" {
        return Ok(None);
    }

    let disc_opts = SdkDiscoveryOptions {
        fetch_fn,
        resource_metadata_url: None,
    };
    match sdk
        .discover_authorization_server_metadata(&parsed, disc_opts)
        .await
    {
        Ok(meta) => Ok(meta),
        Err(e) => {
            tracing::debug!("{}: RFC 8414 fallback also failed: {}", server_name, e);
            Ok(None)
        }
    }
}

// ---------------------------------------------------------------------------
// get_scope_from_metadata
// ---------------------------------------------------------------------------

/// Extract scope from `AuthorizationServerMetadata`.
///
/// Tries `scope` (non-standard), `default_scope` (non-standard), then
/// `scopes_supported` (standard), joining with spaces.
pub fn get_scope_from_metadata(metadata: Option<&AuthorizationServerMetadata>) -> Option<String> {
    let m = metadata?;
    if let Some(ref s) = m.scope {
        if !s.is_empty() {
            return Some(s.clone());
        }
    }
    if let Some(ref s) = m.default_scope {
        if !s.is_empty() {
            return Some(s.clone());
        }
    }
    if let Some(ref scopes) = m.scopes_supported {
        if !scopes.is_empty() {
            return Some(scopes.join(" "));
        }
    }
    None
}

// ---------------------------------------------------------------------------
// File-based lock for cross-process refresh dedup
// ---------------------------------------------------------------------------

/// A simple file-based lock using `tokio::fs`.
///
/// On drop (or explicit release), the lock file is deleted.
struct FileLock {
    path: std::path::PathBuf,
}

impl FileLock {
    async fn acquire(path: std::path::PathBuf) -> Result<Self, std::io::Error> {
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        match tokio::fs::File::create_new(&path).await {
            Ok(_) => Ok(Self { path }),
            Err(e) => Err(e),
        }
    }

    async fn release(&self) {
        let _ = tokio::fs::remove_file(&self.path).await;
    }
}

impl Drop for FileLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

// ---------------------------------------------------------------------------
// refresh_authorization (with lockfile)
// ---------------------------------------------------------------------------

/// Refresh OAuth tokens with cross-process locking.
///
/// Acquires a file-based lock, re-reads storage (another process may have
/// already refreshed), and delegates to `do_refresh`.
pub async fn refresh_authorization(
    server_name: &str,
    server_config: &McpServerConfig,
    refresh_token: &str,
    storage: &dyn SecureStorage,
    config_home_dir: &Path,
    metadata: Option<&AuthorizationServerMetadata>,
    client_info: Option<&OAuthClientInformation>,
    sdk: &dyn OAuthSdk,
) -> Option<OAuthTokens> {
    let server_key = auth_storage::get_server_key(server_name, server_config);
    let sanitized_key = server_key.replace(|c: char| !c.is_alphanumeric(), "_");
    let lockfile_path = config_home_dir.join(format!("mcp-refresh-{}.lock", sanitized_key));

    let lock = {
        let mut acquired: Option<FileLock> = None;
        for retry in 0..MAX_LOCK_RETRIES {
            match FileLock::acquire(lockfile_path.clone()).await {
                Ok(l) => {
                    acquired = Some(l);
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    tracing::debug!(
                        "{}: refresh lock held (attempt {}/{})",
                        server_name,
                        retry + 1,
                        MAX_LOCK_RETRIES
                    );
                    let jitter = rand::random::<f64>() * 1000.0;
                    tokio::time::sleep(std::time::Duration::from_millis(1000 + jitter as u64))
                        .await;
                    continue;
                }
                Err(e) => {
                    tracing::debug!(
                        "{}: failed to acquire refresh lock ({}, proceeding without)",
                        server_name,
                        e
                    );
                    break;
                }
            }
        }
        acquired
    };

    let mut refresh_token = refresh_token.to_owned();
    if let Ok(Some(data)) = storage.read() {
        if let Some(token_data) = data.mcp_oauth.get(&server_key) {
            let expires_in = (token_data.expires_at - now_ms()) / 1000;
            if expires_in > 300 {
                tracing::debug!(
                    "{}: another process already refreshed (expires in {}s)",
                    server_name,
                    expires_in
                );
                if let Some(ref l) = lock {
                    l.release().await;
                }
                return Some(OAuthTokens {
                    access_token: token_data.access_token.clone(),
                    refresh_token: token_data.refresh_token.clone(),
                    expires_in,
                    scope: token_data.scope.clone(),
                    token_type: "Bearer".to_owned(),
                });
            }
            if let Some(ref rt) = token_data.refresh_token {
                refresh_token = rt.clone();
            }
        }
    }

    let result = do_refresh(
        server_name,
        server_config,
        &refresh_token,
        metadata.cloned(),
        client_info.cloned(),
        sdk,
    )
    .await;

    if let Some(ref l) = lock {
        l.release().await;
    }
    result
}

// ---------------------------------------------------------------------------
// do_refresh (retry loop)
// ---------------------------------------------------------------------------

/// Core token refresh logic with retry on transient errors.
async fn do_refresh(
    server_name: &str,
    server_config: &McpServerConfig,
    refresh_token: &str,
    mut metadata: Option<AuthorizationServerMetadata>,
    client_info: Option<OAuthClientInformation>,
    sdk: &dyn OAuthSdk,
) -> Option<OAuthTokens> {
    for attempt in 1..=MAX_ATTEMPTS {
        match try_refresh_once(
            server_name,
            server_config,
            refresh_token,
            &mut metadata,
            &client_info,
            sdk,
        )
        .await
        {
            Ok(Some(tokens)) => {
                tracing::debug!("{}: token refresh successful", server_name);
                return Some(tokens);
            }
            Ok(None) => {
                tracing::debug!("{}: token refresh returned no tokens", server_name);
                return None;
            }
            Err(OAuthError::InvalidGrant(msg)) => {
                tracing::debug!("{}: invalid_grant: {}", server_name, msg);
                return None;
            }
            Err(e) if (e.is_retryable() || e.is_timeout_like()) && attempt < MAX_ATTEMPTS => {
                let delay_ms = 1000 * 2u64.pow((attempt - 1) as u32);
                tracing::debug!(
                    "{}: retry in {}ms (attempt {}/{})",
                    server_name,
                    delay_ms,
                    attempt,
                    MAX_ATTEMPTS
                );
                tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
            }
            Err(e) => {
                tracing::debug!("{}: refresh failed: {}", server_name, e);
                return None;
            }
        }
    }
    None
}

/// Single attempt at token refresh.
async fn try_refresh_once(
    server_name: &str,
    server_config: &McpServerConfig,
    refresh_token: &str,
    metadata: &mut Option<AuthorizationServerMetadata>,
    client_info: &Option<OAuthClientInformation>,
    sdk: &dyn OAuthSdk,
) -> Result<Option<OAuthTokens>, OAuthError> {
    let auth_fetch = create_auth_fetch();

    if metadata.is_none() {
        let disc = sdk
            .discover_authorization_server_metadata(
                &url::Url::parse(&server_config.url)
                    .map_err(|e| OAuthError::Other(e.to_string()))?,
                SdkDiscoveryOptions {
                    fetch_fn: Some(auth_fetch.clone()),
                    ..Default::default()
                },
            )
            .await?;
        *metadata = disc;
    }

    let meta = match metadata {
        Some(ref m) => m,
        None => {
            tracing::debug!("{}: failed to discover OAuth metadata", server_name);
            return Ok(None);
        }
    };

    let info = match client_info {
        Some(ref i) => i,
        None => {
            tracing::debug!("{}: no client information available", server_name);
            return Ok(None);
        }
    };

    let server_url =
        url::Url::parse(&server_config.url).map_err(|e| OAuthError::Other(e.to_string()))?;

    let new_tokens = sdk
        .sdk_refresh_authorization(
            &server_url,
            SdkRefreshOptions {
                metadata: meta.clone(),
                client_information: info.clone(),
                refresh_token: refresh_token.to_owned(),
                resource: server_url.clone(),
                fetch_fn: Some(auth_fetch),
            },
        )
        .await?;

    Ok(new_tokens)
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Current time in milliseconds since epoch.
fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}
