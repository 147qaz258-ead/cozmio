//! OAuth redirect port helpers.
//!
//! Finds available ports in the OS dynamic port range for OAuth redirect URIs,
//! following RFC 8252 Section 7.3 (loopback redirect URIs match any port as
//! long as the path matches).

use std::env;
use tokio::net::TcpListener;

/// Fallback port when no dynamic-range port is available.
const REDIRECT_PORT_FALLBACK: u16 = 3118;

/// Builds a redirect URI on localhost with the given port and a fixed `/callback` path.
///
/// RFC 8252 Section 7.3 (OAuth for Native Apps): loopback redirect URIs match any
/// port as long as the path matches.
pub fn build_redirect_uri(port: Option<u16>) -> String {
    let port = port.unwrap_or(REDIRECT_PORT_FALLBACK);
    format!("http://localhost:{}/callback", port)
}

/// Reads the `MCP_OAUTH_CALLBACK_PORT` environment variable if set.
fn get_mcp_oauth_callback_port() -> Option<u16> {
    env::var("MCP_OAUTH_CALLBACK_PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .filter(|&p| p > 0)
}

/// Finds an available port for OAuth redirect by binding to port 0 and
/// letting the OS assign a free port.
///
/// Strategy:
/// 1. If `MCP_OAUTH_CALLBACK_PORT` is set, return that port directly.
/// 2. Try to bind to port 0 (OS-assigned) and return the allocated port.
/// 3. Fall back to the static `REDIRECT_PORT_FALLBACK`.
pub async fn find_available_port() -> Result<u16, String> {
    // First, try the configured port if specified
    if let Some(configured_port) = get_mcp_oauth_callback_port() {
        return Ok(configured_port);
    }

    // Try to get an OS-assigned port by binding to port 0
    match TcpListener::bind("127.0.0.1:0").await {
        Ok(listener) => {
            let port = listener
                .local_addr()
                .map(|addr| addr.port())
                .map_err(|e| format!("Failed to get local address: {}", e))?;
            // Drop the listener to free the port for actual use
            drop(listener);
            Ok(port)
        }
        Err(e) => {
            // If binding to port 0 fails, try the fallback port
            match TcpListener::bind(format!("127.0.0.1:{}", REDIRECT_PORT_FALLBACK)).await {
                Ok(listener) => {
                    drop(listener);
                    Ok(REDIRECT_PORT_FALLBACK)
                }
                Err(_) => Err(format!(
                    "No available ports for OAuth redirect (bind-0 failed: {})",
                    e
                )),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_redirect_uri_default() {
        assert_eq!(build_redirect_uri(None), "http://localhost:3118/callback");
    }

    #[test]
    fn test_build_redirect_uri_custom_port() {
        assert_eq!(
            build_redirect_uri(Some(8080)),
            "http://localhost:8080/callback"
        );
    }

    #[tokio::test]
    async fn test_find_available_port() {
        let port = find_available_port().await.expect("should find a port");
        assert!(port > 0);
    }
}
