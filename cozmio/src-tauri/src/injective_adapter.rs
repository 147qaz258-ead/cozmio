//! Injective adapter for the integration registry.
//!
//! Wraps the existing `sidecar` / `activation` logic behind the
//! `IntegrationAdapter` trait so the registry can manage Injective
//! like any other integration.

use std::collections::HashMap;
use std::sync::Arc;

use crate::integration_registry::IntegrationAdapter;
use crate::integration_types::{
    ConfigField, FieldType, IntegrationManifest, IntegrationState, IntegrationStatus,
};
use cozmio_injective::config::InjectiveConfig;
use cozmio_injective::sidecar;

/// Build an InjectiveConfig from the default paths + optional overrides.
///
/// Config values come from secure_storage (via the `configure` command),
/// not from environment variables.
fn build_config_from_overrides(overrides: &HashMap<String, String>) -> InjectiveConfig {
    let app_data = dirs::data_dir().unwrap_or_else(|| std::path::PathBuf::from("."));
    let cozmio_dir = app_data.join("cozmio");

    let mut config = InjectiveConfig {
        runtime_dir: cozmio_dir.join("runtime").join("injective"),
        world_dir: cozmio_dir.join("runtime").join("world"),
        register_script_path: Some(std::path::PathBuf::from("scripts/injective-register.mjs")),
        ..Default::default()
    };

    if let Some(pk) = overrides.get("private_key") {
        config.private_key = Some(pk.clone());
    }
    if let Some(jwt) = overrides.get("pinata_jwt") {
        config.pinata_jwt = Some(jwt.clone());
    }
    if let Some(net) = overrides.get("network") {
        config.network = net.clone();
    }

    config
}

/// Build a default config (no overrides — reads whatever is on disk).
fn build_default_config() -> InjectiveConfig {
    build_config_from_overrides(&HashMap::new())
}

/// Injective integration adapter.
pub struct InjectiveAdapter;

impl IntegrationAdapter for InjectiveAdapter {
    fn name(&self) -> &str {
        "injective"
    }

    fn manifest(&self) -> IntegrationManifest {
        IntegrationManifest {
            name: "injective".to_string(),
            display_name: "Injective Space".to_string(),
            description: "Register an on-chain agent identity and receive real-time market signals from the Injective blockchain.".to_string(),
            icon: Some("globe".to_string()),
            integration_type: "sidecar".to_string(),
            config_schema: vec![
                ConfigField {
                    key: "private_key".to_string(),
                    label: "Private Key".to_string(),
                    field_type: FieldType::Password,
                    required: true,
                    placeholder: Some("INJ_PRIVATE_KEY".to_string()),
                    secret: true,
                },
                ConfigField {
                    key: "pinata_jwt".to_string(),
                    label: "Pinata JWT".to_string(),
                    field_type: FieldType::Password,
                    required: true,
                    placeholder: Some("PINATA_JWT".to_string()),
                    secret: true,
                },
                ConfigField {
                    key: "network".to_string(),
                    label: "Network".to_string(),
                    field_type: FieldType::String,
                    required: false,
                    placeholder: Some("testnet".to_string()),
                    secret: false,
                },
            ],
        }
    }

    fn init(&self) -> Result<IntegrationState, String> {
        let config = build_default_config();
        if !sidecar::has_identity(&config) {
            // No identity file → unconfigured (or never registered).
            // Check if credentials exist to distinguish "unconfigured" vs "inactive".
            let has_creds = config.private_key.is_some() && config.pinata_jwt.is_some();
            if has_creds {
                Ok(IntegrationState {
                    name: "injective".to_string(),
                    status: IntegrationStatus::Inactive,
                    identity: None,
                    error: None,
                })
            } else {
                Ok(IntegrationState {
                    name: "injective".to_string(),
                    status: IntegrationStatus::Unconfigured,
                    identity: None,
                    error: None,
                })
            }
        } else {
            match sidecar::load_identity(&config) {
                Ok(reg) => Ok(IntegrationState {
                    name: "injective".to_string(),
                    status: IntegrationStatus::Active,
                    identity: Some(serde_json::to_value(&reg).unwrap_or_default()),
                    error: None,
                }),
                Err(e) => Ok(IntegrationState {
                    name: "injective".to_string(),
                    status: IntegrationStatus::Error(format!("Failed to load identity: {e}")),
                    identity: None,
                    error: Some(format!("Failed to load identity: {e}")),
                }),
            }
        }
    }

    fn activate(&self) -> Result<IntegrationState, String> {
        let config = build_default_config();
        if config.private_key.is_none() || config.pinata_jwt.is_none() {
            return Err("Injective requires private_key and pinata_jwt to activate".to_string());
        }

        // Run sidecar registration (blocking, wraps async).
        let rt = tokio::runtime::Runtime::new().map_err(|e| format!("tokio runtime: {e}"))?;
        rt.block_on(async {
            match sidecar::run_registration(&config).await {
                Ok(reg) => {
                    log::info!("[injective] registered: {}", reg.scan_url);
                    Ok(IntegrationState {
                        name: "injective".to_string(),
                        status: IntegrationStatus::Active,
                        identity: Some(serde_json::to_value(&reg).unwrap_or_default()),
                        error: None,
                    })
                }
                Err(e) => {
                    let msg = format!("Registration failed: {e}");
                    log::error!("[injective] {msg}");
                    Ok(IntegrationState {
                        name: "injective".to_string(),
                        status: IntegrationStatus::Error(msg.clone()),
                        identity: None,
                        error: Some(msg),
                    })
                }
            }
        })
    }

    fn deactivate(&self) -> Result<IntegrationState, String> {
        let config = build_default_config();
        // Deactivate: stop the signal feeder, but keep identity on disk.
        // The existing activation.rs uses static flags — we delegate.
        match cozmio_injective::activation::deactivate(&config) {
            Ok(()) => Ok(IntegrationState {
                name: "injective".to_string(),
                status: IntegrationStatus::Inactive,
                identity: None,
                error: None,
            }),
            Err(e) => {
                let msg = format!("Deactivation failed: {e}");
                Ok(IntegrationState {
                    name: "injective".to_string(),
                    status: IntegrationStatus::Error(msg.clone()),
                    identity: None,
                    error: Some(msg),
                })
            }
        }
    }

    fn configure(&self, config: &HashMap<String, String>) -> Result<IntegrationState, String> {
        // Build config with the new overrides and re-init.
        let inj_config = build_config_from_overrides(config);

        // Persist credentials to secure_storage via the integration command layer.
        // The adapter only reads what it's given; persistence is handled externally.
        if inj_config.private_key.is_none() || inj_config.pinata_jwt.is_none() {
            return Ok(IntegrationState {
                name: "injective".to_string(),
                status: IntegrationStatus::Unconfigured,
                identity: None,
                error: None,
            });
        }

        // Re-init with new config to check if we can auto-activate.
        self.init()
    }
}
