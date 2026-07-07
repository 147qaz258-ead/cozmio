//! Cross-App Access (XAA) — Layer-2 exchange ops + discovery + error types
//!
//! Spec refs:
//!   - ID-JAG (IETF draft): https://datatracker.ietf.org/doc/draft-ietf-oauth-identity-assertion-authz-grant/
//!   - MCP ext-auth (SEP-990)
//!   - RFC 8693 (Token Exchange), RFC 7523 (JWT Bearer), RFC 9728 (PRM)

use base64::Engine;
use reqwest::Client;
use serde::Deserialize;
use thiserror::Error;
use url::Url;

// ── Grant type / token type constants ─────────────────────────────────────

pub const TOKEN_EXCHANGE_GRANT: &str = "urn:ietf:params:oauth:grant-type:token-exchange";
pub const JWT_BEARER_GRANT: &str = "urn:ietf:params:oauth:grant-type:jwt-bearer";
pub const ID_JAG_TOKEN_TYPE: &str = "urn:ietf:params:oauth:token-type:id-jag";
pub const ID_TOKEN_TYPE: &str = "urn:ietf:params:oauth:token-type:id_token";

// ── Sensitive-token redaction ─────────────────────────────────────────────

const SENSITIVE_KEYS: &[&str] = &[
    "access_token",
    "refresh_token",
    "id_token",
    "assertion",
    "subject_token",
    "client_secret",
];

/// Redact known sensitive token values from a string for safe logging.
pub fn redact_tokens(raw: &str) -> String {
    let mut out = raw.to_string();
    for key in SENSITIVE_KEYS {
        let pattern = format!("\"{}\"", key);
        if let Some(start) = out.find(&pattern) {
            if let Some(val_start) = out[start..].find("\":\"") {
                let abs = start + val_start + 3;
                if let Some(val_end) = out[abs..].find('"') {
                    out = format!("{}\"[REDACTED]\"{}", &out[..abs], &out[abs + val_end..]);
                }
            }
        }
    }
    out
}

// ── Error types ───────────────────────────────────────────────────────────

/// Errors raised during the XAA token-exchange leg.
/// Carries `should_clear_id_token` so callers can decide whether to drop
/// the cached id_token based on OAuth error semantics.
#[derive(Debug, Error)]
pub enum XaaError {
    #[error("XAA: token exchange failed: {message}")]
    TokenExchange {
        message: String,
        should_clear_id_token: bool,
    },
    #[error("XAA: jwt-bearer grant failed: {0}")]
    JwtBearer(String),
    #[error("XAA: discovery failed: {0}")]
    Discovery(String),
    #[error("XAA: request failed: {0}")]
    Request(#[from] reqwest::Error),
}

// ── Serde response types (replacing Zod schemas) ──────────────────────────

/// RFC 8693 Token Exchange response.
#[derive(Debug, Clone, Deserialize)]
pub struct TokenExchangeResponse {
    pub access_token: Option<String>,
    pub issued_token_type: Option<String>,
    pub expires_in: Option<u64>,
    pub scope: Option<String>,
}

/// RFC 7523 JWT Bearer response.
#[derive(Debug, Clone, Deserialize)]
pub struct JwtBearerResponse {
    pub access_token: String,
    #[serde(default = "default_bearer")]
    pub token_type: String,
    pub expires_in: Option<u64>,
    pub scope: Option<String>,
    pub refresh_token: Option<String>,
}

fn default_bearer() -> String {
    "Bearer".to_string()
}

// ── Discovery types ───────────────────────────────────────────────────────

/// RFC 9728 Protected Resource Metadata.
#[derive(Debug, Clone, Deserialize)]
pub struct ProtectedResourceMetadata {
    pub resource: String,
    pub authorization_servers: Vec<String>,
}

/// RFC 8414 Authorization Server Metadata (subset used by XAA).
#[derive(Debug, Clone, Deserialize)]
pub struct AuthorizationServerMetadata {
    pub issuer: String,
    pub token_endpoint: String,
    pub grant_types_supported: Option<Vec<String>>,
    pub token_endpoint_auth_methods_supported: Option<Vec<String>>,
}

/// JWT Auth Grant result.
#[derive(Debug, Clone)]
pub struct JwtAuthGrantResult {
    pub jwt_auth_grant: String,
    pub expires_in: Option<u64>,
    pub scope: Option<String>,
}

/// JWT Bearer token result.
#[derive(Debug, Clone)]
pub struct JwtBearerTokenResult {
    pub access_token: String,
    pub token_type: String,
    pub expires_in: Option<u64>,
    pub scope: Option<String>,
    pub refresh_token: Option<String>,
}

/// Auth method for the JWT Bearer grant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthMethod {
    ClientSecretBasic,
    ClientSecretPost,
}

// ── URL normalization (RFC 8414 §3.3 / RFC 9728 §3.3) ────────────────────

pub fn normalize_url(url: &str) -> String {
    match Url::parse(url) {
        Ok(u) => {
            let mut s = u.to_string();
            if s.ends_with('/') {
                s.pop();
            }
            s
        }
        Err(_) => url.trim_end_matches('/').to_string(),
    }
}

// ── Layer 2: Discovery ────────────────────────────────────────────────────

/// RFC 9728 PRM discovery + resource-mismatch validation.
pub async fn discover_protected_resource(
    client: &Client,
    server_url: &str,
) -> Result<ProtectedResourceMetadata, XaaError> {
    let prm_url = format!(
        "{}/.well-known/oauth-protected-resource",
        server_url.trim_end_matches('/')
    );
    let res = client
        .get(&prm_url)
        .send()
        .await
        .map_err(|e| XaaError::Discovery(format!("PRM discovery request failed: {}", e)))?;

    if !res.status().is_success() {
        return Err(XaaError::Discovery(format!(
            "PRM discovery failed: HTTP {}",
            res.status()
        )));
    }

    let prm: ProtectedResourceMetadata = res
        .json()
        .await
        .map_err(|e| XaaError::Discovery(format!("PRM discovery returned non-JSON: {}", e)))?;

    if prm.resource.is_empty() || prm.authorization_servers.is_empty() {
        return Err(XaaError::Discovery(
            "PRM missing resource or authorization_servers".to_string(),
        ));
    }

    if normalize_url(&prm.resource) != normalize_url(server_url) {
        return Err(XaaError::Discovery(format!(
            "PRM resource mismatch: expected {}, got {}",
            server_url, prm.resource
        )));
    }

    Ok(prm)
}

/// AS metadata discovery (RFC 8414 + OIDC fallback) + issuer-mismatch validation.
pub async fn discover_authorization_server(
    client: &Client,
    as_url: &str,
) -> Result<AuthorizationServerMetadata, XaaError> {
    let meta_url = format!(
        "{}/.well-known/oauth-authorization-server",
        as_url.trim_end_matches('/')
    );
    let res = client
        .get(&meta_url)
        .send()
        .await
        .map_err(|e| XaaError::Discovery(format!("AS metadata request failed: {}", e)))?;

    if !res.status().is_success() {
        return Err(XaaError::Discovery(format!(
            "AS metadata discovery failed: HTTP {} at {}",
            res.status(),
            as_url
        )));
    }

    let meta: AuthorizationServerMetadata = res
        .json()
        .await
        .map_err(|e| XaaError::Discovery(format!("AS metadata returned non-JSON: {}", e)))?;

    if meta.issuer.is_empty() || meta.token_endpoint.is_empty() {
        return Err(XaaError::Discovery(format!(
            "no valid metadata at {}",
            as_url
        )));
    }

    if normalize_url(&meta.issuer) != normalize_url(as_url) {
        return Err(XaaError::Discovery(format!(
            "issuer mismatch: expected {}, got {}",
            as_url, meta.issuer
        )));
    }

    // RFC 8414 §3.3 / RFC 9728 §3 require HTTPS.
    if Url::parse(&meta.token_endpoint)
        .map(|u| u.scheme() != "https")
        .unwrap_or(true)
    {
        return Err(XaaError::Discovery(format!(
            "refusing non-HTTPS token endpoint: {}",
            meta.token_endpoint
        )));
    }

    Ok(meta)
}

// ── Layer 2: Exchange ─────────────────────────────────────────────────────

/// Parameters for RFC 8693 Token Exchange.
pub struct TokenExchangeParams {
    pub token_endpoint: String,
    pub audience: String,
    pub resource: String,
    pub id_token: String,
    pub client_id: String,
    pub client_secret: Option<String>,
    pub scope: Option<String>,
}

/// RFC 8693 Token Exchange at the IdP: id_token -> ID-JAG.
pub async fn request_jwt_authorization_grant(
    client: &Client,
    params: &TokenExchangeParams,
) -> Result<JwtAuthGrantResult, XaaError> {
    let mut form: Vec<(String, String)> = vec![
        ("grant_type".into(), TOKEN_EXCHANGE_GRANT.into()),
        ("requested_token_type".into(), ID_JAG_TOKEN_TYPE.into()),
        ("audience".into(), params.audience.clone()),
        ("resource".into(), params.resource.clone()),
        ("subject_token".into(), params.id_token.clone()),
        ("subject_token_type".into(), ID_TOKEN_TYPE.into()),
        ("client_id".into(), params.client_id.clone()),
    ];
    if let Some(ref secret) = params.client_secret {
        form.push(("client_secret".into(), secret.clone()));
    }
    if let Some(ref scope) = params.scope {
        form.push(("scope".into(), scope.clone()));
    }

    let res = client
        .post(&params.token_endpoint)
        .form(&form)
        .send()
        .await?;

    let status = res.status();
    if !status.is_success() {
        let body = res.text().await.unwrap_or_default();
        let redacted = redact_tokens(&body);
        let truncated = &redacted[..redacted.len().min(200)];
        let should_clear = status.as_u16() < 500;
        return Err(XaaError::TokenExchange {
            message: format!("HTTP {}: {}", status, truncated),
            should_clear_id_token: should_clear,
        });
    }

    let raw: serde_json::Value = res.json().await.map_err(|_| XaaError::TokenExchange {
        message: format!(
            "returned non-JSON (captive portal?) at {}",
            params.token_endpoint
        ),
        should_clear_id_token: false,
    })?;

    let exchange: TokenExchangeResponse =
        serde_json::from_value(raw.clone()).map_err(|e| XaaError::TokenExchange {
            message: format!(
                "response did not match expected shape: {} — {}",
                e,
                redact_tokens(&raw.to_string())
            ),
            should_clear_id_token: true,
        })?;

    let access_token = exchange
        .access_token
        .ok_or_else(|| XaaError::TokenExchange {
            message: format!("missing access_token: {}", redact_tokens(&raw.to_string())),
            should_clear_id_token: true,
        })?;

    if exchange.issued_token_type.as_deref() != Some(ID_JAG_TOKEN_TYPE) {
        return Err(XaaError::TokenExchange {
            message: format!(
                "unexpected issued_token_type: {:?}",
                exchange.issued_token_type
            ),
            should_clear_id_token: true,
        });
    }

    Ok(JwtAuthGrantResult {
        jwt_auth_grant: access_token,
        expires_in: exchange.expires_in,
        scope: exchange.scope,
    })
}

/// Parameters for RFC 7523 JWT Bearer Grant.
pub struct JwtBearerParams {
    pub token_endpoint: String,
    pub assertion: String,
    pub client_id: String,
    pub client_secret: String,
    pub auth_method: AuthMethod,
    pub scope: Option<String>,
}

/// RFC 7523 JWT Bearer Grant at the AS: ID-JAG -> access_token.
pub async fn exchange_jwt_auth_grant(
    client: &Client,
    params: &JwtBearerParams,
) -> Result<JwtBearerTokenResult, XaaError> {
    let mut form: Vec<(String, String)> = vec![
        ("grant_type".into(), JWT_BEARER_GRANT.into()),
        ("assertion".into(), params.assertion.clone()),
    ];
    if let Some(ref scope) = params.scope {
        form.push(("scope".into(), scope.clone()));
    }

    let req = if params.auth_method == AuthMethod::ClientSecretBasic {
        let basic_auth = base64::engine::general_purpose::STANDARD.encode(format!(
            "{}:{}",
            urlencoding::encode(&params.client_id),
            urlencoding::encode(&params.client_secret)
        ));
        client
            .post(&params.token_endpoint)
            .header("Authorization", format!("Basic {}", basic_auth))
            .form(&form)
    } else {
        form.push(("client_id".into(), params.client_id.clone()));
        form.push(("client_secret".into(), params.client_secret.clone()));
        client.post(&params.token_endpoint).form(&form)
    };

    let res = req.send().await?;
    let status = res.status();
    if !status.is_success() {
        let body = res.text().await.unwrap_or_default();
        let redacted = redact_tokens(&body);
        let truncated = &redacted[..redacted.len().min(200)];
        return Err(XaaError::JwtBearer(format!(
            "HTTP {}: {}",
            status, truncated
        )));
    }

    let raw: serde_json::Value = res.json().await.map_err(|e| {
        XaaError::JwtBearer(format!(
            "returned non-JSON (captive portal?) at {}: {}",
            params.token_endpoint, e
        ))
    })?;

    let tokens: JwtBearerResponse = serde_json::from_value(raw.clone()).map_err(|e| {
        XaaError::JwtBearer(format!(
            "response did not match expected shape: {} — {}",
            e,
            redact_tokens(&raw.to_string())
        ))
    })?;

    Ok(JwtBearerTokenResult {
        access_token: tokens.access_token,
        token_type: tokens.token_type,
        expires_in: tokens.expires_in,
        scope: tokens.scope,
        refresh_token: tokens.refresh_token,
    })
}
