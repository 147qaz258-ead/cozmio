//! Application configuration types.
//!
//! Local to this crate because `cozmio_context` cannot depend on
//! `src-tauri`. The types here match the shape from `src-tauri/src/config.rs`
//! so that model route / model client code compiles.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Provider configuration for a named provider entry.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProviderConfig {
    pub provider_type: String,
    pub endpoint: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key_env: Option<String>,
}

impl Default for ProviderConfig {
    fn default() -> Self {
        Self {
            provider_type: "ollama".to_string(),
            endpoint: "http://127.0.0.1:11434".to_string(),
            api_key_env: None,
        }
    }
}

/// Model route configuration.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ModelRouteConfig {
    pub provider: String,
    pub model: String,
    #[serde(default = "default_timeout_secs")]
    pub timeout_secs: u64,
}

fn default_timeout_secs() -> u64 {
    600
}

impl Default for ModelRouteConfig {
    fn default() -> Self {
        Self {
            provider: String::new(),
            model: String::new(),
            timeout_secs: default_timeout_secs(),
        }
    }
}

/// Agent routes configuration.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct AgentRoutesConfig {
    #[serde(default)]
    pub routes: HashMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_route: Option<String>,
}

/// Main application configuration.
///
/// Includes both the legacy flat fields and the new explicit routing fields.
/// When `providers` is empty the system synthesizes a legacy registry from
/// the flat fields.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Config {
    // Legacy flat fields
    pub ollama_url: String,
    pub model_name: String,
    pub poll_interval_secs: u64,
    pub window_change_detection: bool,
    pub same_window_recheck_secs: u64,
    pub execute_auto: bool,
    pub request_use_native_dialog: bool,
    pub execute_delay_secs: u64,
    pub model_timeout_secs: u64,
    pub text_model_timeout_secs: u64,
    pub shadow_mode_enabled: bool,
    pub memory_flywheel_enabled: bool,
    pub memory_maintenance_mode: String,
    pub consolidation_model_name: Option<String>,
    pub curator_model_name: Option<String>,
    pub screenpipe_enabled: bool,
    pub screenpipe_base_url: String,
    pub screenpipe_content_type: String,
    pub screenpipe_import_limit: usize,
    pub last_check_at: Option<String>,
    pub update_channel: String,
    pub provider_type: String,
    pub cloud_endpoint: String,
    pub cloud_api_key: String,
    pub cloud_model: String,
    pub curator_nightly_hour: Option<u32>,

    // Explicit routing fields
    #[serde(default)]
    pub providers: HashMap<String, ProviderConfig>,
    #[serde(default)]
    pub model_routes: HashMap<String, ModelRouteConfig>,
    #[serde(default)]
    pub agent_routes: AgentRoutesConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            ollama_url: "http://127.0.0.1:11434".to_string(),
            model_name: "qwen3-vl:4b".to_string(),
            poll_interval_secs: 3,
            window_change_detection: true,
            same_window_recheck_secs: 15,
            execute_auto: true,
            request_use_native_dialog: true,
            execute_delay_secs: 1,
            model_timeout_secs: 45,
            text_model_timeout_secs: 30,
            shadow_mode_enabled: false,
            memory_flywheel_enabled: true,
            memory_maintenance_mode: "local".to_string(),
            consolidation_model_name: None,
            curator_model_name: None,
            screenpipe_enabled: true,
            screenpipe_base_url: "http://localhost:3030".to_string(),
            screenpipe_content_type: "all".to_string(),
            screenpipe_import_limit: 20,
            last_check_at: None,
            update_channel: "stable".to_string(),
            provider_type: "ollama".to_string(),
            cloud_endpoint: String::new(),
            cloud_api_key: String::new(),
            cloud_model: String::new(),
            curator_nightly_hour: None,
            providers: HashMap::new(),
            model_routes: HashMap::new(),
            agent_routes: AgentRoutesConfig::default(),
        }
    }
}
