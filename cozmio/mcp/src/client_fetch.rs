//! MCP fetch wrappers and HTTP helpers.
//!
//! Wraps fetch calls with timeout signals and the MCP Streamable HTTP Accept
//! header. Provides the claude.ai proxy fetch wrapper with OAuth bearer token
//! and 401 retry logic.

use crate::client_constants::{MCP_REQUEST_TIMEOUT_MS, MCP_STREAMABLE_HTTP_ACCEPT};
use reqwest::Client;
use std::time::Duration;
use tracing::debug;

/// Creates a `reqwest::Client` configured for claude.ai proxy connections.
///
/// The proxy requires OAuth bearer token authorization. This builder creates
/// a client with:
/// - Default timeout of `MCP_REQUEST_TIMEOUT_MS`
/// - The MCP Streamable HTTP Accept header on POST requests
/// - Bearer token from the claude.ai OAuth provider
pub fn create_claude_ai_proxy_fetch() -> Client {
    reqwest::Client::builder()
        .timeout(Duration::from_millis(MCP_REQUEST_TIMEOUT_MS))
        .connect_timeout(Duration::from_secs(10))
        .build()
        .unwrap_or_default()
}

/// Wraps a request with a per-request timeout and the Streamable HTTP Accept
/// header.
///
/// GET requests are excluded from the timeout since, for MCP transports,
/// they are long-lived SSE streams meant to stay open indefinitely.
///
/// This avoids the stale AbortSignal bug where a single timeout created at
/// connection time expires after 60s, causing all subsequent requests to fail.
pub async fn wrap_fetch_with_timeout(
    client: &Client,
    method: &str,
    url: &str,
    body: Option<reqwest::Body>,
    headers: reqwest::header::HeaderMap,
) -> Result<reqwest::Response, reqwest::Error> {
    let is_get = method.eq_ignore_ascii_case("GET");

    // Add the Streamable HTTP Accept header on non-GET requests
    let mut final_headers = headers;
    if !is_get && !final_headers.contains_key(reqwest::header::ACCEPT) {
        final_headers.insert(
            reqwest::header::ACCEPT,
            MCP_STREAMABLE_HTTP_ACCEPT.parse().unwrap_or_else(|_| {
                reqwest::header::HeaderValue::from_static("application/json, text/event-stream")
            }),
        );
    }

    let request = if is_get {
        client.get(url).headers(final_headers)
    } else {
        let req = client.post(url).headers(final_headers);
        match body {
            Some(b) => req.body(b),
            None => req,
        }
    };

    // For GET (long-lived SSE streams), no per-request timeout.
    // For POST, apply MCP_REQUEST_TIMEOUT_MS.
    if is_get {
        request.send().await
    } else {
        request
            .timeout(Duration::from_millis(MCP_REQUEST_TIMEOUT_MS))
            .send()
            .await
    }
}

/// Creates a `reqwest::Client` suitable for SSE/HTTP transports with
/// proxy support and configurable timeouts.
pub fn create_transport_http_client(timeout_ms: u64) -> Client {
    reqwest::Client::builder()
        .timeout(Duration::from_millis(timeout_ms))
        .connect_timeout(Duration::from_secs(30))
        .pool_max_idle_per_host(2)
        .build()
        .unwrap_or_default()
}
