//! Unified model route registry.
//!
//! Reads `providers` / `model_routes` / `agent_routes` from [`Config`],
//! validates reference integrity, and produces [`ResolvedRouteSnapshot`]s
//! that serve as the single source of truth for every downstream consumer
//! (provider factory, log emitter, status panel).
//!
//! When `config.providers` is empty the system falls back to a synthetic
//! registry built from the legacy flat fields (`provider_type` / `ollama_url`
//! / `cloud_*`).  This keeps existing user configs working without change.

use std::collections::HashMap;

use crate::config::{Config, ProviderConfig};
use serde::{Deserialize, Serialize};

// ── Public types ──────────────────────────────────────────────────────

/// A fully resolved route — the **only** object downstream code should read
/// when it needs to know "what model, on what provider, for what agent".
/// Every field here is a verified fact, not a config reference.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedRouteSnapshot {
    pub agent_name: String,
    pub route_name: String,
    pub provider_name: String,
    pub provider_type: String,
    pub endpoint: String,
    pub model: String,
    pub timeout_secs: u64,
    /// Resolved API key (read from the env var named in `ProviderConfig.api_key_env`).
    pub api_key: Option<String>,
    pub source: RouteSource,
}

/// A diagnostic row attached to a UI-facing route snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteDiagnostic {
    pub level: String,
    pub code: String,
    pub message: String,
}

impl RouteDiagnostic {
    fn red(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            level: "red".to_string(),
            code: code.into(),
            message: message.into(),
        }
    }

    fn amber(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            level: "amber".to_string(),
            code: code.into(),
            message: message.into(),
        }
    }
}

/// Sanitized route snapshot for Settings and diagnostics.
///
/// This deliberately omits `api_key` and any resolved secret material.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentRouteSnapshot {
    pub agent_key: String,
    pub route_key: Option<String>,
    pub provider_key: Option<String>,
    pub provider_type: Option<String>,
    pub endpoint: Option<String>,
    pub model: Option<String>,
    pub timeout_secs: Option<u64>,
    pub config_source: String,
    pub fallback_source: Option<String>,
    pub source: String,
    pub diagnostics: Vec<RouteDiagnostic>,
    pub status: String,
}

impl AgentRouteSnapshot {
    fn from_resolved(agent_key: &str, snapshot: &ResolvedRouteSnapshot) -> Self {
        let mut diagnostics = Vec::new();
        let status = if snapshot.source == RouteSource::LegacySynthetic {
            diagnostics.push(RouteDiagnostic::amber(
                "legacy_synthetic_route",
                "route was resolved from legacy flat model fields, not agents.routes",
            ));
            "amber"
        } else {
            "green"
        };

        Self {
            agent_key: agent_key.to_string(),
            route_key: Some(snapshot.route_name.clone()),
            provider_key: Some(snapshot.provider_name.clone()),
            provider_type: Some(snapshot.provider_type.clone()),
            endpoint: Some(sanitize_endpoint(&snapshot.endpoint)),
            model: Some(snapshot.model.clone()),
            timeout_secs: Some(snapshot.timeout_secs),
            config_source: match snapshot.source {
                RouteSource::ExplicitAgentRoute => {
                    format!("agents.routes.{}", agent_key)
                }
                RouteSource::Default => "agents.default_route".to_string(),
                RouteSource::LegacySynthetic => "legacy flat config".to_string(),
            },
            fallback_source: if snapshot.source == RouteSource::Default {
                Some("agents.default_route".to_string())
            } else {
                None
            },
            source: snapshot.source.as_str().to_string(),
            diagnostics,
            status: status.to_string(),
        }
    }

    fn red(agent_key: &str, source: &str, diagnostics: Vec<RouteDiagnostic>) -> Self {
        Self {
            agent_key: agent_key.to_string(),
            route_key: None,
            provider_key: None,
            provider_type: None,
            endpoint: None,
            model: None,
            timeout_secs: None,
            config_source: format!("agents.routes.{}", agent_key),
            fallback_source: None,
            source: source.to_string(),
            diagnostics,
            status: "red".to_string(),
        }
    }
}

/// How this snapshot was produced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteSource {
    /// Agent had an explicit entry in `agent_routes.routes`.
    ExplicitAgentRoute,
    /// Agent fell back to `agent_routes.default_route`.
    Default,
    /// The entire registry was synthesized from legacy flat config fields.
    LegacySynthetic,
}

impl RouteSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ExplicitAgentRoute => "explicit_agent_route",
            Self::Default => "default_agent_route",
            Self::LegacySynthetic => "legacy_synthetic",
        }
    }
}

/// Validated registry — all cross-references have been checked.
#[derive(Debug, Clone)]
pub struct ValidatedRouteRegistry {
    /// Pre-resolved snapshots keyed by agent name.
    snapshots: HashMap<String, ResolvedRouteSnapshot>,
    /// The default route snapshot (if `agent_routes.default_route` was set
    /// or we're in legacy mode).
    default_snapshot: Option<ResolvedRouteSnapshot>,
}

impl ValidatedRouteRegistry {
    /// Resolve an agent name to its route snapshot.
    /// Returns `None` only when there is no explicit mapping AND no default.
    pub fn resolve(&self, agent_name: &str) -> Option<&ResolvedRouteSnapshot> {
        self.snapshots
            .get(agent_name)
            .or(self.default_snapshot.as_ref())
    }

    /// Return all resolved snapshots (for status panel / debug surface).
    pub fn all_snapshots(&self) -> impl Iterator<Item = &ResolvedRouteSnapshot> {
        self.snapshots.values()
    }

    /// Return the default snapshot, if any.
    pub fn default_snapshot(&self) -> Option<&ResolvedRouteSnapshot> {
        self.default_snapshot.as_ref()
    }

    /// Return the sanitized diagnostic snapshot for one agent key.
    pub fn agent_snapshot(&self, agent_key: &str) -> AgentRouteSnapshot {
        match self.resolve(agent_key) {
            Some(snapshot) => AgentRouteSnapshot::from_resolved(agent_key, snapshot),
            None => AgentRouteSnapshot::red(
                agent_key,
                "missing",
                vec![RouteDiagnostic::red(
                    "missing_agent_route",
                    format!(
                        "agent \"{}\" has no agents.routes entry and agents.default_route is not set",
                        agent_key
                    ),
                )],
            ),
        }
    }
}

// ── Errors ────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RouteRegistryError {
    /// A `model_routes[name].provider` references a key not in `providers`.
    InvalidProviderReference {
        route_name: String,
        provider_name: String,
    },
    /// An `agent_routes.routes[agent]` references a key not in `model_routes`.
    InvalidRouteReference {
        agent_name: String,
        route_name: String,
    },
    /// `agent_routes.default_route` references a key not in `model_routes`.
    InvalidDefaultRoute { route_name: String },
    /// A provider requires an API key but the env var is missing or empty.
    ApiKeyMissing {
        provider_name: String,
        env_var: String,
    },
}

fn display_api_key_env_name(value: &str) -> String {
    if value.starts_with("sk-") || value.len() > 80 {
        "<redacted: looks like a secret, expected env var name>".to_string()
    } else {
        value.to_string()
    }
}

impl std::fmt::Display for RouteRegistryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidProviderReference {
                route_name,
                provider_name,
            } => write!(
                f,
                "route \"{}\" references unknown provider \"{}\"",
                route_name, provider_name
            ),
            Self::InvalidRouteReference {
                agent_name,
                route_name,
            } => write!(
                f,
                "agent \"{}\" references unknown route \"{}\"",
                agent_name, route_name
            ),
            Self::InvalidDefaultRoute { route_name } => {
                write!(
                    f,
                    "default route \"{}\" not found in model_routes",
                    route_name
                )
            }
            Self::ApiKeyMissing {
                provider_name,
                env_var,
            } => write!(
                f,
                "provider \"{}\" requires api_key_env \"{}\" but env var not set or empty",
                provider_name,
                display_api_key_env_name(env_var)
            ),
        }
    }
}

// ── Public builder ────────────────────────────────────────────────────

/// Build a [`ValidatedRouteRegistry`] from application config.
///
/// If all explicit routing fields are empty, delegates to [`build_legacy_registry`].
/// Otherwise validates all cross-references and returns `Err` on the first
/// problem found. A partially configured registry must not silently become a
/// legacy synthetic route.
pub fn build_registry(config: &Config) -> Result<ValidatedRouteRegistry, Vec<RouteRegistryError>> {
    let has_explicit_registry = !config.providers.is_empty()
        || !config.model_routes.is_empty()
        || !config.agent_routes.routes.is_empty()
        || config.agent_routes.default_route.is_some();
    if !has_explicit_registry {
        return Ok(build_legacy_registry(config));
    }

    let mut errors = Vec::new();

    // Phase 1: validate that every route's provider exists.
    for (route_name, route) in &config.model_routes {
        if !config.providers.contains_key(&route.provider) {
            errors.push(RouteRegistryError::InvalidProviderReference {
                route_name: route_name.clone(),
                provider_name: route.provider.clone(),
            });
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }

    // Phase 2: validate that every agent route references a valid model route.
    for (agent_name, route_name) in &config.agent_routes.routes {
        if !config.model_routes.contains_key(route_name) {
            errors.push(RouteRegistryError::InvalidRouteReference {
                agent_name: agent_name.clone(),
                route_name: route_name.clone(),
            });
        }
    }
    // Validate default_route.
    if let Some(ref default_route) = config.agent_routes.default_route {
        if !config.model_routes.contains_key(default_route) {
            errors.push(RouteRegistryError::InvalidDefaultRoute {
                route_name: default_route.clone(),
            });
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }

    // Phase 3: resolve API keys and build snapshots.
    let resolved_providers = resolve_provider_keys(config, &mut errors);
    if !errors.is_empty() {
        return Err(errors);
    }

    // Build a snapshot for every route (we'll pick the right one per agent).
    let resolved_routes: HashMap<String, ResolvedRouteInfo> = config
        .model_routes
        .iter()
        .map(|(route_name, route)| {
            let rp = &resolved_providers[&route.provider];
            (
                route_name.clone(),
                ResolvedRouteInfo {
                    route_name: route_name.clone(),
                    provider_name: rp.provider_name.clone(),
                    provider_type: rp.provider_type.clone(),
                    endpoint: rp.endpoint.clone(),
                    model: route.model.clone(),
                    timeout_secs: route.timeout_secs,
                    api_key: rp.api_key.clone(),
                },
            )
        })
        .collect();

    // Build per-agent snapshots.
    let mut snapshots = HashMap::new();
    for (agent_name, route_name) in &config.agent_routes.routes {
        let info = &resolved_routes[route_name];
        snapshots.insert(
            agent_name.clone(),
            ResolvedRouteSnapshot {
                agent_name: agent_name.clone(),
                route_name: info.route_name.clone(),
                provider_name: info.provider_name.clone(),
                provider_type: info.provider_type.clone(),
                endpoint: info.endpoint.clone(),
                model: info.model.clone(),
                timeout_secs: info.timeout_secs,
                api_key: info.api_key.clone(),
                source: RouteSource::ExplicitAgentRoute,
            },
        );
    }

    // Build default snapshot.
    let default_snapshot = config
        .agent_routes
        .default_route
        .as_ref()
        .map(|route_name| {
            let info = &resolved_routes[route_name];
            ResolvedRouteSnapshot {
                agent_name: String::new(), // filled at resolve time
                route_name: info.route_name.clone(),
                provider_name: info.provider_name.clone(),
                provider_type: info.provider_type.clone(),
                endpoint: info.endpoint.clone(),
                model: info.model.clone(),
                timeout_secs: info.timeout_secs,
                api_key: info.api_key.clone(),
                source: RouteSource::Default,
            }
        });

    Ok(ValidatedRouteRegistry {
        snapshots,
        default_snapshot,
    })
}

/// Resolve the UI-facing route snapshot using the same registry path as runtime requests.
pub fn resolve_agent_route_snapshot(config: &Config, agent_key: &str) -> AgentRouteSnapshot {
    match build_registry(config) {
        Ok(registry) => registry.agent_snapshot(agent_key),
        Err(errors) => AgentRouteSnapshot::red(
            agent_key,
            "registry_error",
            errors
                .into_iter()
                .map(|error| RouteDiagnostic::red("route_registry_error", error.to_string()))
                .collect(),
        ),
    }
}

// ── Legacy compatibility ──────────────────────────────────────────────

/// Known agent names that the system currently spawns.
/// Used by the legacy registry to pre-populate snapshots.
const KNOWN_AGENTS: &[&str] = &[
    "recall_agent",
    "memory_curator",
    "main_loop",
    "chat_with_memory",
];

/// Build a synthetic registry from the legacy flat config fields.
/// Every known agent gets the same synthetic route.
pub fn build_legacy_registry(config: &Config) -> ValidatedRouteRegistry {
    let (provider_type, endpoint, api_key) = match config.provider_type.as_str() {
        "openai_compatible" => (
            "openai_compatible",
            config.cloud_endpoint.clone(),
            // Legacy config stores the API key directly in config.json
            // (cloud_api_key field), not via env var. Prefer the config
            // value; fall back to env var for backwards compat.
            if !config.cloud_api_key.is_empty() {
                Some(config.cloud_api_key.clone())
            } else {
                std::env::var("COZMIO_CLOUD_API_KEY")
                    .ok()
                    .filter(|s| !s.is_empty())
            },
        ),
        _ => ("ollama", config.ollama_url.clone(), None),
    };

    // Mirror the old session.rs:146-150 logic: prefer cloud_model when
    // provider_type is openai_compatible and cloud_model is non-empty.
    let model = if config.provider_type == "openai_compatible" && !config.cloud_model.is_empty() {
        config.cloud_model.clone()
    } else {
        config.model_name.clone()
    };

    let snapshot = ResolvedRouteSnapshot {
        agent_name: String::new(),
        route_name: "legacy_route".to_string(),
        provider_name: "legacy_provider".to_string(),
        provider_type: provider_type.to_string(),
        endpoint,
        model,
        timeout_secs: config.model_timeout_secs,
        api_key,
        source: RouteSource::LegacySynthetic,
    };

    let snapshots = KNOWN_AGENTS
        .iter()
        .map(|&agent| {
            let mut s = snapshot.clone();
            s.agent_name = agent.to_string();
            (agent.to_string(), s)
        })
        .collect();

    ValidatedRouteRegistry {
        snapshots,
        default_snapshot: Some(snapshot),
    }
}

// ── Internal helpers ──────────────────────────────────────────────────

/// Intermediate struct holding resolved provider info (before agent binding).
struct ResolvedRouteInfo {
    route_name: String,
    provider_name: String,
    provider_type: String,
    endpoint: String,
    model: String,
    timeout_secs: u64,
    api_key: Option<String>,
}

/// Intermediate struct holding resolved provider info (after env var lookup).
struct ResolvedProviderInfo {
    provider_name: String,
    provider_type: String,
    endpoint: String,
    api_key: Option<String>,
}

/// Resolve API keys from environment variables for all providers.
/// Pushes `ApiKeyMissing` errors into `errors` when an env var is required
/// but missing/empty.
fn resolve_provider_keys(
    config: &Config,
    errors: &mut Vec<RouteRegistryError>,
) -> HashMap<String, ResolvedProviderInfo> {
    let mut result = HashMap::new();
    for (name, provider) in &config.providers {
        let api_key = match &provider.api_key_env {
            Some(env_var) => match std::env::var(env_var) {
                Ok(val) if !val.is_empty() => Some(val),
                _ => {
                    if allows_missing_api_key(provider) {
                        if looks_like_env_var_name(env_var) {
                            None
                        } else {
                            Some(env_var.clone())
                        }
                    } else {
                        errors.push(RouteRegistryError::ApiKeyMissing {
                            provider_name: name.clone(),
                            env_var: env_var.clone(),
                        });
                        None
                    }
                }
            },
            None => None,
        };
        result.insert(
            name.clone(),
            ResolvedProviderInfo {
                provider_name: name.clone(),
                provider_type: provider.provider_type.clone(),
                endpoint: provider.endpoint.clone(),
                api_key,
            },
        );
    }
    result
}

fn allows_missing_api_key(provider: &ProviderConfig) -> bool {
    provider.provider_type == "openai_compatible" && is_loopback_endpoint(&provider.endpoint)
}

fn is_loopback_endpoint(endpoint: &str) -> bool {
    let endpoint = endpoint.trim().to_ascii_lowercase();
    endpoint.starts_with("http://localhost")
        || endpoint.starts_with("https://localhost")
        || endpoint.starts_with("http://127.")
        || endpoint.starts_with("https://127.")
        || endpoint.starts_with("http://[::1]")
        || endpoint.starts_with("https://[::1]")
}

fn looks_like_env_var_name(value: &str) -> bool {
    let mut chars = value.chars();
    match chars.next() {
        Some(first) if first == '_' || first.is_ascii_alphabetic() => {}
        _ => return false,
    }
    chars.all(|ch| ch == '_' || ch.is_ascii_alphanumeric())
}

fn sanitize_endpoint(endpoint: &str) -> String {
    let mut result = endpoint.to_string();
    if let Some(scheme_pos) = result.find("://") {
        let after_scheme = scheme_pos + 3;
        if let Some(at_rel) = result[after_scheme..].find('@') {
            let at_pos = after_scheme + at_rel;
            result.replace_range(after_scheme..at_pos, "<redacted>");
        }
    }
    if let Some(query_pos) = result.find('?') {
        result.truncate(query_pos);
        result.push_str("?<redacted>");
    }
    result
}

// ── Tests ─────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{ModelRouteConfig, ProviderConfig};

    fn make_config_with_routes() -> Config {
        let mut config = Config::default();
        config.providers.insert(
            "local_ollama".to_string(),
            ProviderConfig {
                provider_type: "ollama".to_string(),
                endpoint: "http://localhost:11434".to_string(),
                api_key_env: None,
            },
        );
        config.providers.insert(
            "cloud_openai_compat".to_string(),
            ProviderConfig {
                provider_type: "openai_compatible".to_string(),
                endpoint: "http://127.0.0.1:8317/v1".to_string(),
                api_key_env: Some("COZMIO_CLOUD_API_KEY".to_string()),
            },
        );
        config.model_routes.insert(
            "local_vision".to_string(),
            ModelRouteConfig {
                provider: "local_ollama".to_string(),
                model: "qwen3-vl:4b".to_string(),
                timeout_secs: 600,
            },
        );
        config.model_routes.insert(
            "default_fast".to_string(),
            ModelRouteConfig {
                provider: "cloud_openai_compat".to_string(),
                model: "gemini-3-flash-preview".to_string(),
                timeout_secs: 120,
            },
        );
        config
            .agent_routes
            .routes
            .insert("recall_agent".to_string(), "local_vision".to_string());
        config
            .agent_routes
            .routes
            .insert("memory_curator".to_string(), "default_fast".to_string());
        config.agent_routes.default_route = Some("default_fast".to_string());
        config
    }

    #[test]
    fn build_registry_valid_config() {
        // Set the env var so the api_key_env check passes.
        std::env::set_var("COZMIO_CLOUD_API_KEY", "test-key-for-unit-test");
        let config = make_config_with_routes();
        let registry = build_registry(&config).unwrap();

        // Explicit agent route
        let recall = registry.resolve("recall_agent").unwrap();
        assert_eq!(recall.route_name, "local_vision");
        assert_eq!(recall.provider_type, "ollama");
        assert_eq!(recall.model, "qwen3-vl:4b");
        assert_eq!(recall.source, RouteSource::ExplicitAgentRoute);

        let curator = registry.resolve("memory_curator").unwrap();
        assert_eq!(curator.route_name, "default_fast");
        assert_eq!(curator.provider_type, "openai_compatible");
        assert_eq!(curator.model, "gemini-3-flash-preview");
        assert_eq!(curator.source, RouteSource::ExplicitAgentRoute);

        // Cleanup
        std::env::remove_var("COZMIO_CLOUD_API_KEY");
    }

    #[test]
    fn route_snapshot_uses_same_resolved_route_as_runtime_registry() {
        std::env::set_var("COZMIO_CLOUD_API_KEY", "test-key-for-unit-test");
        let config = make_config_with_routes();
        let registry = build_registry(&config).unwrap();
        let runtime = registry.resolve("recall_agent").unwrap();
        let diagnostic = resolve_agent_route_snapshot(&config, "recall_agent");

        assert_eq!(diagnostic.status, "green");
        assert_eq!(
            diagnostic.route_key.as_deref(),
            Some(runtime.route_name.as_str())
        );
        assert_eq!(
            diagnostic.provider_key.as_deref(),
            Some(runtime.provider_name.as_str())
        );
        assert_eq!(
            diagnostic.provider_type.as_deref(),
            Some(runtime.provider_type.as_str())
        );
        assert_eq!(diagnostic.model.as_deref(), Some(runtime.model.as_str()));
        assert_eq!(diagnostic.timeout_secs, Some(runtime.timeout_secs));
        assert_eq!(diagnostic.source, runtime.source.as_str());
        assert_eq!(diagnostic.config_source, "agents.routes.recall_agent");
        assert_eq!(diagnostic.fallback_source, None);

        std::env::remove_var("COZMIO_CLOUD_API_KEY");
    }

    #[test]
    fn route_snapshot_recall_without_agent_binding_is_red() {
        let mut config = Config::default();
        config.providers.insert(
            "local_ollama".to_string(),
            ProviderConfig {
                provider_type: "ollama".to_string(),
                endpoint: "http://localhost:11434".to_string(),
                api_key_env: None,
            },
        );
        config.model_routes.insert(
            "local_vision".to_string(),
            ModelRouteConfig {
                provider: "local_ollama".to_string(),
                model: "qwen3-vl:4b".to_string(),
                timeout_secs: 600,
            },
        );

        let diagnostic = resolve_agent_route_snapshot(&config, "recall_agent");
        assert_eq!(diagnostic.status, "red");
        assert_eq!(diagnostic.source, "missing");
        assert_eq!(diagnostic.config_source, "agents.routes.recall_agent");
        assert!(diagnostic.route_key.is_none());
        assert!(diagnostic
            .diagnostics
            .iter()
            .any(|diag| diag.level == "red" && diag.code == "missing_agent_route"));
    }

    #[test]
    fn route_snapshot_does_not_serialize_resolved_api_key() {
        std::env::set_var("COZMIO_CLOUD_API_KEY", "unit-test-secret-value");
        let config = make_config_with_routes();
        let diagnostic = resolve_agent_route_snapshot(&config, "memory_curator");
        let json = serde_json::to_string(&diagnostic).unwrap();

        assert_eq!(diagnostic.status, "green");
        assert!(!json.contains("api_key"));
        assert!(!json.contains("unit-test-secret-value"));

        std::env::remove_var("COZMIO_CLOUD_API_KEY");
    }

    #[test]
    fn route_snapshot_sanitizes_endpoint_userinfo_and_query() {
        std::env::set_var("COZMIO_CLOUD_API_KEY", "test-key");
        let mut config = Config::default();
        config.providers.insert(
            "cloud".to_string(),
            ProviderConfig {
                provider_type: "openai_compatible".to_string(),
                endpoint: "https://user:pass@example.test/v1?api_key=secret".to_string(),
                api_key_env: Some("COZMIO_CLOUD_API_KEY".to_string()),
            },
        );
        config.model_routes.insert(
            "cloud_default".to_string(),
            ModelRouteConfig {
                provider: "cloud".to_string(),
                model: "test-model".to_string(),
                timeout_secs: 60,
            },
        );
        config
            .agent_routes
            .routes
            .insert("memory_curator".to_string(), "cloud_default".to_string());

        let diagnostic = resolve_agent_route_snapshot(&config, "memory_curator");
        assert_eq!(
            diagnostic.endpoint.as_deref(),
            Some("https://<redacted>@example.test/v1?<redacted>")
        );

        std::env::remove_var("COZMIO_CLOUD_API_KEY");
    }

    #[test]
    fn build_registry_invalid_provider_ref() {
        let mut config = Config::default();
        config.model_routes.insert(
            "bad_route".to_string(),
            ModelRouteConfig {
                provider: "nonexistent_provider".to_string(),
                model: "test".to_string(),
                timeout_secs: 60,
            },
        );
        let err = build_registry(&config).unwrap_err();
        assert_eq!(err.len(), 1);
        assert!(matches!(
            err[0],
            RouteRegistryError::InvalidProviderReference { .. }
        ));
    }

    #[test]
    fn build_registry_invalid_route_ref() {
        let mut config = Config::default();
        config.providers.insert(
            "p".to_string(),
            ProviderConfig {
                provider_type: "ollama".to_string(),
                endpoint: "http://localhost:11434".to_string(),
                api_key_env: None,
            },
        );
        config.model_routes.insert(
            "r".to_string(),
            ModelRouteConfig {
                provider: "p".to_string(),
                model: "m".to_string(),
                timeout_secs: 60,
            },
        );
        config
            .agent_routes
            .routes
            .insert("agent_x".to_string(), "nonexistent_route".to_string());
        let err = build_registry(&config).unwrap_err();
        assert_eq!(err.len(), 1);
        assert!(matches!(
            err[0],
            RouteRegistryError::InvalidRouteReference { .. }
        ));
    }

    #[test]
    fn build_registry_invalid_default_route() {
        let mut config = Config::default();
        config.providers.insert(
            "p".to_string(),
            ProviderConfig {
                provider_type: "ollama".to_string(),
                endpoint: "http://localhost:11434".to_string(),
                api_key_env: None,
            },
        );
        config.agent_routes.default_route = Some("nonexistent".to_string());
        let err = build_registry(&config).unwrap_err();
        assert_eq!(err.len(), 1);
        assert!(matches!(
            err[0],
            RouteRegistryError::InvalidDefaultRoute { .. }
        ));
    }

    #[test]
    fn build_registry_missing_api_key_env() {
        let mut config = Config::default();
        config.providers.insert(
            "cloud".to_string(),
            ProviderConfig {
                provider_type: "openai_compatible".to_string(),
                endpoint: "https://api.example.test/v1".to_string(),
                api_key_env: Some("COZMIO_TEST_MISSING_KEY_12345".to_string()),
            },
        );
        config.model_routes.insert(
            "r".to_string(),
            ModelRouteConfig {
                provider: "cloud".to_string(),
                model: "m".to_string(),
                timeout_secs: 60,
            },
        );
        config.agent_routes.default_route = Some("r".to_string());
        let err = build_registry(&config).unwrap_err();
        assert!(err
            .iter()
            .any(|e| matches!(e, RouteRegistryError::ApiKeyMissing { .. })));
    }

    #[test]
    fn build_registry_allows_missing_api_key_for_loopback_openai_compatible() {
        let mut config = Config::default();
        config.providers.insert(
            "cloud".to_string(),
            ProviderConfig {
                provider_type: "openai_compatible".to_string(),
                endpoint: "http://127.0.0.1:8317/v1".to_string(),
                api_key_env: Some("COZMIO_TEST_MISSING_KEY_12345".to_string()),
            },
        );
        config.model_routes.insert(
            "r".to_string(),
            ModelRouteConfig {
                provider: "cloud".to_string(),
                model: "m".to_string(),
                timeout_secs: 60,
            },
        );
        config.agent_routes.default_route = Some("r".to_string());

        let registry = build_registry(&config).unwrap();
        let snapshot = registry.resolve("recall_agent").unwrap();
        assert_eq!(snapshot.provider_type, "openai_compatible");
        assert_eq!(snapshot.api_key, None);
    }

    #[test]
    fn build_registry_uses_literal_api_key_for_loopback_when_value_is_not_env_name() {
        let mut config = Config::default();
        config.providers.insert(
            "cloud".to_string(),
            ProviderConfig {
                provider_type: "openai_compatible".to_string(),
                endpoint: "http://localhost:8317/v1".to_string(),
                api_key_env: Some("sk-local-proxy-test-key".to_string()),
            },
        );
        config.model_routes.insert(
            "r".to_string(),
            ModelRouteConfig {
                provider: "cloud".to_string(),
                model: "m".to_string(),
                timeout_secs: 60,
            },
        );
        config.agent_routes.default_route = Some("r".to_string());

        let registry = build_registry(&config).unwrap();
        let snapshot = registry.resolve("recall_agent").unwrap();
        assert_eq!(snapshot.api_key.as_deref(), Some("sk-local-proxy-test-key"));
    }

    #[test]
    fn api_key_missing_display_redacts_secret_like_env_var() {
        let err = RouteRegistryError::ApiKeyMissing {
            provider_name: "cloud".to_string(),
            env_var: "sk-test-secret-value".to_string(),
        };
        let rendered = err.to_string();
        assert!(!rendered.contains("sk-test-secret-value"));
        assert!(rendered.contains("redacted"));
    }

    #[test]
    fn empty_providers_falls_back_to_legacy() {
        let mut config = Config::default();
        config.provider_type = "ollama".to_string();
        config.ollama_url = "http://localhost:11434".to_string();
        config.model_name = "qwen3-vl:4b".to_string();

        let registry = build_registry(&config).unwrap();
        let snapshot = registry.resolve("recall_agent").unwrap();
        assert_eq!(snapshot.source, RouteSource::LegacySynthetic);
        assert_eq!(snapshot.provider_type, "ollama");
        assert_eq!(snapshot.model, "qwen3-vl:4b");
        assert_eq!(snapshot.endpoint, "http://localhost:11434");
    }

    #[test]
    fn legacy_registry_covers_all_known_agents() {
        let config = Config::default();
        let registry = build_registry(&config).unwrap();
        for agent in KNOWN_AGENTS {
            let s = registry.resolve(agent).unwrap();
            assert_eq!(s.source, RouteSource::LegacySynthetic);
            assert_eq!(s.agent_name, *agent);
        }
    }

    #[test]
    fn legacy_registry_from_cloud_config() {
        let mut config = Config::default();
        config.provider_type = "openai_compatible".to_string();
        config.cloud_endpoint = "http://127.0.0.1:8317/v1".to_string();
        config.cloud_model = "gemini-3-flash-preview".to_string();
        config.model_name = "qwen3-vl:4b".to_string();

        let registry = build_registry(&config).unwrap();
        let snapshot = registry.resolve("recall_agent").unwrap();
        assert_eq!(snapshot.provider_type, "openai_compatible");
        assert_eq!(snapshot.model, "gemini-3-flash-preview");
        assert_eq!(snapshot.endpoint, "http://127.0.0.1:8317/v1");
    }

    #[test]
    fn resolve_default_route_when_agent_not_explicit() {
        std::env::set_var("COZMIO_CLOUD_API_KEY", "test-key");
        let config = make_config_with_routes();
        let registry = build_registry(&config).unwrap();

        // "unknown_agent" is not in agent_routes.routes → should get default
        let snapshot = registry.resolve("unknown_agent").unwrap();
        assert_eq!(snapshot.source, RouteSource::Default);
        assert_eq!(snapshot.route_name, "default_fast");

        std::env::remove_var("COZMIO_CLOUD_API_KEY");
    }

    #[test]
    fn resolve_returns_none_when_no_default_and_no_explicit() {
        let mut config = Config::default();
        config.providers.insert(
            "p".to_string(),
            ProviderConfig {
                provider_type: "ollama".to_string(),
                endpoint: "http://localhost:11434".to_string(),
                api_key_env: None,
            },
        );
        // No agent_routes, no default_route
        let registry = build_registry(&config).unwrap();
        assert!(registry.resolve("any_agent").is_none());
    }
}
