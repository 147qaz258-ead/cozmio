//! OAuth configuration constants and runtime config selection.
//!
//! Adapted from Claude Code's oauth.ts for Cozmio.
//! Provides production, staging, and local OAuth endpoint configurations.
//! The `USER_TYPE === 'ant'` internal branching from the original is
//! removed — Cozmio always uses external/production defaults, with
//! opt-in overrides via environment variables.

use once_cell::sync::Lazy;
use std::collections::HashSet;

/// Claude.ai inference scope — required for API access.
pub const CLAUDE_AI_INFERENCE_SCOPE: &str = "user:inference";

/// Claude.ai profile scope — required for user identity.
pub const CLAUDE_AI_PROFILE_SCOPE: &str = "user:profile";

/// Console scope — for API key creation via Console.
const CONSOLE_SCOPE: &str = "org:create_api_key";

/// OAuth beta header string.
pub const OAUTH_BETA_HEADER: &str = "oauth-2025-04-20";

/// Console OAuth scopes — for API key creation via Console.
pub const CONSOLE_OAUTH_SCOPES: &[&str] = &[CONSOLE_SCOPE, CLAUDE_AI_PROFILE_SCOPE];

/// Claude.ai OAuth scopes — for Claude.ai subscribers (Pro/Max/Team/Enterprise).
pub const CLAUDE_AI_OAUTH_SCOPES: &[&str] = &[
    CLAUDE_AI_PROFILE_SCOPE,
    CLAUDE_AI_INFERENCE_SCOPE,
    "user:sessions:claude_code",
    "user:mcp_servers",
    "user:file_upload",
];

/// All OAuth scopes — union of Console and Claude.ai scopes.
/// When logging in, request all scopes to handle both redirect paths.
pub static ALL_OAUTH_SCOPES: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    let mut s = HashSet::new();
    for scope in CONSOLE_OAUTH_SCOPES {
        s.insert(*scope);
    }
    for scope in CLAUDE_AI_OAUTH_SCOPES {
        s.insert(*scope);
    }
    s
});

/// OAuth endpoint configuration — all URLs and identifiers for the OAuth flow.
#[derive(Debug, Clone)]
pub struct OauthConfig {
    pub base_api_url: String,
    pub console_authorize_url: String,
    pub claude_ai_authorize_url: String,
    /// Claude.ai web origin (separate from authorize URL for attribution routing).
    pub claude_ai_origin: String,
    pub token_url: String,
    pub api_key_url: String,
    pub roles_url: String,
    pub console_success_url: String,
    pub claudeai_success_url: String,
    pub manual_redirect_url: String,
    pub client_id: String,
    /// Suffix appended to OAuth token file names (e.g. "-staging-oauth").
    pub oauth_file_suffix: String,
    pub mcp_proxy_url: String,
    /// MCP proxy path template (contains `{server_id}` placeholder).
    pub mcp_proxy_path: String,
}

/// Returns the production OAuth configuration.
pub fn prod_oauth_config() -> OauthConfig {
    OauthConfig {
        base_api_url: "https://api.anthropic.com".into(),
        console_authorize_url: "https://platform.claude.com/oauth/authorize".into(),
        claude_ai_authorize_url: "https://claude.com/cai/oauth/authorize".into(),
        claude_ai_origin: "https://claude.ai".into(),
        token_url: "https://platform.claude.com/v1/oauth/token".into(),
        api_key_url: "https://api.anthropic.com/api/oauth/claude_cli/create_api_key".into(),
        roles_url: "https://api.anthropic.com/api/oauth/claude_cli/roles".into(),
        console_success_url: "https://platform.claude.com/buy_credits?returnUrl=/oauth/code/success%3Fapp%3Dclaude-code".into(),
        claudeai_success_url: "https://platform.claude.com/oauth/code/success?app=claude-code".into(),
        manual_redirect_url: "https://platform.claude.com/oauth/code/callback".into(),
        client_id: "9d1c250a-e61b-44d9-88ed-5944d1962f5e".into(),
        oauth_file_suffix: String::new(),
        mcp_proxy_url: "https://mcp-proxy.anthropic.com".into(),
        mcp_proxy_path: "/v1/mcp/{server_id}".into(),
    }
}

/// Returns the staging OAuth configuration.
///
/// Only used when `COZMIO_USE_STAGING_OAUTH` is set to a truthy value.
fn staging_oauth_config() -> OauthConfig {
    OauthConfig {
        base_api_url: "https://api-staging.anthropic.com".into(),
        console_authorize_url: "https://platform.staging.ant.dev/oauth/authorize".into(),
        claude_ai_authorize_url: "https://claude-ai.staging.ant.dev/oauth/authorize".into(),
        claude_ai_origin: "https://claude-ai.staging.ant.dev".into(),
        token_url: "https://platform.staging.ant.dev/v1/oauth/token".into(),
        api_key_url: "https://api-staging.anthropic.com/api/oauth/claude_cli/create_api_key".into(),
        roles_url: "https://api-staging.anthropic.com/api/oauth/claude_cli/roles".into(),
        console_success_url: "https://platform.staging.ant.dev/buy_credits?returnUrl=/oauth/code/success%3Fapp%3Dclaude-code".into(),
        claudeai_success_url: "https://platform.staging.ant.dev/oauth/code/success?app=claude-code".into(),
        manual_redirect_url: "https://platform.staging.ant.dev/oauth/code/callback".into(),
        client_id: "22422756-60c9-4084-8eb7-27705fd5cf9a".into(),
        oauth_file_suffix: "-staging-oauth".into(),
        mcp_proxy_url: "https://mcp-proxy-staging.anthropic.com".into(),
        mcp_proxy_path: "/v1/mcp/{server_id}".into(),
    }
}

/// Returns the local development OAuth configuration.
///
/// Reads optional base URL overrides from environment variables:
/// - `COZMIO_LOCAL_OAUTH_API_BASE` (default: `http://localhost:8000`)
/// - `COZMIO_LOCAL_OAUTH_APPS_BASE` (default: `http://localhost:4000`)
/// - `COZMIO_LOCAL_OAUTH_CONSOLE_BASE` (default: `http://localhost:3000`)
fn local_oauth_config() -> OauthConfig {
    let api = env_var_or("COZMIO_LOCAL_OAUTH_API_BASE", "http://localhost:8000");
    let apps = env_var_or("COZMIO_LOCAL_OAUTH_APPS_BASE", "http://localhost:4000");
    let console_base = env_var_or("COZMIO_LOCAL_OAUTH_CONSOLE_BASE", "http://localhost:3000");

    OauthConfig {
        base_api_url: api.clone(),
        console_authorize_url: format!("{}/oauth/authorize", console_base),
        claude_ai_authorize_url: format!("{}/oauth/authorize", apps),
        claude_ai_origin: apps.clone(),
        token_url: format!("{}/v1/oauth/token", api),
        api_key_url: format!("{}/api/oauth/claude_cli/create_api_key", api),
        roles_url: format!("{}/api/oauth/claude_cli/roles", api),
        console_success_url: format!(
            "{}/buy_credits?returnUrl=/oauth/code/success%3Fapp%3Dclaude-code",
            console_base
        ),
        claudeai_success_url: format!("{}/oauth/code/success?app=claude-code", console_base),
        manual_redirect_url: format!("{}/oauth/code/callback", console_base),
        client_id: "22422756-60c9-4084-8eb7-27705fd5cf9a".into(),
        oauth_file_suffix: "-local-oauth".into(),
        mcp_proxy_url: "http://localhost:8205".into(),
        mcp_proxy_path: "/v1/toolbox/shttp/mcp/{server_id}".into(),
    }
}

/// Allowed base URLs for `COZMIO_CUSTOM_OAUTH_URL` override.
///
/// Only FedStart/PubSec deployments are permitted to prevent OAuth tokens
/// from being sent to arbitrary endpoints.
pub const ALLOWED_OAUTH_BASE_URLS: &[&str] = &[
    "https://beacon.claude-ai.staging.ant.dev",
    "https://claude.fedstart.com",
    "https://claude-staging.fedstart.com",
];

/// Client ID Metadata Document URL for MCP OAuth (CIMD / SEP-991).
///
/// When an MCP auth server advertises `client_id_metadata_document_supported: true`,
/// Cozmio uses this URL as its client_id instead of Dynamic Client Registration.
pub const MCP_CLIENT_METADATA_URL: &str = "https://claude.ai/oauth/claude-code-client-metadata";

/// Returns the file suffix for the current OAuth configuration type.
pub fn file_suffix_for_oauth_config() -> &'static str {
    if std::env::var("COZMIO_CUSTOM_OAUTH_URL").is_ok() {
        return "-custom-oauth";
    }
    if is_env_truthy("COZMIO_USE_LOCAL_OAUTH") {
        return "-local-oauth";
    }
    if is_env_truthy("COZMIO_USE_STAGING_OAUTH") {
        return "-staging-oauth";
    }
    ""
}

/// Returns the active OAuth configuration based on environment variables.
///
/// Priority: custom URL > local > staging > production.
/// Also checks `COZMIO_OAUTH_CLIENT_ID` for client ID override.
///
/// # Errors
///
/// Returns an error if `COZMIO_CUSTOM_OAUTH_URL` is set but not in the allowlist.
pub fn get_oauth_config() -> Result<OauthConfig, String> {
    let mut config = if is_env_truthy("COZMIO_USE_LOCAL_OAUTH") {
        local_oauth_config()
    } else if is_env_truthy("COZMIO_USE_STAGING_OAUTH") {
        staging_oauth_config()
    } else {
        prod_oauth_config()
    };

    if let Ok(custom_url) = std::env::var("COZMIO_CUSTOM_OAUTH_URL") {
        let base = custom_url.trim_end_matches('/');
        if !ALLOWED_OAUTH_BASE_URLS.contains(&base) {
            return Err("COZMIO_CUSTOM_OAUTH_URL is not an approved endpoint.".to_string());
        }
        config.base_api_url = base.to_string();
        config.console_authorize_url = format!("{}/oauth/authorize", base);
        config.claude_ai_authorize_url = format!("{}/oauth/authorize", base);
        config.claude_ai_origin = base.to_string();
        config.token_url = format!("{}/v1/oauth/token", base);
        config.api_key_url = format!("{}/api/oauth/claude_cli/create_api_key", base);
        config.roles_url = format!("{}/api/oauth/claude_cli/roles", base);
        config.console_success_url = format!("{}/oauth/code/success?app=claude-code", base);
        config.claudeai_success_url = format!("{}/oauth/code/success?app=claude-code", base);
        config.manual_redirect_url = format!("{}/oauth/code/callback", base);
        config.oauth_file_suffix = "-custom-oauth".into();
    }

    if let Ok(client_id_override) = std::env::var("COZMIO_OAUTH_CLIENT_ID") {
        config.client_id = client_id_override;
    }

    Ok(config)
}

/// Read an environment variable, falling back to a default value.
/// Trims trailing slashes from the result.
fn env_var_or(key: &str, default: &str) -> String {
    std::env::var(key)
        .unwrap_or_else(|_| default.to_string())
        .trim_end_matches('/')
        .to_string()
}

/// Check whether an environment variable is set to a truthy value.
/// Truthy: "1", "true", "yes" (case-insensitive).
fn is_env_truthy(var_name: &str) -> bool {
    match std::env::var(var_name) {
        Ok(val) => {
            let lower = val.to_ascii_lowercase();
            lower == "1" || lower == "true" || lower == "yes"
        }
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serial_test::serial;

    #[test]
    fn prod_config_has_no_suffix() {
        assert!(prod_oauth_config().oauth_file_suffix.is_empty());
    }

    #[test]
    fn staging_config_has_suffix() {
        assert_eq!(staging_oauth_config().oauth_file_suffix, "-staging-oauth");
    }

    #[test]
    fn local_config_has_suffix() {
        assert_eq!(local_oauth_config().oauth_file_suffix, "-local-oauth");
    }

    #[test]
    fn all_oauth_scopes_contains_inference() {
        assert!(ALL_OAUTH_SCOPES.contains(CLAUDE_AI_INFERENCE_SCOPE));
    }

    #[test]
    fn all_oauth_scopes_contains_console_scope() {
        assert!(ALL_OAUTH_SCOPES.contains(CONSOLE_SCOPE));
    }

    #[test]
    fn allowed_urls_are_https() {
        for url in ALLOWED_OAUTH_BASE_URLS {
            assert!(url.starts_with("https://"), "expected HTTPS: {}", url);
        }
    }

    #[test]
    #[serial]
    fn custom_oauth_rejects_unapproved_url() {
        std::env::set_var("COZMIO_CUSTOM_OAUTH_URL", "https://evil.example.com");
        assert!(get_oauth_config().is_err());
        std::env::remove_var("COZMIO_CUSTOM_OAUTH_URL");
    }

    #[test]
    #[serial]
    fn default_config_is_prod() {
        std::env::remove_var("COZMIO_USE_LOCAL_OAUTH");
        std::env::remove_var("COZMIO_USE_STAGING_OAUTH");
        std::env::remove_var("COZMIO_CUSTOM_OAUTH_URL");
        std::env::remove_var("COZMIO_OAUTH_CLIENT_ID");

        let config = get_oauth_config().expect("should succeed");
        assert!(config.oauth_file_suffix.is_empty());
        assert_eq!(config.base_api_url, "https://api.anthropic.com");
    }
}
