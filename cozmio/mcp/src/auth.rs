//! MCP authentication: OAuth 2.0 + PKCE flow, XAA exchange, and step-up detection.
//!
//! This module implements the main authentication logic for MCP servers that
//! require OAuth 2.0 authorization or XAA (eXtended Authentication Architecture)
//! token exchange. It provides:
//! - `perform_mcp_oauth_flow` — full OAuth 2.0 + PKCE authorization code flow
//! - `ClaudeAuthProvider` — OAuth client provider for the MCP SDK
//! - `perform_mcp_xaa_auth` — XAA identity-provider login and token exchange
//! - `wrap_fetch_with_step_up_detection` — fetch wrapper that detects 401 and
//!   triggers re-authentication
//! - `fetch_auth_server_metadata` — discover OAuth metadata from a server URL

use crate::auth_storage::SecureStorage;
use crate::auth_types::{
    OAuthClientInformation, OAuthClientMetadata, OAuthTokenEntry, SecureStorageData,
};
use base64::Engine;
use rand::RngCore;
use reqwest::Client;
use serde_json::Value;
use sha2::{Digest, Sha256};
use url::Url;

// ---------------------------------------------------------------------------
// Types not yet in auth_types (defined locally until migrated)
// ---------------------------------------------------------------------------

/// Error type for MCP authentication flows.
#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error("HTTP error: {0}")]
    Http(String),
    #[error("Storage error: {0}")]
    Storage(String),
    #[error("Authentication cancelled")]
    Cancelled,
    #[error("{0}")]
    Other(String),
}

/// OAuth token returned by the authorization server.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct OAuthToken {
    pub access_token: String,
    pub token_type: String,
    pub refresh_token: Option<String>,
    pub expires_at: Option<i64>,
    pub scope: Option<String>,
}

impl OAuthToken {
    /// Check if the token has expired.
    pub fn is_expired(&self) -> bool {
        self.expires_at
            .map(|exp| chrono::Utc::now().timestamp() >= exp)
            .unwrap_or(false)
    }
}

/// OAuth token response from the token endpoint.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct OAuthTokenResponse {
    pub access_token: String,
    pub token_type: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub expires_in: Option<u64>,
    #[serde(default)]
    pub scope: Option<String>,
}

/// OAuth authorization server metadata (simplified for auth.rs).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ServerMetadata {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authorization_endpoint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_endpoint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registration_endpoint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scopes_supported: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
}

/// XAA authentication result.
#[derive(Debug, Clone)]
pub struct XaaAuthResult {
    pub access_token: String,
    pub token_type: Option<String>,
    pub refresh_token: Option<String>,
    pub expires_in: Option<u64>,
    pub scope: Option<String>,
}

/// XAA IdP configuration.
#[derive(Debug, Clone)]
pub struct XaaIdpConfig {
    pub issuer: String,
    pub client_id: String,
    pub client_secret: Option<String>,
    pub callback_port: Option<u16>,
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// HTML-escape the minimal set of characters to prevent injection.
fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#x27;")
}

/// Generate a cryptographically random code verifier (43-128 chars, RFC 7636).
fn generate_code_verifier() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// Derive the S256 code challenge from a verifier (RFC 7636 §4.6).
fn derive_code_challenge(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(digest)
}

/// Open the user's browser to a URL. Platform-specific; placeholder for Tauri.
async fn open_browser(url: &str) -> Result<(), AuthError> {
    log::info!("Opening browser for auth: {}", url);
    #[cfg(target_os = "windows")]
    {
        tokio::process::Command::new("cmd")
            .args(["/C", "start", url])
            .spawn()
            .map_err(|e| AuthError::Other(format!("failed to open browser: {e}")))?;
    }
    #[cfg(target_os = "macos")]
    {
        tokio::process::Command::new("open")
            .arg(url)
            .spawn()
            .map_err(|e| AuthError::Other(format!("failed to open browser: {e}")))?;
    }
    #[cfg(target_os = "linux")]
    {
        tokio::process::Command::new("xdg-open")
            .arg(url)
            .spawn()
            .map_err(|e| AuthError::Other(format!("failed to open browser: {e}")))?;
    }
    Ok(())
}

/// Build the default OAuth client metadata for Claude Desktop.
fn build_client_metadata(redirect_uris: Vec<String>) -> OAuthClientMetadata {
    OAuthClientMetadata {
        client_name: Some("Cozmio".to_string()),
        redirect_uris: Some(redirect_uris),
        grant_types: Some(vec!["authorization_code".to_string()]),
        response_types: Some(vec!["code".to_string()]),
        token_endpoint_auth_method: Some("none".to_string()),
        scope: None,
    }
}

// ---------------------------------------------------------------------------
// SecureStorage helpers for OAuthToken
// ---------------------------------------------------------------------------

/// Save an OAuth token into secure storage keyed by server URL.
fn save_oauth_token(
    storage: &dyn SecureStorage,
    server_url: &str,
    token: &OAuthToken,
) -> Result<(), AuthError> {
    let mut data: SecureStorageData = storage.read().ok().flatten().unwrap_or_default();
    let entry = OAuthTokenEntry {
        server_name: String::new(),
        server_url: server_url.to_string(),
        access_token: token.access_token.clone(),
        refresh_token: token.refresh_token.clone(),
        expires_at: token.expires_at.unwrap_or(0),
        scope: token.scope.clone(),
        client_id: None,
        client_secret: None,
        step_up_scope: None,
        discovery_state: None,
    };
    data.mcp_oauth.insert(server_url.to_string(), entry);
    storage
        .update(data)
        .map_err(|e| AuthError::Storage(e.to_string()))
}

/// Load an OAuth token from secure storage keyed by server URL.
fn load_oauth_token(
    storage: &dyn SecureStorage,
    server_url: &str,
) -> Result<Option<OAuthToken>, AuthError> {
    let data: SecureStorageData = match storage.read() {
        Ok(Some(d)) => d,
        Ok(None) => return Ok(None),
        Err(e) => return Err(AuthError::Storage(e.to_string())),
    };
    match data.mcp_oauth.get(server_url) {
        Some(entry) => {
            let token = OAuthToken {
                access_token: entry.access_token.clone(),
                token_type: "Bearer".to_string(),
                refresh_token: entry.refresh_token.clone(),
                expires_at: if entry.expires_at != 0 {
                    Some(entry.expires_at)
                } else {
                    None
                },
                scope: entry.scope.clone(),
            };
            Ok(Some(token))
        }
        None => Ok(None),
    }
}

// ---------------------------------------------------------------------------
// fetch_auth_server_metadata
// ---------------------------------------------------------------------------

/// Discover OAuth authorization server metadata from a server URL.
///
/// Tries RFC 8414 well-known path first, then falls back to the server root.
pub async fn fetch_auth_server_metadata(
    http: &Client,
    server_url: &Url,
) -> Result<ServerMetadata, AuthError> {
    // RFC 8414: well-known path relative to the server origin.
    let well_known = format!(
        "{}://{}/.well-known/oauth-authorization-server{}",
        server_url.scheme(),
        server_url.host_str().unwrap_or("localhost"),
        server_url.path().trim_end_matches('/'),
    );

    // Try well-known first.
    if let Ok(resp) = http.get(&well_known).send().await {
        if resp.status().is_success() {
            if let Ok(meta) = resp.json::<ServerMetadata>().await {
                log::debug!("Found OAuth metadata at well-known endpoint");
                return Ok(meta);
            }
        }
    }

    // Fallback: server root with /.well-known.
    let fallback = format!(
        "{}://{}/.well-known/oauth-authorization-server",
        server_url.scheme(),
        server_url.host_str().unwrap_or("localhost"),
    );
    if let Ok(resp) = http.get(&fallback).send().await {
        if resp.status().is_success() {
            if let Ok(meta) = resp.json::<ServerMetadata>().await {
                log::debug!("Found OAuth metadata at server root well-known");
                return Ok(meta);
            }
        }
    }

    Err(AuthError::Other(
        "No OAuth authorization server metadata found".to_string(),
    ))
}

// ---------------------------------------------------------------------------
// perform_mcp_oauth_flow
// ---------------------------------------------------------------------------

/// Execute the full OAuth 2.0 + PKCE authorization code flow for an MCP server.
///
/// 1. Discover server metadata (or use provided overrides).
/// 2. Register the OAuth client (dynamic registration).
/// 3. Open the browser for user consent.
/// 4. Exchange the authorization code for tokens.
/// 5. Persist tokens via `SecureStorage`.
pub async fn perform_mcp_oauth_flow(
    storage: &dyn SecureStorage,
    http: &Client,
    server_url: &Url,
    scopes: Option<&str>,
    metadata_override: Option<&ServerMetadata>,
) -> Result<OAuthToken, AuthError> {
    let callback_port = crate::oauth_port::find_available_port()
        .await
        .map_err(|e| AuthError::Other(format!("no available callback port: {e}")))?;
    let redirect_uri = format!("http://127.0.0.1:{callback_port}/callback");

    // 1. Metadata
    let meta = match metadata_override {
        Some(m) => m.clone(),
        None => fetch_auth_server_metadata(http, server_url).await?,
    };

    let authorization_endpoint = meta
        .authorization_endpoint
        .as_deref()
        .ok_or_else(|| AuthError::Other("missing authorization_endpoint".into()))?;
    let token_endpoint = meta
        .token_endpoint
        .as_deref()
        .ok_or_else(|| AuthError::Other("missing token_endpoint".into()))?;
    let registration_endpoint = meta.registration_endpoint.as_deref();

    // 2. Dynamic client registration (if supported).
    let client_info = if let Some(reg_url) = registration_endpoint {
        let client_meta = build_client_metadata(vec![redirect_uri.clone()]);
        let resp = http
            .post(reg_url)
            .json(&client_meta)
            .send()
            .await
            .map_err(|e| AuthError::Http(e.to_string()))?;
        if resp.status().is_success() {
            resp.json::<OAuthClientInformation>()
                .await
                .map_err(|e| AuthError::Other(format!("failed to parse registration: {e}")))?
        } else {
            log::warn!("Dynamic registration failed, proceeding without client_id");
            OAuthClientInformation {
                client_id: String::new(),
                client_secret: None,
            }
        }
    } else {
        OAuthClientInformation {
            client_id: String::new(),
            client_secret: None,
        }
    };

    // 3. PKCE
    let code_verifier = generate_code_verifier();
    let code_challenge = derive_code_challenge(&code_verifier);

    // 4. Build authorization URL.
    let mut auth_url = Url::parse(authorization_endpoint)
        .map_err(|e| AuthError::Other(format!("invalid authorization_endpoint: {e}")))?;
    let mut params: Vec<(String, String)> = vec![
        ("response_type".into(), "code".into()),
        ("client_id".into(), client_info.client_id.clone()),
        ("redirect_uri".into(), redirect_uri.clone()),
        ("code_challenge".into(), code_challenge),
        ("code_challenge_method".into(), "S256".into()),
    ];
    if let Some(s) = scopes {
        params.push(("scope".into(), s.to_string()));
    }
    auth_url.query_pairs_mut().extend_pairs(params);

    // 5. Open browser and wait for callback.
    open_browser(auth_url.as_str()).await?;

    // Wait for the authorization code using the XAA callback server.
    let mut state_bytes = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut state_bytes);
    let state = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(state_bytes);
    let code = crate::xaa_idp_login::wait_for_callback(callback_port, &state)
        .await
        .map_err(|e| AuthError::Other(format!("callback wait failed: {e}")))?;

    // 6. Exchange code for tokens.
    let mut token_body: Vec<(&str, String)> = vec![
        ("grant_type", "authorization_code".to_string()),
        ("code", code),
        ("redirect_uri", redirect_uri),
        ("code_verifier", code_verifier),
    ];
    if !client_info.client_id.is_empty() {
        token_body.push(("client_id", client_info.client_id.clone()));
    }

    let resp = http
        .post(token_endpoint)
        .form(&token_body)
        .send()
        .await
        .map_err(|e| AuthError::Http(e.to_string()))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(AuthError::Other(format!(
            "token exchange failed ({status}): {}",
            escape_html(&body)
        )));
    }

    let token_resp: OAuthTokenResponse = resp
        .json()
        .await
        .map_err(|e| AuthError::Other(format!("failed to parse token response: {e}")))?;

    let token = OAuthToken {
        access_token: token_resp.access_token,
        token_type: token_resp.token_type,
        refresh_token: token_resp.refresh_token,
        expires_at: token_resp
            .expires_in
            .map(|secs| chrono::Utc::now().timestamp() + secs as i64),
        scope: token_resp.scope,
    };

    // 7. Persist.
    save_oauth_token(storage, server_url.as_str(), &token)?;

    log::info!("OAuth flow completed for {}", server_url);
    Ok(token)
}

// ---------------------------------------------------------------------------
// ClaudeAuthProvider
// ---------------------------------------------------------------------------

/// OAuth client provider for MCP servers, implementing token lifecycle.
///
/// On first call it launches the full OAuth flow. On subsequent calls it
/// returns the cached token, refreshing when expired.
pub struct ClaudeAuthProvider {
    server_url: Url,
    scopes: Option<String>,
}

impl ClaudeAuthProvider {
    pub fn new(server_url: Url, scopes: Option<String>) -> Self {
        Self { server_url, scopes }
    }

    /// Obtain a valid access token, refreshing or re-authenticating as needed.
    pub async fn get_access_token(
        &self,
        storage: &dyn SecureStorage,
        http: &Client,
    ) -> Result<String, AuthError> {
        // Try cached token first.
        if let Some(token) = load_oauth_token(storage, self.server_url.as_str())? {
            if !token.is_expired() {
                return Ok(token.access_token);
            }
            // Try refresh if we have a refresh token.
            if let Some(_refresh) = token.refresh_token.as_deref() {
                // The full refresh_authorization requires an OAuthSdk, server config,
                // and other params not available here. Fall through to full re-auth.
                log::debug!(
                    "Token expired for {}; falling back to full OAuth flow",
                    self.server_url
                );
            }
        }

        // Full flow.
        let token = perform_mcp_oauth_flow(
            storage,
            http,
            &self.server_url,
            self.scopes.as_deref(),
            None,
        )
        .await?;

        Ok(token.access_token)
    }
}

// ---------------------------------------------------------------------------
// perform_mcp_xaa_auth
// ---------------------------------------------------------------------------

/// Authenticate via XAA (eXtended Authentication Architecture).
///
/// Performs an identity-provider login, then exchanges the IdP token for an
/// MCP access token through the XAA token endpoint.
pub async fn perform_mcp_xaa_auth(
    storage: &dyn SecureStorage,
    http: &Client,
    server_url: &Url,
    idp_config: &XaaIdpConfig,
) -> Result<XaaAuthResult, AuthError> {
    log::info!("Starting XAA auth for {}", server_url);

    // 1. IdP login to obtain an identity token.
    //    We inline the OIDC + PKCE flow here because xaa_idp_login::acquire_idp_id_token
    //    requires xaa_idp_login::SecureStorage which has a different trait signature
    //    than auth_storage::SecureStorage.
    let idp_metadata = crate::xaa_idp_discovery::discover_oidc(&idp_config.issuer)
        .await
        .map_err(|e| AuthError::Other(format!("IdP OIDC discovery failed: {e}")))?;

    let callback_port = match idp_config.callback_port {
        Some(p) => p,
        None => crate::xaa_idp_login::find_available_port()
            .await
            .map_err(|e| AuthError::Other(format!("no available callback port: {e}")))?,
    };
    let redirect_uri = crate::xaa_idp_login::build_redirect_uri(callback_port);

    // PKCE
    let mut code_verifier_bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut code_verifier_bytes);
    let code_verifier =
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(code_verifier_bytes);

    let mut state_bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut state_bytes);
    let state = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(state_bytes);

    let digest = Sha256::digest(code_verifier.as_bytes());
    let code_challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(digest);

    // Build authorization URL
    let mut auth_url = Url::parse(&idp_metadata.authorization_endpoint)
        .map_err(|e| AuthError::Other(format!("invalid IdP authorization_endpoint: {e}")))?;
    {
        let mut query = auth_url.query_pairs_mut();
        query.append_pair("response_type", "code");
        query.append_pair("client_id", &idp_config.client_id);
        query.append_pair("redirect_uri", &redirect_uri);
        query.append_pair("scope", "openid");
        query.append_pair("state", &state);
        query.append_pair("code_challenge", &code_challenge);
        query.append_pair("code_challenge_method", "S256");
    }

    // Open browser
    open_browser(auth_url.as_str()).await?;

    // Wait for callback
    let authorization_code = crate::xaa_idp_login::wait_for_callback(callback_port, &state)
        .await
        .map_err(|e| AuthError::Other(format!("IdP callback failed: {e}")))?;

    // Exchange authorization code for IdP tokens
    let mut idp_form = vec![
        ("grant_type", "authorization_code".to_string()),
        ("code", authorization_code),
        ("redirect_uri", redirect_uri),
        ("client_id", idp_config.client_id.clone()),
        ("code_verifier", code_verifier),
    ];
    if let Some(ref secret) = idp_config.client_secret {
        idp_form.push(("client_secret", secret.clone()));
    }

    let idp_tokens: serde_json::Value = http
        .post(&idp_metadata.token_endpoint)
        .form(&idp_form)
        .send()
        .await
        .map_err(|e| AuthError::Http(e.to_string()))?
        .json()
        .await
        .map_err(|e| AuthError::Other(format!("IdP token response non-JSON: {e}")))?;

    let idp_token = idp_tokens["id_token"]
        .as_str()
        .ok_or_else(|| AuthError::Other("IdP token response missing id_token".to_string()))?
        .to_string();

    // 2. Discover the authorization server metadata for the MCP server.
    let prm = crate::xaa_exchange::discover_protected_resource(http, server_url.as_str())
        .await
        .map_err(|e| AuthError::Other(format!("XAA PRM discovery failed: {e}")))?;

    let as_url = prm
        .authorization_servers
        .first()
        .ok_or_else(|| AuthError::Other("no authorization_servers in PRM".into()))?;

    let as_metadata = crate::xaa_exchange::discover_authorization_server(http, as_url)
        .await
        .map_err(|e| AuthError::Other(format!("XAA AS discovery failed: {e}")))?;

    // 3. Exchange IdP token for ID-JAG via RFC 8693 Token Exchange.
    let exchange_params = crate::xaa_exchange::TokenExchangeParams {
        token_endpoint: as_metadata.token_endpoint.clone(),
        audience: server_url.to_string(),
        resource: server_url.to_string(),
        id_token: idp_token.clone(),
        client_id: idp_config.client_id.clone(),
        client_secret: idp_config.client_secret.clone(),
        scope: None,
    };

    let jwt_grant = crate::xaa_exchange::request_jwt_authorization_grant(http, &exchange_params)
        .await
        .map_err(|e| AuthError::Other(format!("XAA token exchange failed: {e}")))?;

    // 4. Exchange ID-JAG for access token via RFC 7523 JWT Bearer.
    let client_secret = idp_config.client_secret.clone().unwrap_or_default();

    let bearer_params = crate::xaa_exchange::JwtBearerParams {
        token_endpoint: as_metadata.token_endpoint.clone(),
        assertion: jwt_grant.jwt_auth_grant,
        client_id: idp_config.client_id.clone(),
        client_secret: client_secret.clone(),
        auth_method: crate::xaa_exchange::AuthMethod::ClientSecretPost,
        scope: jwt_grant.scope.clone(),
    };

    let bearer_result = crate::xaa_exchange::exchange_jwt_auth_grant(http, &bearer_params)
        .await
        .map_err(|e| AuthError::Other(format!("XAA JWT bearer exchange failed: {e}")))?;

    let xaa_result = XaaAuthResult {
        access_token: bearer_result.access_token.clone(),
        token_type: Some(bearer_result.token_type.clone()),
        refresh_token: bearer_result.refresh_token.clone(),
        expires_in: bearer_result.expires_in,
        scope: bearer_result.scope.clone(),
    };

    // 5. Persist the MCP token.
    let token = OAuthToken {
        access_token: xaa_result.access_token.clone(),
        token_type: xaa_result
            .token_type
            .clone()
            .unwrap_or_else(|| "Bearer".into()),
        refresh_token: xaa_result.refresh_token.clone(),
        expires_at: xaa_result
            .expires_in
            .map(|s| chrono::Utc::now().timestamp() + s as i64),
        scope: xaa_result.scope.clone(),
    };
    save_oauth_token(storage, server_url.as_str(), &token)?;

    log::info!("XAA auth completed for {}", server_url);
    Ok(xaa_result)
}

// ---------------------------------------------------------------------------
// wrap_fetch_with_step_up_detection
// ---------------------------------------------------------------------------

/// Fetch wrapper that detects 401 responses and triggers re-authentication.
///
/// If the server returns 401 with an auth challenge, this function will
/// attempt to re-authenticate (OAuth or XAA depending on config) and retry
/// the original request once.
pub async fn wrap_fetch_with_step_up_detection(
    storage: &dyn SecureStorage,
    http: &Client,
    server_url: &Url,
    scopes: Option<&str>,
    idp_config: Option<&XaaIdpConfig>,
    method: reqwest::Method,
    path: &str,
    body: Option<Value>,
) -> Result<reqwest::Response, AuthError> {
    // Attempt the request with cached token.
    let token = match load_oauth_token(storage, server_url.as_str())? {
        Some(t) if !t.is_expired() => t.access_token,
        _ => {
            // No valid cached token — perform auth.
            if let Some(idp) = idp_config {
                perform_mcp_xaa_auth(storage, http, server_url, idp)
                    .await?
                    .access_token
            } else {
                perform_mcp_oauth_flow(storage, http, server_url, scopes, None)
                    .await?
                    .access_token
            }
        }
    };

    let mut req = http.request(method.clone(), path).bearer_auth(&token);
    if let Some(b) = body.clone() {
        req = req.json(&b);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| AuthError::Http(e.to_string()))?;

    // If 401, try to re-authenticate once.
    if resp.status() == reqwest::StatusCode::UNAUTHORIZED {
        log::info!("Received 401, attempting step-up re-auth");

        let new_access_token = if let Some(idp) = idp_config {
            perform_mcp_xaa_auth(storage, http, server_url, idp)
                .await?
                .access_token
        } else {
            perform_mcp_oauth_flow(storage, http, server_url, scopes, None)
                .await?
                .access_token
        };

        let mut retry = http.request(method, path).bearer_auth(&new_access_token);
        if let Some(b) = body {
            retry = retry.json(&b);
        }
        return retry
            .send()
            .await
            .map_err(|e| AuthError::Http(e.to_string()));
    }

    Ok(resp)
}
