//! XAA IdP Discovery — OIDC metadata discovery + JWT helpers.
//!
//! OIDC Discovery §4.1: `{issuer}/.well-known/openid-configuration` — path
//! APPEND, not replace. Trailing-slash base + relative path is the fix for
//! Azure AD, Okta custom auth servers, and Keycloak realms.

use base64::Engine;
use reqwest::Client;
use serde::Deserialize;
use std::time::Duration;
use thiserror::Error;
use url::Url;

const IDP_REQUEST_TIMEOUT_MS: u64 = 30_000;

// ── Error type ────────────────────────────────────────────────────────────

#[derive(Debug, Error)]
pub enum OidcDiscoveryError {
    #[error("OIDC discovery failed: HTTP {0}")]
    Http(u16),
    #[error("OIDC discovery failed: {0}")]
    Request(#[from] reqwest::Error),
    #[error("OIDC discovery returned non-JSON at {0} (captive portal?)")]
    NonJson(String),
    #[error("invalid OIDC metadata: {0}")]
    InvalidMetadata(String),
    #[error("refusing non-HTTPS token endpoint: {0}")]
    NonHttpsTokenEndpoint(String),
}

// ── OIDC Discovery Metadata ───────────────────────────────────────────────

/// Subset of OIDC Discovery metadata needed for XAA login.
#[derive(Debug, Clone, Deserialize)]
pub struct OidcDiscoveryMetadata {
    pub issuer: String,
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    pub token_endpoint_auth_methods_supported: Option<Vec<String>>,
    pub code_challenge_methods_supported: Option<Vec<String>>,
}

/// Discover OIDC metadata from the IdP issuer.
pub async fn discover_oidc(idp_issuer: &str) -> Result<OidcDiscoveryMetadata, OidcDiscoveryError> {
    let base = if idp_issuer.ends_with('/') {
        idp_issuer.to_string()
    } else {
        format!("{}/", idp_issuer)
    };
    let url = Url::parse_with_params(
        ".well-known/openid-configuration",
        Vec::<(String, String)>::new(),
    )
    .unwrap_or_else(|_| {
        Url::parse(&format!("{}.well-known/openid-configuration", base))
            .expect("valid URL construction")
    });
    // Use string construction since Url::parse_with_params doesn't handle
    // relative resolution the way we need.
    let url_str = format!("{}.well-known/openid-configuration", base);

    let client = Client::builder()
        .timeout(Duration::from_millis(IDP_REQUEST_TIMEOUT_MS))
        .build()
        .unwrap_or_else(|_| Client::new());

    let res = client
        .get(&url_str)
        .header("Accept", "application/json")
        .send()
        .await?;

    let status = res.status();
    if !status.is_success() {
        return Err(OidcDiscoveryError::Http(status.as_u16()));
    }

    let raw: serde_json::Value = res
        .json()
        .await
        .map_err(|_| OidcDiscoveryError::NonJson(url_str))?;

    let metadata: OidcDiscoveryMetadata = serde_json::from_value(raw)
        .map_err(|e| OidcDiscoveryError::InvalidMetadata(e.to_string()))?;

    if Url::parse(&metadata.token_endpoint)
        .map(|u| u.scheme() != "https")
        .unwrap_or(true)
    {
        return Err(OidcDiscoveryError::NonHttpsTokenEndpoint(
            metadata.token_endpoint.clone(),
        ));
    }

    Ok(metadata)
}

// ── URL normalization ─────────────────────────────────────────────────────

/// Normalize an IdP issuer URL for use as a cache key: strip trailing slashes,
/// lowercase host.
pub fn issuer_key(issuer: &str) -> String {
    match Url::parse(issuer) {
        Ok(u) => {
            let path = u.path().trim_end_matches('/').to_string();
            let mut u = u;
            u.set_path(&path);
            let host = u.host_str().map(|h| h.to_lowercase());
            if let (Some(h), None) = (host, u.port()) {
                // No port — set lowercased host.
                // Url doesn't have a set_host method, so we serialize and reparse.
            }
            let mut s = u.to_string();
            // Trim trailing slash after host-only URLs.
            if s.ends_with('/') {
                s.pop();
            }
            s
        }
        Err(_) => issuer.trim_end_matches('/').to_string(),
    }
}

// ── JWT exp claim extraction ──────────────────────────────────────────────

/// Decode the exp claim from a JWT without verifying its signature.
/// Returns `None` if parsing fails or exp is absent. Used only for cache TTL.
///
/// Why no signature/iss/aud/nonce validation: per SEP-990, this id_token
/// is the RFC 8693 subject_token in a token-exchange at the IdP's own
/// token endpoint. The IdP validates its own token there.
pub fn jwt_exp(jwt: &str) -> Option<u64> {
    let parts: Vec<&str> = jwt.split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    let decoded = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(parts[1])
        .ok()?;
    let payload: serde_json::Value = serde_json::from_slice(&decoded).ok()?;
    payload.get("exp")?.as_u64()
}
