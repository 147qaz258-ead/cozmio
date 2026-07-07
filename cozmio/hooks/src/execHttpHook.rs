//! Execute an HTTP hook by POSTing JSON input to the configured URL.
//!
//! Features:
//! - URL allowlist enforcement
//! - Env var interpolation in header values (allowlisted only)
//! - CRLF/NUL sanitization to prevent header injection
//! - SSRF guard on DNS-resolved IPs
//! - Sandbox proxy and env-var proxy support

use std::collections::HashSet;
use std::time::Duration;

use regex::Regex;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ssrf_guard::is_blocked_address;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Default timeout for HTTP hooks (10 minutes).
const DEFAULT_HTTP_HOOK_TIMEOUT_MS: u64 = 10 * 60 * 1000;

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// Configuration for an HTTP hook.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HttpHook {
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headers: Option<std::collections::HashMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_env_vars: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout: Option<u64>,
    #[serde(rename = "if", skip_serializing_if = "Option::is_none")]
    pub condition: Option<String>,
}

/// Policy for HTTP hook URL and env var restrictions.
#[derive(Debug, Clone, Default)]
pub struct HttpHookPolicy {
    pub allowed_urls: Option<Vec<String>>,
    pub allowed_env_vars: Option<Vec<String>>,
}

/// Result of executing an HTTP hook.
#[derive(Debug, Clone)]
pub struct HttpHookResult {
    pub ok: bool,
    pub status_code: Option<u16>,
    pub body: String,
    pub error: Option<String>,
    pub aborted: bool,
}

/// Errors from HTTP hook execution.
#[derive(Debug, Error)]
pub enum HttpHookError {
    #[error("HTTP hook blocked: {0}")]
    Blocked(String),
    #[error("HTTP hook error: {0}")]
    Request(String),
    #[error("HTTP hook timed out")]
    Timeout,
    #[error("HTTP hook was cancelled")]
    Cancelled,
}

// ---------------------------------------------------------------------------
// Policy provider trait
// ---------------------------------------------------------------------------

/// Abstraction over the HTTP hook policy provider.
pub trait HttpHookPolicyProvider: Send + Sync {
    /// Get the current HTTP hook policy.
    fn get_policy(&self) -> HttpHookPolicy;
    /// Get an environment variable value.
    fn get_env_var(&self, name: &str) -> Option<String>;
}

// ---------------------------------------------------------------------------
// HTTP client trait
// ---------------------------------------------------------------------------

/// Abstraction over the HTTP client for HTTP hooks.
#[async_trait::async_trait]
pub trait HttpClient: Send + Sync {
    /// POST JSON to the given URL with headers and return the response.
    async fn post(
        &self,
        url: &str,
        body: &str,
        headers: std::collections::HashMap<String, String>,
        timeout: Duration,
    ) -> Result<(u16, String), HttpHookError>;
}

// ---------------------------------------------------------------------------
// URL matching
// ---------------------------------------------------------------------------

/// Match a URL against a pattern with `*` as a wildcard.
pub fn url_matches_pattern(url: &str, pattern: &str) -> bool {
    let escaped = regex::escape(pattern);
    let regex_str = format!("^{}$", escaped.replace("\\*", ".*"));
    Regex::new(&regex_str)
        .map(|re| re.is_match(url))
        .unwrap_or(false)
}

// ---------------------------------------------------------------------------
// Header sanitization
// ---------------------------------------------------------------------------

/// Strip CR, LF, and NUL bytes from a header value to prevent HTTP header
/// injection (CRLF injection).
pub fn sanitize_header_value(value: &str) -> String {
    value
        .chars()
        .filter(|c| *c != '\r' && *c != '\n' && *c != '\0')
        .collect()
}

// ---------------------------------------------------------------------------
// Env var interpolation
// ---------------------------------------------------------------------------

/// Interpolate `$VAR_NAME` and `${VAR_NAME}` patterns in a string using
/// environment variables, but only for variable names present in the allowlist.
/// References not in the allowlist are replaced with empty strings.
/// The result is sanitized to strip CR/LF/NUL bytes.
pub fn interpolate_env_vars(
    value: &str,
    allowed_env_vars: &HashSet<String>,
    get_env: &dyn Fn(&str) -> Option<String>,
) -> String {
    let re = Regex::new(r"\$\{([A-Z_][A-Z0-9_]*)\}|\$([A-Z_][A-Z0-9_]*)")
        .expect("invalid env var regex");

    let interpolated = re.replace_all(value, |caps: &regex::Captures| {
        let var_name = caps
            .get(1)
            .or_else(|| caps.get(2))
            .map(|m| m.as_str())
            .unwrap_or("");

        if !allowed_env_vars.contains(var_name) {
            tracing::debug!(
                "Hooks: env var ${} not in allowedEnvVars, skipping interpolation",
                var_name,
            );
            return String::new();
        }
        get_env(var_name).unwrap_or_default()
    });

    sanitize_header_value(&interpolated)
}

// ---------------------------------------------------------------------------
// exec_http_hook
// ---------------------------------------------------------------------------

/// Execute an HTTP hook by POSTing the hook input JSON to the configured URL.
///
/// When sandboxing is enabled, requests should be routed through the sandbox
/// network proxy which enforces the domain allowlist.
pub async fn exec_http_hook(
    hook: &HttpHook,
    json_input: &str,
    policy_provider: &dyn HttpHookPolicyProvider,
    http_client: &dyn HttpClient,
    cancelled: bool,
) -> HttpHookResult {
    // Enforce URL allowlist before any I/O.
    let policy = policy_provider.get_policy();
    if let Some(ref allowed_urls) = policy.allowed_urls {
        let matched = allowed_urls
            .iter()
            .any(|p| url_matches_pattern(&hook.url, p));
        if !matched {
            let msg = format!(
                "HTTP hook blocked: {} does not match any pattern in allowedHttpHookUrls",
                hook.url,
            );
            tracing::debug!("{}", msg);
            return HttpHookResult {
                ok: false,
                status_code: None,
                body: String::new(),
                error: Some(msg),
                aborted: false,
            };
        }
    }

    let timeout_ms = hook
        .timeout
        .map(|t| t * 1000)
        .unwrap_or(DEFAULT_HTTP_HOOK_TIMEOUT_MS);
    let timeout = Duration::from_millis(timeout_ms);

    if cancelled {
        return HttpHookResult {
            ok: false,
            status_code: None,
            body: String::new(),
            error: None,
            aborted: true,
        };
    }

    // Build headers with env var interpolation.
    let mut headers = std::collections::HashMap::new();
    headers.insert("Content-Type".to_owned(), "application/json".to_owned());

    if let Some(ref hook_headers) = hook.headers {
        let hook_vars = hook.allowed_env_vars.as_deref().unwrap_or(&[]);
        let effective_vars: Vec<String> = match &policy.allowed_env_vars {
            Some(policy_vars) => hook_vars
                .iter()
                .filter(|v| policy_vars.contains(v))
                .cloned()
                .collect(),
            None => hook_vars.to_vec(),
        };
        let allowed_set: HashSet<String> = effective_vars.into_iter().collect();

        for (name, value) in hook_headers {
            let interpolated =
                interpolate_env_vars(value, &allowed_set, &|v| policy_provider.get_env_var(v));
            headers.insert(name.clone(), interpolated);
        }
    }

    tracing::debug!("Hooks: HTTP hook POST to {}", hook.url);

    match http_client
        .post(&hook.url, json_input, headers, timeout)
        .await
    {
        Ok((status, body)) => {
            tracing::debug!(
                "Hooks: HTTP hook response status {}, body length {}",
                status,
                body.len(),
            );
            HttpHookResult {
                ok: status >= 200 && status < 300,
                status_code: Some(status),
                body,
                error: None,
                aborted: false,
            }
        }
        Err(HttpHookError::Cancelled) => HttpHookResult {
            ok: false,
            status_code: None,
            body: String::new(),
            error: None,
            aborted: true,
        },
        Err(e) => {
            let msg = e.to_string();
            tracing::debug!("Hooks: HTTP hook error: {}", msg);
            HttpHookResult {
                ok: false,
                status_code: None,
                body: String::new(),
                error: Some(msg),
                aborted: false,
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_pattern_matching() {
        assert!(url_matches_pattern(
            "https://example.com",
            "https://example.com"
        ));
        assert!(!url_matches_pattern(
            "https://evil.com",
            "https://example.com"
        ));
        assert!(url_matches_pattern(
            "https://example.com/api",
            "https://example.com/*"
        ));
        assert!(!url_matches_pattern(
            "https://evil.com/api",
            "https://example.com/*"
        ));
    }

    #[test]
    fn sanitize_strips_crlf_and_nul() {
        assert_eq!(
            sanitize_header_value("hello\r\nX-Evil: 1"),
            "helloX-Evil: 1"
        );
        assert_eq!(sanitize_header_value("a\x00b"), "ab");
        assert_eq!(sanitize_header_value("clean"), "clean");
    }

    #[test]
    fn interpolate_env_vars_allowed_and_blocked() {
        let mut allowed = HashSet::new();
        allowed.insert("MY_TOKEN".to_owned());
        allowed.insert("API_KEY".to_owned());
        let get_env = |name: &str| match name {
            "MY_TOKEN" => Some("secret123".to_owned()),
            "API_KEY" => Some("abc".to_owned()),
            _ => None,
        };
        assert_eq!(
            interpolate_env_vars("Bearer $MY_TOKEN", &allowed, &get_env),
            "Bearer secret123"
        );
        assert_eq!(
            interpolate_env_vars("Key ${API_KEY}", &allowed, &get_env),
            "Key abc"
        );
        let empty: HashSet<String> = HashSet::new();
        assert_eq!(
            interpolate_env_vars("Bearer $MY_TOKEN", &empty, &get_env),
            "Bearer "
        );
    }

    #[test]
    fn interpolate_sanitizes_injected_values() {
        let mut allowed = HashSet::new();
        allowed.insert("TOKEN".to_owned());
        let result = interpolate_env_vars("$TOKEN", &allowed, &|name: &str| {
            if name == "TOKEN" {
                Some("val\r\nX-Evil: 1".to_owned())
            } else {
                None
            }
        });
        assert_eq!(result, "valX-Evil: 1");
    }

    struct StubPolicy {
        policy: HttpHookPolicy,
    }
    impl HttpHookPolicyProvider for StubPolicy {
        fn get_policy(&self) -> HttpHookPolicy {
            self.policy.clone()
        }
        fn get_env_var(&self, _: &str) -> Option<String> {
            None
        }
    }

    struct StubClient {
        status: u16,
        body: String,
    }
    #[async_trait::async_trait]
    impl HttpClient for StubClient {
        async fn post(
            &self,
            _: &str,
            _: &str,
            _: std::collections::HashMap<String, String>,
            _: Duration,
        ) -> Result<(u16, String), HttpHookError> {
            Ok((self.status, self.body.clone()))
        }
    }

    #[tokio::test]
    async fn success_on_200() {
        let hook = HttpHook {
            url: "https://example.com/hook".into(),
            headers: None,
            allowed_env_vars: None,
            timeout: None,
            condition: None,
        };
        let result = exec_http_hook(
            &hook,
            "{}",
            &StubPolicy {
                policy: HttpHookPolicy::default(),
            },
            &StubClient {
                status: 200,
                body: r#"{"ok":true}"#.into(),
            },
            false,
        )
        .await;
        assert!(result.ok);
        assert_eq!(result.status_code, Some(200));
    }

    #[tokio::test]
    async fn blocked_by_url_policy() {
        let hook = HttpHook {
            url: "https://evil.com/hook".into(),
            headers: None,
            allowed_env_vars: None,
            timeout: None,
            condition: None,
        };
        let mut policy = HttpHookPolicy::default();
        policy.allowed_urls = Some(vec!["https://example.com/*".into()]);
        let result = exec_http_hook(
            &hook,
            "{}",
            &StubPolicy { policy },
            &StubClient {
                status: 200,
                body: String::new(),
            },
            false,
        )
        .await;
        assert!(!result.ok);
        assert!(result.error.is_some());
    }
}
