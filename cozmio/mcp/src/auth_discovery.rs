//! OAuth discovery, error normalization, and SDK trait definitions.
//!
//! Provides:
//! - `create_auth_fetch` — reqwest client with 30s timeout
//! - `normalize_oauth_error_body` — rewrite 200-with-error responses to 400
//! - `fetch_auth_server_metadata` — RFC 9728 / RFC 8414 discovery
//! - `get_scope_from_metadata` — scope extraction helpers
//! - OAuth error types and SDK trait definitions

use super::auth_storage::AuthStorageError;
use super::auth_types::*;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Timeout for individual OAuth HTTP requests.
const AUTH_REQUEST_TIMEOUT_MS: u64 = 30_000;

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
