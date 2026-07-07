use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// A registered provider — describes "how to connect" (endpoint + auth).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProviderConfig {
    /// "ollama" or "openai_compatible"
    pub provider_type: String,
    /// Base URL (e.g. "http://localhost:11434" or "http://127.0.0.1:8317/v1")
    pub endpoint: String,
    /// Name of the environment variable that holds the API key.
    /// None for providers that don't need a key (e.g. local ollama).
    #[serde(default)]
    pub api_key_env: Option<String>,
}

/// A model route — combines provider + model + timeout into a reusable template.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ModelRouteConfig {
    /// Key into the `providers` map.
    pub provider: String,
    /// Model name to send to the provider (e.g. "qwen3-vl:4b", "gemini-3-flash-preview").
    pub model: String,
    /// Per-request timeout in seconds.
    #[serde(default = "default_route_timeout")]
    pub timeout_secs: u64,
}

fn default_route_timeout() -> u64 {
    600
}

/// Agent-to-route mapping + default route.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AgentRoutesConfig {
    /// Explicit per-agent route assignments: agent_name → route_name.
    #[serde(default)]
    pub routes: HashMap<String, String>,
    /// Fallback route for agents not in `routes`.
    #[serde(default)]
    pub default_route: Option<String>,
    /// Team profiles keyed by team_id.
    #[serde(default)]
    pub teams: HashMap<String, crate::executors::TeamProfile>,
}

impl Default for AgentRoutesConfig {
    fn default() -> Self {
        Self {
            routes: HashMap::new(),
            default_route: None,
            teams: HashMap::new(),
        }
    }
}

/// OCR pipeline backend configuration.
///
/// Controls which OCR backend is used and how detection runs.
/// All fields have serde defaults so existing config files without an
/// `ocr` section continue to work unchanged.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OcrConfig {
    /// Backend identifier (e.g. "paddle_gpu", "paddle_cpu_safe", "uia_winocr").
    #[serde(default = "default_ocr_backend_id")]
    pub backend_id: String,

    /// Device selector: "auto" (try GPU, fall back to CPU), "gpu:0", "cpu".
    #[serde(default = "default_ocr_device")]
    pub device: String,

    /// Detection side length limit in pixels. Larger values detect
    /// smaller text but cost more VRAM/time.
    #[serde(default = "default_ocr_det_limit_side_len")]
    pub det_limit_side_len: u32,

    /// Confidence floor for world-memory writes. OCR hits below this
    /// threshold are still stored (Bronze layer) but excluded from
    /// the Silver materialised views that feed Recall.
    #[serde(default = "default_ocr_confidence_floor")]
    pub confidence_floor_for_world: f64,
}

fn default_ocr_backend_id() -> String {
    "paddle_gpu".to_string()
}
fn default_ocr_device() -> String {
    "auto".to_string()
}
fn default_ocr_det_limit_side_len() -> u32 {
    1280
}
fn default_ocr_confidence_floor() -> f64 {
    0.5
}

impl Default for OcrConfig {
    fn default() -> Self {
        Self {
            backend_id: default_ocr_backend_id(),
            device: default_ocr_device(),
            det_limit_side_len: default_ocr_det_limit_side_len(),
            confidence_floor_for_world: default_ocr_confidence_floor(),
        }
    }
}

/// Configuration structure for cozmio application
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub ollama_url: String,
    pub model_name: String,
    pub poll_interval_secs: u64,
    pub window_change_detection: bool,
    #[serde(default = "default_same_window_recheck_secs")]
    pub same_window_recheck_secs: u64,
    pub execute_auto: bool,
    pub request_use_native_dialog: bool,
    pub execute_delay_secs: u64,
    #[serde(default = "default_model_timeout_secs")]
    pub model_timeout_secs: u64,
    #[serde(default = "default_text_model_timeout_secs")]
    pub text_model_timeout_secs: u64,
    #[serde(default)]
    pub shadow_mode_enabled: bool,
    #[serde(default = "default_true")]
    pub memory_flywheel_enabled: bool,
    #[serde(default = "default_memory_mode")]
    pub memory_maintenance_mode: String, // "local" | "cloud" | "executor"
    #[serde(default)]
    pub consolidation_model_name: Option<String>,
    #[serde(default)]
    pub curator_model_name: Option<String>,
    #[serde(default = "default_true")]
    pub screenpipe_enabled: bool,
    #[serde(default = "default_screenpipe_base_url")]
    pub screenpipe_base_url: String,
    #[serde(default = "default_screenpipe_content_type")]
    pub screenpipe_content_type: String,
    #[serde(default = "default_screenpipe_import_limit")]
    pub screenpipe_import_limit: usize,
    #[serde(default)]
    pub last_check_at: Option<String>, // 新增: ISO8601 时间戳
    #[serde(default = "default_update_channel")]
    pub update_channel: String, // 新增: "stable" 或 "beta"
    /// Which chat backend the recall agent + main_loop should use.
    /// "ollama" (default, local 127.0.0.1:11434) or "openai_compatible"
    /// (any reverse proxy speaking the OpenAI Chat Completions API).
    /// The matching `cloud_*` fields below are required only when this is
    /// set to "openai_compatible".
    #[serde(default = "default_provider_type")]
    pub provider_type: String,
    /// Base URL for the cloud / proxy endpoint, no trailing slash.
    /// Empty when `provider_type == "ollama"`.
    #[serde(default)]
    pub cloud_endpoint: String,
    /// API key for the cloud provider. Empty when `provider_type == "ollama"`.
    #[serde(default)]
    pub cloud_api_key: String,
    /// Cloud-side model name. When non-empty and `provider_type ==
    /// "openai_compatible"`, the recall session reports this as `session.model`
    /// instead of `model_name`.
    #[serde(default)]
    pub cloud_model: String,
    /// Local hour (0-23) at which Curator nightly schedule fires.
    /// None = use DEFAULT_NIGHTLY_HOUR (3 = 03:00 local).
    #[serde(default)]
    pub curator_nightly_hour: Option<u32>,

    // ── Unified model routing (RP-1, 2026-05-29) ──────────────────────
    /// Registered providers: name → connection details.
    /// When empty, the system falls back to legacy flat fields
    /// (provider_type / ollama_url / cloud_*).
    #[serde(default)]
    pub providers: HashMap<String, ProviderConfig>,
    /// Registered model routes: name → provider + model + timeout.
    #[serde(default)]
    pub model_routes: HashMap<String, ModelRouteConfig>,
    /// Which agent uses which route, plus a default fallback.
    #[serde(default)]
    pub agent_routes: AgentRoutesConfig,

    // ── OCR pipeline config (RP-3, 2026-06-07) ────────────────────────
    /// OCR backend tuning. When absent from the JSON, serde fills in
    /// the defaults (GPU backend, auto device, 1280 side len, 0.5 floor).
    #[serde(default)]
    pub ocr: OcrConfig,
}

fn default_true() -> bool {
    true
}

fn default_memory_mode() -> String {
    "local".to_string()
}

fn default_update_channel() -> String {
    "stable".to_string()
}

fn default_provider_type() -> String {
    "ollama".to_string()
}

fn default_screenpipe_base_url() -> String {
    "http://localhost:3030".to_string()
}

fn default_screenpipe_content_type() -> String {
    "all".to_string()
}

fn default_screenpipe_import_limit() -> usize {
    20
}

fn default_same_window_recheck_secs() -> u64 {
    15
}

fn default_model_timeout_secs() -> u64 {
    // 600s default: qwen3-vl:4b's <thinking> phase + multi-turn tool calls
    // can exceed several minutes on CPU-only hardware. The previous 120s
    // value caused frequent "error sending request" timeouts whenever the
    // model_client and recall_agent both tried to talk to ollama at once.
    // Migration in `ensure_timeout_floor` bumps existing configs < 300s.
    600
}

fn default_text_model_timeout_secs() -> u64 {
    // 600s default: matches default_model_timeout_secs so reasoning models
    // used for consolidation/compaction get the same headroom.
    600
}

/// Minimum reasonable timeout for the migration in [`Config::load`].
/// Older configs persisted 120s / 30s before the qwen3-vl thinking-mode
/// timeout fix; bump them up to the new default if they're below this floor.
const TIMEOUT_MIGRATION_FLOOR_SECS: u64 = 300;

impl Default for Config {
    fn default() -> Self {
        Config {
            ollama_url: "http://127.0.0.1:11434".to_string(),
            model_name: "qwen3-vl:4b".to_string(),
            poll_interval_secs: 3,
            window_change_detection: true,
            same_window_recheck_secs: 15,
            execute_auto: true,
            request_use_native_dialog: false,
            execute_delay_secs: 1,
            model_timeout_secs: default_model_timeout_secs(),
            text_model_timeout_secs: default_text_model_timeout_secs(),
            shadow_mode_enabled: false,
            memory_flywheel_enabled: true,
            memory_maintenance_mode: "local".to_string(),
            consolidation_model_name: None,
            curator_model_name: None,
            screenpipe_enabled: true,
            screenpipe_base_url: "http://localhost:3030".to_string(),
            screenpipe_content_type: "all".to_string(),
            screenpipe_import_limit: 20,
            last_check_at: None,                  // 新增
            update_channel: "stable".to_string(), // 新增
            provider_type: default_provider_type(),
            cloud_endpoint: String::new(),
            cloud_api_key: String::new(),
            cloud_model: String::new(),
            curator_nightly_hour: None,
            providers: HashMap::new(),
            model_routes: HashMap::new(),
            agent_routes: AgentRoutesConfig::default(),
            ocr: OcrConfig::default(),
        }
    }
}

impl Config {
    /// Returns the configuration directory path
    fn config_dir() -> Result<PathBuf, String> {
        let base = dirs::data_local_dir()
            .ok_or_else(|| "Could not find local data directory".to_string())?;
        Ok(base.join("cozmio"))
    }

    /// Returns the full configuration file path
    pub fn config_path() -> Result<PathBuf, String> {
        Ok(Self::config_dir()?.join("config.json"))
    }

    /// Load config from a specific path (for testing)
    pub fn load_from_path(path: &Path) -> Result<Self, String> {
        if !path.exists() {
            return Ok(Config::default());
        }
        let content =
            fs::read_to_string(path).map_err(|e| format!("Failed to read config file: {}", e))?;
        serde_json::from_str(&content).map_err(|e| format!("Failed to parse config file: {}", e))
    }

    /// Save config to a specific path (for testing)
    pub fn save_to_path(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            if !dir.exists() {
                fs::create_dir_all(dir)
                    .map_err(|e| format!("Failed to create config directory: {}", e))?;
            }
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Failed to serialize config: {}", e))?;
        fs::write(path, json).map_err(|e| format!("Failed to write config file: {}", e))
    }

    /// Load configuration from file
    /// Returns Default config if file doesn't exist or is invalid
    pub fn load() -> Result<Self, String> {
        let path = Self::config_path()?;

        if !path.exists() {
            return Ok(Config::default());
        }

        let content =
            fs::read_to_string(&path).map_err(|e| format!("Failed to read config file: {}", e))?;

        let mut config: Config = serde_json::from_str(&content)
            .map_err(|e| format!("Failed to parse config file: {}", e))?;

        // Migration: pre-thinking-mode configs persisted very tight timeouts
        // (120s / 30s) which now cause "error sending request" failures when
        // qwen3-vl-style models hold the connection open through their long
        // <thinking> phase. Bump anything below the migration floor up to the
        // current default. We only ever raise — if a user has manually set a
        // higher value (e.g. 900s) we respect it.
        if config.ensure_timeout_floor() {
            // Persist back so subsequent loads see the migrated values and so
            // ~/.cozmio/config.json reflects the actual runtime config. We
            // tolerate write failures (read-only fs, permission issues): the
            // in-memory copy is already migrated and will be retried next time.
            if let Err(e) = config.save() {
                log::warn!(
                    "[CONFIG] failed to persist timeout migration to disk (continuing with in-memory bump): {}",
                    e
                );
            } else {
                log::info!(
                    "[CONFIG] migrated low timeouts to defaults: model_timeout_secs={}, text_model_timeout_secs={}",
                    config.model_timeout_secs,
                    config.text_model_timeout_secs
                );
            }
        }

        Ok(config)
    }

    /// Raise any model timeout below [`TIMEOUT_MIGRATION_FLOOR_SECS`] up to
    /// the current default. Returns `true` when at least one field was
    /// modified, so callers can decide whether to persist.
    fn ensure_timeout_floor(&mut self) -> bool {
        let mut changed = false;
        if self.model_timeout_secs < TIMEOUT_MIGRATION_FLOOR_SECS {
            self.model_timeout_secs = default_model_timeout_secs();
            changed = true;
        }
        if self.text_model_timeout_secs < TIMEOUT_MIGRATION_FLOOR_SECS {
            self.text_model_timeout_secs = default_text_model_timeout_secs();
            changed = true;
        }
        changed
    }

    /// Save configuration to file
    pub fn save(&self) -> Result<(), String> {
        let dir = Self::config_dir()?;
        let path = Self::config_path()?;

        // Create directory if it doesn't exist
        if !dir.exists() {
            fs::create_dir_all(&dir)
                .map_err(|e| format!("Failed to create config directory: {}", e))?;
        }

        let content = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Failed to serialize config: {}", e))?;

        fs::write(&path, content).map_err(|e| format!("Failed to write config file: {}", e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    #[test]
    fn test_default_config() {
        let config = Config::default();

        assert_eq!(config.ollama_url, "http://127.0.0.1:11434");
        assert_eq!(config.model_name, "qwen3-vl:4b");
        assert_eq!(config.poll_interval_secs, 3);
        assert!(config.window_change_detection);
        assert_eq!(config.same_window_recheck_secs, 15);
        assert!(config.execute_auto);
        assert!(!config.request_use_native_dialog);
        assert_eq!(config.execute_delay_secs, 1);
        assert_eq!(config.model_timeout_secs, 600);
        assert_eq!(config.text_model_timeout_secs, 600);
        assert!(!config.shadow_mode_enabled);
        assert!(config.memory_flywheel_enabled);
        assert!(config.screenpipe_enabled);
        assert_eq!(config.screenpipe_base_url, "http://localhost:3030");
        assert_eq!(config.screenpipe_content_type, "all");
        assert_eq!(config.screenpipe_import_limit, 20);
        assert!(config.last_check_at.is_none());
        assert_eq!(config.update_channel, "stable");
    }

    #[test]
    fn test_config_serialization() {
        let config = Config::default();
        let json = serde_json::to_string(&config).unwrap();
        let parsed: Config = serde_json::from_str(&json).unwrap();

        assert_eq!(parsed.ollama_url, config.ollama_url);
        assert_eq!(parsed.model_name, config.model_name);
        assert_eq!(parsed.poll_interval_secs, config.poll_interval_secs);
    }

    #[test]
    fn test_config_path_creation() {
        // Test that config_dir returns a valid path
        let dir = Config::config_dir();
        assert!(dir.is_ok());
        let path = dir.unwrap();
        assert_eq!(path.file_name().unwrap(), "cozmio");
    }

    #[test]
    fn test_load_and_save() {
        // Use a temp directory to avoid polluting production config
        let temp_dir = env::temp_dir().join("cozmio_test_config");
        let test_path = temp_dir.join("config.json");

        let config = Config {
            ollama_url: "http://test:11434".to_string(),
            model_name: "test_model".to_string(),
            poll_interval_secs: 10,
            window_change_detection: false,
            same_window_recheck_secs: 22,
            execute_auto: false,
            request_use_native_dialog: false,
            execute_delay_secs: 5,
            model_timeout_secs: 12,
            text_model_timeout_secs: 9,
            shadow_mode_enabled: true,
            memory_flywheel_enabled: true,
            memory_maintenance_mode: "local".to_string(),
            consolidation_model_name: None,
            curator_model_name: None,
            screenpipe_enabled: true,
            screenpipe_base_url: "http://localhost:3030".to_string(),
            screenpipe_content_type: "all".to_string(),
            screenpipe_import_limit: 20,
            last_check_at: Some("2024-01-01T00:00:00Z".to_string()),
            update_channel: "beta".to_string(),
            provider_type: "ollama".to_string(),
            cloud_endpoint: String::new(),
            cloud_api_key: String::new(),
            cloud_model: String::new(),
            curator_nightly_hour: None,
            providers: HashMap::new(),
            model_routes: HashMap::new(),
            agent_routes: AgentRoutesConfig::default(),
            ocr: OcrConfig::default(),
        };

        // Save to temp path
        let save_result = config.save_to_path(&test_path);
        assert!(
            save_result.is_ok(),
            "Save should succeed, got: {:?}",
            save_result.err()
        );

        // Load from temp path
        let loaded = Config::load_from_path(&test_path);
        assert!(
            loaded.is_ok(),
            "Load should succeed, got: {:?}",
            loaded.err()
        );

        let loaded = loaded.unwrap();
        assert_eq!(loaded.ollama_url, "http://test:11434");
        assert_eq!(loaded.model_name, "test_model");
        assert_eq!(loaded.poll_interval_secs, 10);
        assert!(!loaded.window_change_detection);
        assert_eq!(loaded.same_window_recheck_secs, 22);
        assert!(!loaded.execute_auto);
        assert!(!loaded.request_use_native_dialog);
        assert_eq!(loaded.execute_delay_secs, 5);
        assert_eq!(loaded.model_timeout_secs, 12);
        assert_eq!(loaded.text_model_timeout_secs, 9);
        assert!(loaded.shadow_mode_enabled);
        assert_eq!(
            loaded.last_check_at,
            Some("2024-01-01T00:00:00Z".to_string())
        );
        assert_eq!(loaded.update_channel, "beta");

        // Clean up temp directory
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn ensure_timeout_floor_raises_low_values_to_default() {
        let mut config = Config {
            model_timeout_secs: 120,
            text_model_timeout_secs: 30,
            ..Config::default()
        };

        let changed = config.ensure_timeout_floor();
        assert!(changed, "must report a change when raising values");
        assert_eq!(config.model_timeout_secs, default_model_timeout_secs());
        assert_eq!(
            config.text_model_timeout_secs,
            default_text_model_timeout_secs()
        );
    }

    #[test]
    fn ensure_timeout_floor_preserves_user_high_values() {
        let mut config = Config {
            model_timeout_secs: 900,
            text_model_timeout_secs: 800,
            ..Config::default()
        };

        let changed = config.ensure_timeout_floor();
        assert!(!changed, "must not change values already above floor");
        assert_eq!(config.model_timeout_secs, 900);
        assert_eq!(config.text_model_timeout_secs, 800);
    }

    #[test]
    fn config_loads_old_format_without_new_fields() {
        // Simulates a user config.json that predates the unified routing
        // fields. serde(default) must produce empty providers/routes.
        let json = r#"{
            "ollama_url": "http://localhost:11434",
            "model_name": "qwen3-vl:4b",
            "poll_interval_secs": 3,
            "window_change_detection": true,
            "execute_auto": true,
            "request_use_native_dialog": false,
            "execute_delay_secs": 1,
            "provider_type": "ollama"
        }"#;
        let config: Config = serde_json::from_str(json).unwrap();
        assert!(config.providers.is_empty());
        assert!(config.model_routes.is_empty());
        assert!(config.agent_routes.routes.is_empty());
        assert!(config.agent_routes.default_route.is_none());
        // Old fields still work
        assert_eq!(config.provider_type, "ollama");
        assert_eq!(config.ollama_url, "http://localhost:11434");
    }

    #[test]
    fn config_round_trip_with_new_fields() {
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
        config.agent_routes.default_route = Some("default_fast".to_string());

        let json = serde_json::to_string(&config).unwrap();
        let parsed: Config = serde_json::from_str(&json).unwrap();

        assert_eq!(parsed.providers.len(), 1);
        assert_eq!(
            parsed.providers.get("local_ollama").unwrap().provider_type,
            "ollama"
        );
        assert_eq!(parsed.model_routes.len(), 1);
        assert_eq!(
            parsed.model_routes.get("default_fast").unwrap().model,
            "gemini-3-flash-preview"
        );
        assert_eq!(
            parsed.agent_routes.routes.get("recall_agent").unwrap(),
            "local_vision"
        );
        assert_eq!(
            parsed.agent_routes.default_route.as_deref(),
            Some("default_fast")
        );
    }

    #[test]
    fn ensure_timeout_floor_only_raises_one_field_when_only_one_is_low() {
        let mut config = Config {
            model_timeout_secs: 900,
            text_model_timeout_secs: 30,
            ..Config::default()
        };

        let changed = config.ensure_timeout_floor();
        assert!(changed);
        assert_eq!(config.model_timeout_secs, 900, "high value preserved");
        assert_eq!(
            config.text_model_timeout_secs,
            default_text_model_timeout_secs(),
            "low value raised to default"
        );
    }
}
