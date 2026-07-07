//! XAA IdP Login -- acquires an OIDC id_token from an enterprise IdP via the
//! standard authorization_code + PKCE flow, then caches it by IdP issuer.
//!
//! OIDC discovery + JWT helpers live in [`crate::xaa_idp_discovery_legacy`].

use crate::xaa_idp_discovery_legacy::{discover_oidc, issuer_key, jwt_exp};
use base64::Engine;
use rand::RngCore;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::Digest;
use std::collections::HashMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tracing::debug;

const IDP_LOGIN_TIMEOUT_MS: u64 = 5 * 60 * 1000;
const IDP_REQUEST_TIMEOUT_MS: u64 = 30_000;
const ID_TOKEN_EXPIRY_BUFFER_S: u64 = 60;

// -- Settings & config -------------------------------------------------------

/// XAA IdP settings from configuration.
#[derive(Debug, Clone, Deserialize)]
pub struct XaaIdpSettings {
    pub issuer: String,
    pub client_id: String,
    pub callback_port: Option<u16>,
}

/// Whether XAA is enabled (env-gated).
pub fn is_xaa_enabled() -> bool {
    std::env::var("CLAUDE_CODE_ENABLE_XAA")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

// -- Secure storage trait ----------------------------------------------------

/// Abstraction over secure credential storage (keychain, credential manager, etc.).
pub trait SecureStorage: Send + Sync {
    /// Read the full storage contents.
    fn read(&self) -> Option<SecureStorageData>;
    /// Write the full storage contents.
    fn update(&self, data: &SecureStorageData) -> Result<(), String>;
}

/// The shape of data stored in secure storage.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SecureStorageData {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mcp_xaa_idp: Option<HashMap<String, IdpTokenEntry>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mcp_xaa_idp_config: Option<HashMap<String, IdpConfigEntry>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IdpTokenEntry {
    pub id_token: String,
    pub expires_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IdpConfigEntry {
    pub client_secret: String,
}

// -- Cache operations --------------------------------------------------------

/// Read a cached id_token for the given IdP issuer.
/// Returns `None` if missing or within the expiry buffer.
pub fn get_cached_idp_id_token(storage: &dyn SecureStorage, idp_issuer: &str) -> Option<String> {
    let data = storage.read()?;
    let map = data.mcp_xaa_idp.as_ref()?;
    let entry = map.get(&issuer_key(idp_issuer))?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    let remaining_ms = entry.expires_at.saturating_sub(now);
    if remaining_ms <= ID_TOKEN_EXPIRY_BUFFER_S * 1000 {
        return None;
    }
    Some(entry.id_token.clone())
}

fn save_idp_id_token(
    storage: &dyn SecureStorage,
    idp_issuer: &str,
    id_token: &str,
    expires_at: u64,
) {
    let mut data = storage.read().unwrap_or_default();
    let map = data.mcp_xaa_idp.get_or_insert_with(HashMap::new);
    map.insert(
        issuer_key(idp_issuer),
        IdpTokenEntry {
            id_token: id_token.to_string(),
            expires_at,
        },
    );
    let _ = storage.update(&data);
}

/// Save an externally-obtained id_token into the XAA cache.
/// Parses the JWT's exp claim for cache TTL. Returns the computed `expires_at`.
pub fn save_idp_id_token_from_jwt(
    storage: &dyn SecureStorage,
    idp_issuer: &str,
    id_token: &str,
) -> u64 {
    let exp = jwt_exp(id_token);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    let expires_at = exp.map(|e| e * 1000).unwrap_or(now + 3600 * 1000);
    save_idp_id_token(storage, idp_issuer, id_token, expires_at);
    expires_at
}

/// Remove the cached id_token for the given issuer.
pub fn clear_idp_id_token(storage: &dyn SecureStorage, idp_issuer: &str) {
    let mut data = match storage.read() {
        Some(d) => d,
        None => return,
    };
    let key = issuer_key(idp_issuer);
    if let Some(ref mut map) = data.mcp_xaa_idp {
        map.remove(&key);
    }
    let _ = storage.update(&data);
}

/// Save an IdP client secret to secure storage, keyed by issuer.
pub fn save_idp_client_secret(
    storage: &dyn SecureStorage,
    idp_issuer: &str,
    client_secret: &str,
) -> Result<(), String> {
    let mut data = storage.read().unwrap_or_default();
    let map = data.mcp_xaa_idp_config.get_or_insert_with(HashMap::new);
    map.insert(
        issuer_key(idp_issuer),
        IdpConfigEntry {
            client_secret: client_secret.to_string(),
        },
    );
    storage.update(&data)
}

/// Read the IdP client secret for the given issuer.
pub fn get_idp_client_secret(storage: &dyn SecureStorage, idp_issuer: &str) -> Option<String> {
    let data = storage.read()?;
    let map = data.mcp_xaa_idp_config.as_ref()?;
    map.get(&issuer_key(idp_issuer))
        .map(|e| e.client_secret.clone())
}

/// Remove the IdP client secret for the given issuer.
pub fn clear_idp_client_secret(storage: &dyn SecureStorage, idp_issuer: &str) {
    let mut data = match storage.read() {
        Some(d) => d,
        None => return,
    };
    let key = issuer_key(idp_issuer);
    if let Some(ref mut map) = data.mcp_xaa_idp_config {
        map.remove(&key);
    }
    let _ = storage.update(&data);
}

// -- Error type --------------------------------------------------------------

#[derive(Debug, thiserror::Error)]
pub enum IdpLoginError {
    #[error("XAA IdP: login timed out")]
    Timeout,
    #[error("XAA IdP: callback error: {0}")]
    Callback(String),
    #[error("XAA IdP: {0}")]
    Discovery(#[from] crate::xaa_idp_discovery_legacy::OidcDiscoveryError),
    #[error("XAA IdP: request failed: {0}")]
    Request(#[from] reqwest::Error),
    #[error("XAA IdP: {0}")]
    Other(String),
}

// -- Login flow --------------------------------------------------------------

/// Options for acquiring an id_token from the IdP.
pub struct IdpLoginOptions {
    pub idp_issuer: String,
    pub idp_client_id: String,
    pub idp_client_secret: Option<String>,
    pub callback_port: Option<u16>,
    /// Called with the authorization URL before opening the browser.
    pub on_authorization_url: Option<Box<dyn FnOnce(&str) + Send>>,
    /// If true, don't auto-open the browser.
    pub skip_browser_open: bool,
}

/// Acquire an id_token from the IdP: return cached if valid, otherwise run
/// the full OIDC authorization_code + PKCE flow (one browser pop).
pub async fn acquire_idp_id_token(
    storage: &dyn SecureStorage,
    mut opts: IdpLoginOptions,
) -> Result<String, IdpLoginError> {
    let idp_issuer = &opts.idp_issuer;

    // Check cache first.
    if let Some(cached) = get_cached_idp_id_token(storage, idp_issuer) {
        debug!(target: "xaa", "Using cached id_token for {}", idp_issuer);
        return Ok(cached);
    }

    debug!(target: "xaa", "No cached id_token for {}; starting OIDC login", idp_issuer);

    let metadata = discover_oidc(idp_issuer).await?;
    let port = opts
        .callback_port
        .unwrap_or(crate::xaa_idp_discovery_legacy::find_available_port().await?);
    let redirect_uri = crate::xaa_idp_discovery_legacy::build_redirect_uri(port);

    // Generate PKCE code_verifier + state.
    let mut code_verifier_bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut code_verifier_bytes);
    let code_verifier =
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(code_verifier_bytes);

    let mut state_bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut state_bytes);
    let state = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(state_bytes);

    // Compute code_challenge (S256).
    let digest = sha2::Sha256::digest(code_verifier.as_bytes());
    let code_challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(digest);

    // Build the authorization URL.
    let mut auth_url = url::Url::parse(&metadata.authorization_endpoint)
        .map_err(|e| IdpLoginError::Other(format!("invalid authorization_endpoint: {}", e)))?;
    {
        let mut query = auth_url.query_pairs_mut();
        query.append_pair("response_type", "code");
        query.append_pair("client_id", &opts.idp_client_id);
        query.append_pair("redirect_uri", &redirect_uri);
        query.append_pair("scope", "openid");
        query.append_pair("state", &state);
        query.append_pair("code_challenge", &code_challenge);
        query.append_pair("code_challenge_method", "S256");
    }

    let auth_url_str = auth_url.to_string();

    // Notify caller and open browser.
    if let Some(on_url) = opts.on_authorization_url.take() {
        on_url(&auth_url_str);
    }
    if !opts.skip_browser_open {
        debug!(target: "xaa", "Opening browser to IdP authorization endpoint");
        let _ = crate::xaa_idp_discovery_legacy::open_browser(&auth_url_str).await;
    }

    // Wait for the callback.
    let authorization_code =
        crate::xaa_idp_discovery_legacy::wait_for_callback(port, &state).await?;

    // Exchange authorization code for tokens via reqwest.
    let client = Client::builder()
        .timeout(Duration::from_millis(IDP_REQUEST_TIMEOUT_MS))
        .build()
        .map_err(|e| IdpLoginError::Other(format!("reqwest client build: {}", e)))?;

    let mut form = vec![
        ("grant_type", "authorization_code".to_string()),
        ("code", authorization_code),
        ("redirect_uri", redirect_uri),
        ("client_id", opts.idp_client_id.clone()),
        ("code_verifier", code_verifier),
    ];
    if let Some(ref secret) = opts.idp_client_secret {
        form.push(("client_secret", secret.clone()));
    }

    let tokens: serde_json::Value = client
        .post(&metadata.token_endpoint)
        .form(&form)
        .send()
        .await?
        .json()
        .await
        .map_err(|e| IdpLoginError::Other(format!("token response non-JSON: {}", e)))?;

    let id_token = tokens["id_token"]
        .as_str()
        .ok_or_else(|| {
            IdpLoginError::Other("token response missing id_token (check scope=openid)".to_string())
        })?
        .to_string();

    // Prefer the id_token's own exp claim; fall back to expires_in.
    let exp_from_jwt = jwt_exp(&id_token);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    let expires_in_ms = tokens["expires_in"].as_u64().unwrap_or(3600) * 1000;
    let expires_at = exp_from_jwt
        .map(|e| e * 1000)
        .unwrap_or(now + expires_in_ms);

    save_idp_id_token(storage, idp_issuer, &id_token, expires_at);
    debug!(
        target: "xaa",
        "Cached id_token for {} (expires at {}ms)",
        idp_issuer, expires_at
    );

    Ok(id_token)
}
