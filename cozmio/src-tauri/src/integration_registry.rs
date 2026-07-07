//! Integration registry — central backend for managing all integrations.
//!
//! Each integration registers an `IntegrationAdapter` at startup.
//! The registry initializes all adapters once, caches results, and
//! pushes state changes to the frontend via Tauri events.
//!
//! Front-end never pulls — it listens to `integration:status_changed`
//! events and calls `integration_list` only on first mount.

use std::collections::HashMap;
use std::sync::Arc;

use tauri::AppHandle;
use tauri::Emitter;
use tokio::sync::RwLock;

use super::integration_types::{
    IntegrationInfo, IntegrationManifest, IntegrationState, IntegrationStatus,
    IntegrationStatusPayload,
};

// ---------------------------------------------------------------------------
// Adapter trait
// ---------------------------------------------------------------------------

/// Trait that each integration implements. The registry calls these
/// methods; adapters wrap their sidecar / OAuth / native logic.
pub trait IntegrationAdapter: Send + Sync {
    /// Machine-readable name (must match manifest.name).
    fn name(&self) -> &str;

    /// Static manifest: display name, config schema, etc.
    fn manifest(&self) -> IntegrationManifest;

    /// Initialize the integration at app startup.
    /// Called once; the result is cached in the registry.
    fn init(&self) -> Result<IntegrationState, String>;

    /// Activate the integration (e.g. run sidecar registration).
    fn activate(&self) -> Result<IntegrationState, String>;

    /// Deactivate the integration.
    fn deactivate(&self) -> Result<IntegrationState, String>;

    /// Configure the integration with new field values.
    /// The default implementation re-runs `init()`.
    fn configure(&self, _config: &HashMap<String, String>) -> Result<IntegrationState, String> {
        // Default: just re-init after config is persisted by the caller.
        self.init()
    }
}

// ---------------------------------------------------------------------------
// Registry
// ---------------------------------------------------------------------------

/// Central registry that owns all integration adapters and their cached state.
pub struct IntegrationRegistry {
    /// Static manifests, keyed by integration name.
    manifests: HashMap<String, IntegrationManifest>,
    /// Cached runtime state, keyed by integration name.
    states: RwLock<HashMap<String, IntegrationState>>,
    /// Adapter implementations, keyed by integration name.
    adapters: HashMap<String, Arc<dyn IntegrationAdapter>>,
    /// Tauri app handle for emitting events.
    app_handle: AppHandle,
}

impl IntegrationRegistry {
    /// Create a new empty registry.
    pub fn new(app_handle: AppHandle) -> Self {
        Self {
            manifests: HashMap::new(),
            states: RwLock::new(HashMap::new()),
            adapters: HashMap::new(),
            app_handle,
        }
    }

    /// Register an integration adapter. Call this during app setup,
    /// before `init_all()`.
    pub fn register(&mut self, adapter: Arc<dyn IntegrationAdapter>) {
        let name = adapter.name().to_string();
        let manifest = adapter.manifest();
        self.manifests.insert(name.clone(), manifest);
        self.adapters.insert(name, adapter);
    }

    /// Initialize all registered integrations. Call once at app startup.
    /// For each adapter, calls `init()` and caches the result.
    /// Emits `integration:status_changed` for each integration.
    pub async fn init_all(&self) {
        let mut states = self.states.write().await;
        for (name, adapter) in &self.adapters {
            let state = match adapter.init() {
                Ok(s) => s,
                Err(e) => IntegrationState {
                    name: name.clone(),
                    status: IntegrationStatus::Error(e.clone()),
                    identity: None,
                    error: Some(e),
                },
            };
            let payload = IntegrationStatusPayload {
                name: state.name.clone(),
                status: state.status.clone(),
                identity: state.identity.clone(),
            };
            let _ = self.app_handle.emit("integration:status_changed", &payload);
            states.insert(name.clone(), state);
        }
    }

    /// Get the cached state for a single integration (zero IO).
    pub async fn get_status(&self, name: &str) -> Option<IntegrationState> {
        let states = self.states.read().await;
        states.get(name).cloned()
    }

    /// List all integrations with their manifest + current state.
    pub async fn list(&self) -> Vec<IntegrationInfo> {
        let states = self.states.read().await;
        let mut result = Vec::new();
        for (name, manifest) in &self.manifests {
            let state = states
                .get(name)
                .cloned()
                .unwrap_or_else(|| IntegrationState {
                    name: name.clone(),
                    status: IntegrationStatus::Unconfigured,
                    identity: None,
                    error: None,
                });
            result.push(IntegrationInfo {
                manifest: manifest.clone(),
                state,
            });
        }
        result
    }

    /// Activate an integration by name.
    pub async fn activate(&self, name: &str) -> Result<IntegrationState, String> {
        let adapter = self
            .adapters
            .get(name)
            .ok_or_else(|| format!("integration not found: {name}"))?;
        let state = adapter.activate()?;
        self.update_and_emit(&state).await;
        Ok(state)
    }

    /// Deactivate an integration by name.
    pub async fn deactivate(&self, name: &str) -> Result<IntegrationState, String> {
        let adapter = self
            .adapters
            .get(name)
            .ok_or_else(|| format!("integration not found: {name}"))?;
        let state = adapter.deactivate()?;
        self.update_and_emit(&state).await;
        Ok(state)
    }

    /// Configure an integration with new field values.
    /// The caller is responsible for persisting config to secure_storage
    /// before calling this.
    pub async fn configure(
        &self,
        name: &str,
        config: &HashMap<String, String>,
    ) -> Result<IntegrationState, String> {
        let adapter = self
            .adapters
            .get(name)
            .ok_or_else(|| format!("integration not found: {name}"))?;
        let state = adapter.configure(config)?;
        self.update_and_emit(&state).await;
        Ok(state)
    }

    /// Internal: update cached state and emit Tauri event.
    async fn update_and_emit(&self, state: &IntegrationState) {
        let payload = IntegrationStatusPayload {
            name: state.name.clone(),
            status: state.status.clone(),
            identity: state.identity.clone(),
        };
        {
            let mut states = self.states.write().await;
            states.insert(state.name.clone(), state.clone());
        }
        let _ = self.app_handle.emit("integration:status_changed", &payload);
    }
}
