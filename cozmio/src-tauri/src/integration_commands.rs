//! Tauri commands for the integration registry.
//!
//! These commands are the frontend-facing API for managing integrations.
//! They delegate to `IntegrationRegistry` which is stored as Tauri managed state.

use std::sync::Arc;

use tauri::State;

use crate::integration_registry::IntegrationRegistry;
use crate::integration_types::{IntegrationConfigureRequest, IntegrationInfo, IntegrationState};

/// List all registered integrations with their manifest and current state.
#[tauri::command]
pub async fn integration_list(
    registry: State<'_, Arc<IntegrationRegistry>>,
) -> Result<Vec<IntegrationInfo>, String> {
    Ok(registry.list().await)
}

/// Get the cached state of a single integration.
#[tauri::command]
pub async fn integration_get_status(
    registry: State<'_, Arc<IntegrationRegistry>>,
    name: String,
) -> Result<Option<IntegrationState>, String> {
    Ok(registry.get_status(&name).await)
}

/// Activate an integration by name.
#[tauri::command]
pub async fn integration_activate(
    registry: State<'_, Arc<IntegrationRegistry>>,
    name: String,
) -> Result<IntegrationState, String> {
    registry.activate(&name).await
}

/// Deactivate an integration by name.
#[tauri::command]
pub async fn integration_deactivate(
    registry: State<'_, Arc<IntegrationRegistry>>,
    name: String,
) -> Result<IntegrationState, String> {
    registry.deactivate(&name).await
}

/// Configure an integration with new field values.
#[tauri::command]
pub async fn integration_configure(
    registry: State<'_, Arc<IntegrationRegistry>>,
    request: IntegrationConfigureRequest,
) -> Result<IntegrationState, String> {
    registry.configure(&request.name, &request.config).await
}
