//! Product URLs and remote session URL construction.
//!
//! Adapted from Claude Code's product.ts for Cozmio.
//! Provides base URLs for the product, Claude.ai, and helpers
//! for constructing remote session URLs.

// =============================================================================
// PRODUCT URLS
// =============================================================================

/// Cozmio product landing page.
pub const PRODUCT_URL: &str = "https://cozmio.com";

/// Claude.ai base URL (production).
pub const CLAUDE_AI_BASE_URL: &str = "https://claude.ai";

/// Claude.ai staging base URL.
pub const CLAUDE_AI_STAGING_BASE_URL: &str = "https://claude-ai.staging.ant.dev";

/// Claude.ai local development base URL.
pub const CLAUDE_AI_LOCAL_BASE_URL: &str = "http://localhost:4000";

// =============================================================================
// ENVIRONMENT DETECTION
// =============================================================================

/// Determine if a remote session is in the staging environment.
///
/// Checks the session ID for `_staging_` and the ingress URL for "staging".
/// Returns `false` if both arguments are `None` or empty.
pub fn is_remote_session_staging(session_id: Option<&str>, ingress_url: Option<&str>) -> bool {
    session_id
        .map(|id| id.contains("_staging_"))
        .unwrap_or(false)
        || ingress_url
            .map(|url| url.contains("staging"))
            .unwrap_or(false)
}

/// Determine if a remote session is in the local-dev environment.
///
/// Checks the session ID for `_local_` and the ingress URL for "localhost".
/// Returns `false` if both arguments are `None` or empty.
pub fn is_remote_session_local(session_id: Option<&str>, ingress_url: Option<&str>) -> bool {
    session_id.map(|id| id.contains("_local_")).unwrap_or(false)
        || ingress_url
            .map(|url| url.contains("localhost"))
            .unwrap_or(false)
}

// =============================================================================
// URL CONSTRUCTION
// =============================================================================

/// Get the base URL for Claude AI based on the remote session environment.
///
/// Returns the local, staging, or production URL depending on the
/// session ID and ingress URL indicators.
pub fn get_claude_ai_base_url(session_id: Option<&str>, ingress_url: Option<&str>) -> &'static str {
    if is_remote_session_local(session_id, ingress_url) {
        CLAUDE_AI_LOCAL_BASE_URL
    } else if is_remote_session_staging(session_id, ingress_url) {
        CLAUDE_AI_STAGING_BASE_URL
    } else {
        CLAUDE_AI_BASE_URL
    }
}

/// Get the full session URL for a remote session.
///
/// Constructs `{base_url}/code/{session_id}` using the appropriate
/// base URL for the session's environment. The session ID is used
/// directly (no cse_ -> session_ shim).
pub fn get_remote_session_url(session_id: &str, ingress_url: Option<&str>) -> String {
    let base_url = get_claude_ai_base_url(Some(session_id), ingress_url);
    format!("{}/code/{}", base_url, session_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staging_detected_from_session_id() {
        assert!(is_remote_session_staging(Some("session_staging_abc"), None));
    }

    #[test]
    fn staging_detected_from_ingress_url() {
        assert!(is_remote_session_staging(
            None,
            Some("https://staging.example.com")
        ));
    }

    #[test]
    fn not_staging_for_prod_session() {
        assert!(!is_remote_session_staging(Some("session_prod_abc"), None));
    }

    #[test]
    fn local_detected_from_session_id() {
        assert!(is_remote_session_local(Some("session_local_abc"), None));
    }

    #[test]
    fn local_detected_from_ingress_url() {
        assert!(is_remote_session_local(None, Some("http://localhost:4000")));
    }

    #[test]
    fn not_local_for_prod_session() {
        assert!(!is_remote_session_local(Some("session_prod_abc"), None));
    }

    #[test]
    fn base_url_prod_by_default() {
        assert_eq!(
            get_claude_ai_base_url(Some("session_prod_abc"), None),
            CLAUDE_AI_BASE_URL
        );
    }

    #[test]
    fn base_url_local() {
        assert_eq!(
            get_claude_ai_base_url(Some("session_local_abc"), None),
            CLAUDE_AI_LOCAL_BASE_URL
        );
    }

    #[test]
    fn base_url_staging() {
        assert_eq!(
            get_claude_ai_base_url(Some("session_staging_abc"), None),
            CLAUDE_AI_STAGING_BASE_URL
        );
    }

    #[test]
    fn remote_session_url_format() {
        let url = get_remote_session_url("session_abc123", None);
        assert_eq!(url, "https://claude.ai/code/session_abc123");
    }

    #[test]
    fn remote_session_url_local() {
        let url = get_remote_session_url("session_local_xyz", None);
        assert_eq!(url, "http://localhost:4000/code/session_local_xyz");
    }

    #[test]
    fn none_args_default_to_prod() {
        assert!(!is_remote_session_staging(None, None));
        assert!(!is_remote_session_local(None, None));
        assert_eq!(get_claude_ai_base_url(None, None), CLAUDE_AI_BASE_URL);
    }
}
