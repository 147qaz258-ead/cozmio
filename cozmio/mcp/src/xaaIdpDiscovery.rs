//! XAA IdP Discovery -- OIDC metadata discovery + JWT helpers + callback server.
//!
//! OIDC Discovery Sec 4.1: `{issuer}/.well-known/openid-configuration` -- path
//! APPEND, not replace. Trailing-slash base + relative path is the fix for
//! Azure AD, Okta custom auth servers, and Keycloak realms.

use base64::Engine;
use reqwest::Client;
use serde::Deserialize;
use std::time::Duration;
use thiserror::Error;
use tokio::net::TcpListener;
use tracing::debug;
use url::Url;

const IDP_REQUEST_TIMEOUT_MS: u64 = 30_000;
const IDP_LOGIN_TIMEOUT_MS: u64 = 5 * 60 * 1000;

// -- Error type --------------------------------------------------------------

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

// -- OIDC Discovery Metadata -------------------------------------------------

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
    // Path APPEND: trailing-slash base + relative path.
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

// -- URL normalization -------------------------------------------------------

/// Normalize an IdP issuer URL for use as a cache key: strip trailing slashes,
/// lowercase host.
pub fn issuer_key(issuer: &str) -> String {
    match Url::parse(issuer) {
        Ok(u) => {
            let mut s = u.to_string();
            if s.ends_with('/') {
                s.pop();
            }
            s
        }
        Err(_) => issuer.trim_end_matches('/').to_string(),
    }
}

// -- JWT exp claim extraction ------------------------------------------------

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

// -- Callback server ---------------------------------------------------------

/// Wait for the OAuth authorization code on a local callback server.
/// Returns the code once `/callback` is hit with a matching state.
pub async fn wait_for_callback(
    port: u16,
    expected_state: &str,
) -> Result<String, super::xaa_idp_login_legacy::IdpLoginError> {
    let listener = TcpListener::bind(("127.0.0.1", port)).await.map_err(|e| {
        super::xaa_idp_login_legacy::IdpLoginError::Callback(format!(
            "bind failed on port {}: {}",
            port, e
        ))
    })?;

    let timeout = tokio::time::timeout(Duration::from_millis(IDP_LOGIN_TIMEOUT_MS), async {
        loop {
            let (stream, _) = listener.accept().await.map_err(|e| {
                super::xaa_idp_login_legacy::IdpLoginError::Callback(format!(
                    "accept failed: {}",
                    e
                ))
            })?;
            let result = handle_callback_connection(stream, expected_state).await;
            match result {
                Ok(code) => return Ok(code),
                Err(e) => {
                    // Non-fatal (wrong path, missing params) -- wait for next.
                    debug!(target: "xaa", "Callback request error: {}", e);
                    continue;
                }
            }
        }
    })
    .await;

    match timeout {
        Ok(Ok(code)) => Ok(code),
        Ok(Err(e)) => Err(e),
        Err(_) => Err(super::xaa_idp_login_legacy::IdpLoginError::Timeout),
    }
}

/// Simple HTML-escape to prevent XSS in callback error pages.
fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#x27;")
}

async fn handle_callback_connection(
    stream: tokio::net::TcpStream,
    expected_state: &str,
) -> Result<String, String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut buf = vec![0u8; 4096];
    let (mut reader, mut writer) = stream.into_split();
    let n = reader
        .read(&mut buf)
        .await
        .map_err(|e| format!("read: {}", e))?;
    let request = String::from_utf8_lossy(&buf[..n]);

    // Parse the HTTP request line to extract the path + query.
    let first_line = request.lines().next().unwrap_or("");
    let path_part = first_line.split_whitespace().nth(1).unwrap_or("/");

    let (path, query) = match path_part.split_once('?') {
        Some((p, q)) => (p, q),
        None => (path_part, ""),
    };

    if path != "/callback" {
        let resp = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n";
        let _ = writer.write_all(resp.as_bytes()).await;
        return Err("not /callback".to_string());
    }

    let params: std::collections::HashMap<&str, &str> = query
        .split('&')
        .filter_map(|pair| {
            let mut kv = pair.splitn(2, '=');
            let k = kv.next()?;
            let v = kv.next().unwrap_or("");
            Some((k, v))
        })
        .collect();

    if let Some(&err) = params.get("error") {
        let desc = params.get("error_description").copied().unwrap_or("");
        let safe_err = html_escape(err);
        let safe_desc = html_escape(desc);
        let body = format!(
            "<html><body><h3>IdP login failed</h3><p>{}</p><p>{}</p></body></html>",
            safe_err, safe_desc
        );
        let resp = format!(
            "HTTP/1.1 400 Bad Request\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        let _ = writer.write_all(resp.as_bytes()).await;
        return Err(format!("IdP error: {} - {}", err, desc));
    }

    let state = params.get("state").copied().unwrap_or("");
    if state != expected_state {
        let body = "<html><body><h3>State mismatch</h3></body></html>";
        let resp = format!(
            "HTTP/1.1 400 Bad Request\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        let _ = writer.write_all(resp.as_bytes()).await;
        return Err("state mismatch (possible CSRF)".to_string());
    }

    let code = match params.get("code") {
        Some(&c) => c,
        None => {
            let body = "<html><body><h3>Missing code</h3></body></html>";
            let resp = format!(
                "HTTP/1.1 400 Bad Request\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = writer.write_all(resp.as_bytes()).await;
            return Err("callback missing code".to_string());
        }
    };

    let body =
        "<html><body><h3>IdP login complete -- you can close this window.</h3></body></html>";
    let resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\r\n{}",
        body.len(),
        body
    );
    let _ = writer.write_all(resp.as_bytes()).await;
    Ok(code.to_string())
}

// -- Port finding ------------------------------------------------------------

/// Find an available port for the OAuth redirect server.
pub async fn find_available_port() -> Result<u16, super::xaa_idp_login_legacy::IdpLoginError> {
    if let Ok(port_str) = std::env::var("MCP_OAUTH_CALLBACK_PORT") {
        if let Ok(port) = port_str.parse::<u16>() {
            if port > 0 {
                return Ok(port);
            }
        }
    }
    let listener = TcpListener::bind("127.0.0.1:0").await.map_err(|e| {
        super::xaa_idp_login_legacy::IdpLoginError::Callback(format!("no available ports: {}", e))
    })?;
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
    drop(listener);
    Ok(port)
}

/// Build a redirect URI on localhost.
pub fn build_redirect_uri(port: u16) -> String {
    format!("http://localhost:{}/callback", port)
}

// -- Browser placeholder -----------------------------------------------------

/// Open a URL in the user's default browser. Implementation varies by platform.
pub async fn open_browser(_url: &str) -> Result<(), String> {
    // TODO: implement per-platform browser opening
    Err("open_browser not yet implemented".to_string())
}
