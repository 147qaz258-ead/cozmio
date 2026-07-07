//! Integration type definitions for the universal integration registry.
//!
//! Each integration declares a manifest (metadata + config schema) and
//! the registry tracks runtime state. New integrations only need to
//! implement `IntegrationAdapter` and register — zero frontend code.

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Status
// ---------------------------------------------------------------------------

/// Lifecycle status of a single integration.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum IntegrationStatus {
    /// Config not yet provided (no credentials / required fields missing).
    Unconfigured,
    /// Integration is active and operational.
    Active,
    /// Integration is explicitly deactivated by the user.
    Inactive,
    /// Integration encountered an error (message cached).
    Error(String),
}

// ---------------------------------------------------------------------------
// Config schema
// ---------------------------------------------------------------------------

/// Field type for the declarative config schema.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FieldType {
    String,
    Password,
    Url,
    Number,
    Boolean,
}

/// A single config field declaration. The frontend `ConfigForm` renders
/// these automatically — no per-integration UI code needed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfigField {
    /// Machine-readable key (used as secure_storage key).
    pub key: String,
    /// Human-readable label shown in the form.
    pub label: String,
    /// What kind of input widget to render.
    pub field_type: FieldType,
    /// Whether the field must be filled before activation.
    pub required: bool,
    /// Placeholder text for the input.
    #[serde(default)]
    pub placeholder: Option<String>,
    /// If true, the value is stored in secure_storage and never sent
    /// to the frontend in plain text.
    #[serde(default)]
    pub secret: bool,
}

// ---------------------------------------------------------------------------
// Manifest
// ---------------------------------------------------------------------------

/// Static metadata for an integration. Provided by the `IntegrationAdapter`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntegrationManifest {
    /// Machine-readable name (e.g. "injective").
    pub name: String,
    /// Display name shown in the UI (e.g. "Injective Space").
    pub display_name: String,
    /// One-line description.
    pub description: String,
    /// Icon identifier (lucide icon name or emoji).
    #[serde(default)]
    pub icon: Option<String>,
    /// Integration category (e.g. "sidecar", "oauth", "native").
    pub integration_type: String,
    /// Declarative config fields — the frontend renders these automatically.
    pub config_schema: Vec<ConfigField>,
}

// ---------------------------------------------------------------------------
// Runtime state
// ---------------------------------------------------------------------------

/// Runtime state of a single integration, cached in the registry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntegrationState {
    /// Integration name (matches manifest.name).
    pub name: String,
    /// Current lifecycle status.
    pub status: IntegrationStatus,
    /// Optional identity data (e.g. Injective agent_id + address).
    /// Stored as opaque JSON — the registry doesn't interpret it.
    #[serde(default)]
    pub identity: Option<serde_json::Value>,
    /// Cached error message when status is Error.
    #[serde(default)]
    pub error: Option<String>,
}

/// Summary returned by `integration_list` — manifest + current state.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntegrationInfo {
    pub manifest: IntegrationManifest,
    pub state: IntegrationState,
}

// ---------------------------------------------------------------------------
// Event payload
// ---------------------------------------------------------------------------

/// Payload for the `integration:status_changed` Tauri event.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntegrationStatusPayload {
    pub name: String,
    pub status: IntegrationStatus,
    #[serde(default)]
    pub identity: Option<serde_json::Value>,
}

// ---------------------------------------------------------------------------
// Configure request
// ---------------------------------------------------------------------------

/// Payload for the `integration_configure` command.
#[derive(Debug, Clone, Deserialize)]
pub struct IntegrationConfigureRequest {
    pub name: String,
    /// Field key → field value (strings; the adapter converts as needed).
    pub config: std::collections::HashMap<String, String>,
}
