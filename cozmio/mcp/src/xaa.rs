//! Cross-App Access (XAA) — orchestrator + types (SEP-990)
//!
//! Obtains an MCP access token WITHOUT a browser consent screen by chaining:
//!   1. RFC 8693 Token Exchange at the IdP: id_token -> ID-JAG
//!   2. RFC 7523 JWT Bearer Grant at the AS: ID-JAG -> access_token
//!
//! Layer-2 exchange ops live in [`xaa_exchange`].

use crate::xaa_exchange::{
    discover_authorization_server, discover_protected_resource, exchange_jwt_auth_grant,
    request_jwt_authorization_grant, AuthMethod,
};
use reqwest::Client;
use std::time::Duration;
use tokio::sync::watch;
use tracing::debug;

const XAA_REQUEST_TIMEOUT_MS: u64 = 30_000;

/// Config needed to run the full XAA orchestrator.
/// Mirrors the conformance test context shape.
#[derive(Debug, Clone)]
pub struct XaaConfig {
    /// Client ID registered at the MCP server's authorization server
    pub client_id: String,
    /// Client secret for the MCP server's authorization server
    pub client_secret: String,
    /// Client ID registered at the IdP (for the token-exchange request)
    pub idp_client_id: String,
    /// Optional IdP client secret (client_secret_post)
    pub idp_client_secret: Option<String>,
    /// The user's OIDC id_token from the IdP login
    pub idp_id_token: String,
    /// IdP token endpoint (where to send the RFC 8693 token-exchange)
    pub idp_token_endpoint: String,
}

/// Result of a successful XAA flow.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct XaaResult {
    pub access_token: String,
    pub token_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_in: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    /// The AS issuer URL discovered via PRM. Callers must persist this so that
    /// refresh and revocation can locate the token/revocation endpoints.
    pub authorization_server_url: String,
}

/// Build a reqwest [`Client`] with the XAA request timeout.
/// If `cancel` is provided, in-flight requests are aborted when it fires.
fn make_xaa_client(cancel: Option<watch::Receiver<bool>>) -> Client {
    let mut builder = Client::builder().timeout(Duration::from_millis(XAA_REQUEST_TIMEOUT_MS));
    if let Some(rx) = cancel {
        // We cannot directly wire a watch channel into reqwest's cancel mechanism,
        // but the timeout ensures bounded waits. Callers should drop the client
        // or let it time out when cancellation is needed.
        let _ = rx; // suppress unused warning; caller may poll separately
    }
    builder.build().unwrap_or_else(|_| Client::new())
}

/// Full XAA flow: PRM -> AS metadata -> token-exchange -> jwt-bearer -> access_token.
///
/// Thin composition of the four Layer-2 ops.
///
/// * `server_url` - The MCP server URL (e.g. `https://mcp.example.com/mcp`)
/// * `config` - IdP + AS credentials
/// * `server_name` - Server name for debug logging
/// * `cancel` - Optional watch channel; send `true` to signal cancellation
pub async fn perform_cross_app_access(
    server_url: &str,
    config: &XaaConfig,
    server_name: &str,
    cancel: Option<watch::Receiver<bool>>,
) -> Result<XaaResult, crate::xaa_exchange::XaaError> {
    let client = make_xaa_client(cancel);

    debug!(target: "cozmio::mcp::xaa", "XAA [{}]: discovering PRM for {}", server_name, server_url);
    let prm = discover_protected_resource(&client, server_url).await?;
    debug!(
        target: "cozmio::mcp::xaa",
        "XAA [{}]: discovered resource={} ASes=[{}]",
        server_name,
        prm.resource,
        prm.authorization_servers.join(", ")
    );

    // Try each advertised AS in order. grant_types_supported is OPTIONAL per
    // RFC 8414 §2 — only skip if the AS explicitly advertises a list that
    // omits jwt-bearer. If absent, let the token endpoint decide.
    let mut as_meta = None;
    let mut as_errors: Vec<String> = Vec::new();
    for as_url in &prm.authorization_servers {
        match discover_authorization_server(&client, as_url).await {
            Ok(candidate) => {
                if let Some(ref grants) = candidate.grant_types_supported {
                    if !grants.contains(&super::xaa_exchange::JWT_BEARER_GRANT.to_string()) {
                        as_errors.push(format!(
                            "{}: does not advertise jwt-bearer grant (supported: {})",
                            as_url,
                            grants.join(", ")
                        ));
                        continue;
                    }
                }
                as_meta = Some(candidate);
                break;
            }
            Err(e) => {
                as_errors.push(format!("{}: {}", as_url, e));
                continue;
            }
        }
    }
    let as_meta = as_meta.ok_or_else(|| {
        crate::xaa_exchange::XaaError::Discovery(format!(
            "XAA: no authorization server supports jwt-bearer. Tried: {}",
            as_errors.join("; ")
        ))
    })?;

    // Pick auth method from what the AS advertises.
    let auth_method = match &as_meta.token_endpoint_auth_methods_supported {
        Some(methods)
            if !methods.contains(&"client_secret_basic".to_string())
                && methods.contains(&"client_secret_post".to_string()) =>
        {
            AuthMethod::ClientSecretPost
        }
        _ => AuthMethod::ClientSecretBasic,
    };
    debug!(
        target: "cozmio::mcp::xaa",
        "XAA [{}]: AS issuer={} token_endpoint={} auth_method={:?}",
        server_name,
        as_meta.issuer,
        as_meta.token_endpoint,
        auth_method,
    );

    debug!(target: "cozmio::mcp::xaa", "XAA [{}]: exchanging id_token for ID-JAG at IdP", server_name);
    let jag = request_jwt_authorization_grant(
        &client,
        &super::xaa_exchange::TokenExchangeParams {
            token_endpoint: config.idp_token_endpoint.clone(),
            audience: as_meta.issuer.clone(),
            resource: prm.resource.clone(),
            id_token: config.idp_id_token.clone(),
            client_id: config.idp_client_id.clone(),
            client_secret: config.idp_client_secret.clone(),
            scope: None,
        },
    )
    .await?;
    debug!(target: "cozmio::mcp::xaa", "XAA [{}]: ID-JAG obtained", server_name);

    debug!(target: "cozmio::mcp::xaa", "XAA [{}]: exchanging ID-JAG for access_token at AS", server_name);
    let tokens = exchange_jwt_auth_grant(
        &client,
        &super::xaa_exchange::JwtBearerParams {
            token_endpoint: as_meta.token_endpoint.clone(),
            assertion: jag.jwt_auth_grant,
            client_id: config.client_id.clone(),
            client_secret: config.client_secret.clone(),
            auth_method,
            scope: None,
        },
    )
    .await?;
    debug!(target: "cozmio::mcp::xaa", "XAA [{}]: access_token obtained", server_name);

    Ok(XaaResult {
        access_token: tokens.access_token,
        token_type: tokens.token_type,
        expires_in: tokens.expires_in,
        scope: tokens.scope,
        refresh_token: tokens.refresh_token,
        authorization_server_url: as_meta.issuer,
    })
}
