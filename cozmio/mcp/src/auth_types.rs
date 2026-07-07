//! Types shared across MCP auth modules.
//!
//! OAuth token / client / server metadata structs (serde-aware),
//! auth-flow error and failure-reason enums (thiserror + analytics),
//! utility functions: `html_escape`, `redact_sensitive_url_params`.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// --- Error types -----------------------------------------------------------

/// Error raised when the user cancels the interactive OAuth flow.
#[derive(Debug, thiserror::Error)]
#[error("Authentication was cancelled")]
pub struct AuthenticationCancelledError;

// --- Analytics enums (values emitted to analytics; keep stable) ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MCPRefreshFailureReason {
    MetadataDiscoveryFailed,
    NoClientInfo,
    NoTokensReturned,
    InvalidGrant,
    TransientRetriesExhausted,
    RequestFailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MCPOAuthFlowErrorReason {
    Cancelled,
    Timeout,
    ProviderDenied,
    StateMismatch,
    PortUnavailable,
    SdkAuthFailed,
    TokenExchangeFailed,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum XaaFailureStage {
    IdpLogin,
    Discovery,
    TokenExchange,
    JwtBearer,
}

// --- WWW-Authenticate params ----------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WWWAuthenticateParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    #[serde(
        rename = "resource_metadata_url",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub resource_metadata_url: Option<String>,
}

// --- OAuth protocol types (mirrors MCP SDK shared/auth) -------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OAuthTokens {
    pub access_token: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    pub expires_in: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    pub token_type: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OAuthClientInformation {
    pub client_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_secret: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OAuthClientInformationFull {
    pub client_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_secret: Option<String>,
    #[serde(
        rename = "client_id_issued_at",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub client_id_issued_at: Option<i64>,
    #[serde(
        rename = "client_secret_expires_at",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub client_secret_expires_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redirect_uris: Option<Vec<String>>,
    #[serde(
        rename = "grant_types",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub grant_types: Option<Vec<String>>,
    #[serde(
        rename = "response_types",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub response_types: Option<Vec<String>>,
    #[serde(
        rename = "token_endpoint_auth_method",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub token_endpoint_auth_method: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OAuthClientMetadata {
    #[serde(
        rename = "client_name",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub client_name: Option<String>,
    #[serde(
        rename = "redirect_uris",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub redirect_uris: Option<Vec<String>>,
    #[serde(
        rename = "grant_types",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub grant_types: Option<Vec<String>>,
    #[serde(
        rename = "response_types",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub response_types: Option<Vec<String>>,
    #[serde(
        rename = "token_endpoint_auth_method",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub token_endpoint_auth_method: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AuthorizationServerMetadata {
    pub issuer: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scopes_supported: Option<Vec<String>>,
    pub token_endpoint: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revocation_endpoint: Option<String>,
    #[serde(
        rename = "token_endpoint_auth_methods_supported",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub token_endpoint_auth_methods_supported: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    #[serde(
        rename = "default_scope",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub default_scope: Option<String>,
    #[serde(
        rename = "grant_types_supported",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub grant_types_supported: Option<Vec<String>>,
    #[serde(
        rename = "code_challenge_methods_supported",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub code_challenge_methods_supported: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registration_endpoint: Option<String>,
}

/// Alias for convenience — same shape as `AuthorizationServerMetadata`.
pub type OAuthMetadata = AuthorizationServerMetadata;

// --- Per-server OAuth config -----------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct McpOAuthConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub callback_port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_server_metadata_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xaa: Option<bool>,
}

// --- Server config (auth-relevant fields) ----------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct McpServerConfig {
    pub r#type: String,
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headers: Option<HashMap<String, String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oauth: Option<McpOAuthConfig>,
}

// --- Discovery state -------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OAuthDiscoveryState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authorization_server_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource_metadata_url: Option<String>,
}

// --- Token entry (secure storage) ------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct OAuthTokenEntry {
    #[serde(default)]
    pub server_name: String,
    #[serde(default)]
    pub server_url: String,
    #[serde(default)]
    pub access_token: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    /// Expiry timestamp (ms since epoch). 0 = unknown / expired.
    #[serde(default)]
    pub expires_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_secret: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_up_scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discovery_state: Option<OAuthDiscoveryState>,
}

/// Alias matching the TypeScript naming convention.
pub type McpOAuthTokenEntry = OAuthTokenEntry;

// --- Client config (secure storage) ----------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct McpClientConfig {
    pub client_secret: String,
}

// --- Secure storage data ----------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct SecureStorageData {
    #[serde(default)]
    pub mcp_oauth: HashMap<String, OAuthTokenEntry>,
    #[serde(default)]
    pub mcp_oauth_client_config: HashMap<String, McpClientConfig>,
}

// --- Sensitive param redaction ---------------------------------------------

pub const SENSITIVE_OAUTH_PARAMS: &[&str] =
    &["state", "nonce", "code_challenge", "code_verifier", "code"];

/// Redact sensitive OAuth query parameters from a URL for safe logging.
/// Returns the original string unchanged if it is not a valid URL.
pub fn redact_sensitive_url_params(url: &str) -> String {
    if !url.contains('?') {
        return url.to_owned();
    }
    let (before, q_and_f) = url.split_once('?').unwrap_or((url, ""));
    let (query, frag) = q_and_f
        .split_once('#')
        .map_or((q_and_f, None), |(q, f)| (q, Some(f)));
    let pairs: Vec<String> = query
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            if let Some((k, v)) = p.split_once('=') {
                if SENSITIVE_OAUTH_PARAMS.contains(&k) {
                    format!("{}=[REDACTED]", k)
                } else {
                    p.to_owned()
                }
            } else {
                p.to_owned()
            }
        })
        .collect();
    let mut result = format!("{}?{}", before, pairs.join("&"));
    if let Some(f) = frag {
        result.push('#');
        result.push_str(f);
    }
    result
}

// --- HTML escape -----------------------------------------------------------

/// Escape HTML entities (`&`, `<`, `>`, `"`, `'`) for OAuth callback pages.
pub fn html_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn html_escape_basic() {
        assert_eq!(
            html_escape("a<b&c>d\"e'f"),
            "a&lt;b&amp;c&gt;d&quot;e&#39;f"
        );
    }
    #[test]
    fn redact_no_sensitive() {
        assert_eq!(
            redact_sensitive_url_params("https://x.com/auth?redirect_uri=foo"),
            "https://x.com/auth?redirect_uri=foo"
        );
    }
    #[test]
    fn redact_state_and_code() {
        let r = redact_sensitive_url_params("https://x.com/auth?state=abc&code=sec&foo=bar");
        assert!(
            r.contains("state=[REDACTED]")
                && r.contains("code=[REDACTED]")
                && r.contains("foo=bar")
        );
    }
    #[test]
    fn redact_preserves_fragment() {
        let r = redact_sensitive_url_params("https://x.com/auth?state=abc#section");
        assert!(r.contains("state=[REDACTED]") && r.ends_with("#section"));
    }
    #[test]
    fn redact_passthrough() {
        assert_eq!(redact_sensitive_url_params("not-a-url"), "not-a-url");
    }
}
