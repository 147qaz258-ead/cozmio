//! Agent model router — thin wrapper around the route registry.
//!
//! Provides `resolve(agent_name) → ResolvedRouteSnapshot` for all agents.
//! Constructed once at startup from application config.

use crate::config::Config;
use crate::model_route_registry::{
    self, ResolvedRouteSnapshot, RouteSource, ValidatedRouteRegistry,
};

/// Central router that maps agent names to resolved route snapshots.
///
/// Construct via [`AgentModelRouter::new`] which validates config and builds
/// the registry.  If config has no `providers`, falls back to legacy mode
/// automatically.
pub struct AgentModelRouter {
    registry: ValidatedRouteRegistry,
    /// Whether this router was built from legacy flat config fields.
    pub is_legacy: bool,
}

impl AgentModelRouter {
    /// Build a router from application config.
    ///
    /// If `config.providers` is empty, synthesizes a legacy registry from
    /// the flat config fields (`provider_type` / `ollama_url` / `cloud_*`).
    /// Returns `Err` only when explicit routing config has validation errors
    /// (bad references, missing API keys).
    pub fn new(config: &Config) -> Result<Self, String> {
        let is_legacy = config.providers.is_empty();
        let registry = model_route_registry::build_registry(config)
            .map_err(|errs| {
                errs.iter()
                    .map(|e| e.to_string())
                    .collect::<Vec<_>>()
                    .join("; ")
            })?;
        Ok(Self { registry, is_legacy })
    }

    /// Resolve an agent name to its route snapshot.
    ///
    /// Returns `None` only when there is no explicit mapping AND no default
    /// (should not happen in practice since legacy mode always provides one).
    pub fn resolve(&self, agent_name: &str) -> Option<&ResolvedRouteSnapshot> {
        self.registry.resolve(agent_name)
    }

    /// Log a `[model_route]` line for the given agent.
    /// Call this right after resolving, before constructing the provider.
    pub fn log_route(&self, agent_name: &str) {
        if let Some(snapshot) = self.resolve(agent_name) {
            log::info!(
                "[model_route] agent={} route={} provider={} provider_type={} endpoint={} model={} timeout={} source={:?}",
                snapshot.agent_name,
                snapshot.route_name,
                snapshot.provider_name,
                snapshot.provider_type,
                snapshot.endpoint,
                snapshot.model,
                snapshot.timeout_secs,
                snapshot.source,
            );
        } else {
            log::warn!(
                "[model_route] agent={} — no route found (no explicit mapping, no default)",
                agent_name
            );
        }
    }
}
