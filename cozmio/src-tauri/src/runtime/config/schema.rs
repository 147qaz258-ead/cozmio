//! Root runtime config schema for cozmio.json.

use super::defaults;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CozmioConfig {
    #[serde(default = "defaults::default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub roots: RootsConfig,
    #[serde(default)]
    pub models: ModelsConfig,
    #[serde(default)]
    pub agents: crate::config::AgentRoutesConfig,
    #[serde(default)]
    pub screen: ScreenConfig,
    #[serde(default)]
    pub desktop_pet: DesktopPetConfig,
    #[serde(default)]
    pub ocr: OcrConfig,
    #[serde(default)]
    pub world: WorldConfig,
    #[serde(default)]
    pub memory: MemoryConfig,
    #[serde(default)]
    pub sessions: SessionsConfig,
    #[serde(default)]
    pub retention: RetentionConfig,
    #[serde(default)]
    pub skill_evolution: SkillEvolutionConfig,
    #[serde(default)]
    pub logging: LoggingConfig,
    #[serde(default)]
    pub tools: ToolsConfig,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for CozmioConfig {
    fn default() -> Self {
        Self {
            schema_version: defaults::default_schema_version(),
            roots: RootsConfig::default(),
            models: ModelsConfig::default(),
            agents: default_core_agent_routes_config(),
            screen: ScreenConfig::default(),
            desktop_pet: DesktopPetConfig::default(),
            ocr: OcrConfig::default(),
            world: WorldConfig::default(),
            memory: MemoryConfig::default(),
            sessions: SessionsConfig::default(),
            retention: RetentionConfig::default(),
            skill_evolution: SkillEvolutionConfig::default(),
            logging: LoggingConfig::default(),
            tools: ToolsConfig::default(),
            extra: Map::new(),
        }
    }
}

impl CozmioConfig {
    /// Fill schema defaults that live inside maps.
    ///
    /// Serde can fill a missing `models` or `agents` section, but if an older
    /// config file has a partial map, the missing core entries need an explicit
    /// merge step. Core runtime agents intentionally follow the selected default
    /// model route; stale per-agent bindings must not silently pick another
    /// local model.
    pub fn normalize_core_defaults(&mut self) {
        let default_models = ModelsConfig::default();
        for (key, provider) in default_models.providers {
            self.models.providers.entry(key).or_insert(provider);
        }
        for (key, route) in default_models.routes {
            self.models.routes.entry(key).or_insert(route);
        }

        if !self
            .models
            .default_route
            .as_ref()
            .is_some_and(|route_key| self.models.routes.contains_key(route_key))
        {
            self.models.default_route = Some("local_vision".to_string());
        }

        let active_route = self
            .models
            .default_route
            .clone()
            .unwrap_or_else(|| "local_vision".to_string());
        for agent in CORE_MODEL_AGENTS {
            self.agents
                .routes
                .insert((*agent).to_string(), active_route.clone());
        }
        self.agents.default_route = Some(active_route);
    }
}

const CORE_MODEL_AGENTS: &[&str] = &[
    "recall_agent",
    "memory_curator",
    "main_loop",
    "chat_with_memory",
];

fn default_core_agent_routes_config() -> crate::config::AgentRoutesConfig {
    let mut routes = HashMap::new();
    routes.insert("recall_agent".to_string(), "local_vision".to_string());
    routes.insert("memory_curator".to_string(), "local_vision".to_string());
    routes.insert("main_loop".to_string(), "local_vision".to_string());
    routes.insert("chat_with_memory".to_string(), "local_vision".to_string());
    crate::config::AgentRoutesConfig {
        routes,
        default_route: Some("local_vision".to_string()),
        teams: HashMap::new(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RootsConfig {
    #[serde(default = "defaults::default_data_root")]
    pub data_root: String,
    #[serde(default = "defaults::default_screen_root")]
    pub screen: String,
    #[serde(default = "defaults::default_memory_root")]
    pub memory: String,
    #[serde(default = "defaults::default_world_root")]
    pub world: String,
    #[serde(default = "defaults::default_sessions_root")]
    pub sessions: String,
    #[serde(default = "defaults::default_archive_root")]
    pub archive: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for RootsConfig {
    fn default() -> Self {
        Self {
            data_root: defaults::default_data_root(),
            screen: defaults::default_screen_root(),
            memory: defaults::default_memory_root(),
            world: defaults::default_world_root(),
            sessions: defaults::default_sessions_root(),
            archive: defaults::default_archive_root(),
            extra: Map::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ModelsConfig {
    #[serde(default)]
    pub providers: HashMap<String, crate::config::ProviderConfig>,
    #[serde(default)]
    pub routes: HashMap<String, crate::config::ModelRouteConfig>,
    #[serde(default)]
    pub default_route: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for ModelsConfig {
    fn default() -> Self {
        let mut providers = HashMap::new();
        providers.insert(
            "local_ollama".to_string(),
            crate::config::ProviderConfig {
                provider_type: "ollama".to_string(),
                endpoint: defaults::default_ollama_endpoint(),
                api_key_env: None,
            },
        );

        let mut routes = HashMap::new();
        routes.insert(
            "local_vision".to_string(),
            crate::config::ModelRouteConfig {
                provider: "local_ollama".to_string(),
                model: defaults::default_vision_model(),
                timeout_secs: defaults::default_route_timeout_secs(),
            },
        );
        routes.insert(
            "local_text".to_string(),
            crate::config::ModelRouteConfig {
                provider: "local_ollama".to_string(),
                model: defaults::default_vision_model(),
                timeout_secs: defaults::default_route_timeout_secs(),
            },
        );

        Self {
            providers,
            routes,
            default_route: Some("local_vision".to_string()),
            extra: Map::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ScreenConfig {
    #[serde(default = "defaults::default_true")]
    pub enabled: bool,
    #[serde(default = "defaults::default_screenpipe_base_url")]
    pub screenpipe_base_url: String,
    #[serde(default = "defaults::default_screenpipe_content_type")]
    pub screenpipe_content_type: String,
    #[serde(default = "defaults::default_screenpipe_import_limit")]
    pub import_limit: usize,
    #[serde(default = "defaults::default_poll_interval_secs")]
    pub poll_interval_secs: u64,
    #[serde(default = "defaults::default_same_window_recheck_secs")]
    pub same_window_recheck_secs: u64,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DesktopPetConfig {
    #[serde(default = "defaults::default_true")]
    pub enabled: bool,
    #[serde(default = "defaults::default_true")]
    pub launch_on_startup: bool,
    #[serde(default = "defaults::default_true")]
    pub always_on_top: bool,
    #[serde(default = "defaults::default_desktop_pet_preset")]
    pub preset: String,
    #[serde(default = "defaults::default_desktop_pet_scale")]
    pub scale: f64,
    #[serde(default = "defaults::default_desktop_pet_opacity")]
    pub opacity: f64,
    #[serde(default = "defaults::default_true")]
    pub dock_enabled: bool,
    #[serde(default = "defaults::default_desktop_pet_dock_threshold_px")]
    pub dock_threshold_px: u32,
    #[serde(default = "defaults::default_true")]
    pub bubble_enabled: bool,
    #[serde(default = "defaults::default_desktop_pet_bubble_duration_ms")]
    pub bubble_duration_ms: u64,
    #[serde(default)]
    pub position: Option<DesktopPetPositionConfig>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for DesktopPetConfig {
    fn default() -> Self {
        Self {
            enabled: defaults::default_true(),
            launch_on_startup: defaults::default_true(),
            always_on_top: defaults::default_true(),
            preset: defaults::default_desktop_pet_preset(),
            scale: defaults::default_desktop_pet_scale(),
            opacity: defaults::default_desktop_pet_opacity(),
            dock_enabled: defaults::default_true(),
            dock_threshold_px: defaults::default_desktop_pet_dock_threshold_px(),
            bubble_enabled: defaults::default_true(),
            bubble_duration_ms: defaults::default_desktop_pet_bubble_duration_ms(),
            position: None,
            extra: Map::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DesktopPetPositionConfig {
    pub x: i32,
    pub y: i32,
    #[serde(default)]
    pub dock: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for ScreenConfig {
    fn default() -> Self {
        Self {
            enabled: defaults::default_true(),
            screenpipe_base_url: defaults::default_screenpipe_base_url(),
            screenpipe_content_type: defaults::default_screenpipe_content_type(),
            import_limit: defaults::default_screenpipe_import_limit(),
            poll_interval_secs: defaults::default_poll_interval_secs(),
            same_window_recheck_secs: defaults::default_same_window_recheck_secs(),
            extra: Map::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OcrConfig {
    /// Backend identifier (e.g. "paddle_gpu", "paddle_cpu_safe", "uia_winocr").
    #[serde(default = "defaults::default_ocr_backend_id")]
    pub backend_id: String,

    /// Device selector: "auto" (try GPU, fall back to CPU), "gpu:0", "cpu".
    #[serde(default = "defaults::default_ocr_device")]
    pub device: String,

    /// Detection side length limit in pixels.
    #[serde(default = "defaults::default_ocr_det_limit_side_len")]
    pub det_limit_side_len: u32,

    /// Confidence floor for world-memory writes. OCR hits below this
    /// threshold are still stored (Bronze layer) but excluded from
    /// the Silver materialised views that feed Recall.
    #[serde(default = "defaults::default_ocr_confidence_floor")]
    pub confidence_floor_for_world: f64,

    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for OcrConfig {
    fn default() -> Self {
        Self {
            backend_id: defaults::default_ocr_backend_id(),
            device: defaults::default_ocr_device(),
            det_limit_side_len: defaults::default_ocr_det_limit_side_len(),
            confidence_floor_for_world: defaults::default_ocr_confidence_floor(),
            extra: Map::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WorldConfig {
    #[serde(default = "defaults::default_world_root")]
    pub root: String,
    #[serde(default = "defaults::default_world_current_file")]
    pub current_file: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for WorldConfig {
    fn default() -> Self {
        Self {
            root: defaults::default_world_root(),
            current_file: defaults::default_world_current_file(),
            extra: Map::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MemoryConfig {
    #[serde(default = "defaults::default_memory_root")]
    pub root: String,
    #[serde(default = "defaults::default_true")]
    pub flywheel_enabled: bool,
    #[serde(default = "defaults::default_memory_mode")]
    pub maintenance_mode: String,
    #[serde(default)]
    pub consolidation_model: Option<String>,
    #[serde(default)]
    pub curator_model: Option<String>,
    #[serde(default)]
    pub curator_nightly_hour: Option<u32>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for MemoryConfig {
    fn default() -> Self {
        Self {
            root: defaults::default_memory_root(),
            flywheel_enabled: defaults::default_true(),
            maintenance_mode: defaults::default_memory_mode(),
            consolidation_model: None,
            curator_model: None,
            curator_nightly_hour: None,
            extra: Map::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionsConfig {
    #[serde(default = "defaults::default_sessions_root")]
    pub root: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for SessionsConfig {
    fn default() -> Self {
        Self {
            root: defaults::default_sessions_root(),
            extra: Map::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RetentionConfig {
    #[serde(default = "defaults::default_retention_fact_stream_days")]
    pub fact_stream_days: u32,
    #[serde(default = "defaults::default_retention_temp_files_days")]
    pub temp_files_days: u32,
    #[serde(default = "defaults::default_retention_logs_days")]
    pub logs_days: u32,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for RetentionConfig {
    fn default() -> Self {
        Self {
            fact_stream_days: defaults::default_retention_fact_stream_days(),
            temp_files_days: defaults::default_retention_temp_files_days(),
            logs_days: defaults::default_retention_logs_days(),
            extra: Map::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SkillEvolutionConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "defaults::default_skill_evolution_mode")]
    pub mode: String,
    #[serde(default)]
    pub root: Option<String>,
    #[serde(default)]
    pub generator_route: Option<String>,
    #[serde(default)]
    pub lifecycle: SkillEvolutionLifecyclePolicyConfig,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for SkillEvolutionConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: defaults::default_skill_evolution_mode(),
            root: None,
            generator_route: None,
            lifecycle: SkillEvolutionLifecyclePolicyConfig::default(),
            extra: Map::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct SkillEvolutionLifecyclePolicyConfig {
    #[serde(default)]
    pub stale_after_days: Option<u32>,
    #[serde(default)]
    pub archive_after_days: Option<u32>,
    #[serde(default)]
    pub snapshot_retention_count: Option<u32>,
    #[serde(default)]
    pub review_after_error_count: Option<u32>,
    #[serde(default)]
    pub review_after_correction_count: Option<u32>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LoggingConfig {
    #[serde(default = "defaults::default_log_level")]
    pub level: String,
    #[serde(default = "defaults::default_true")]
    pub file_enabled: bool,
    #[serde(default = "defaults::default_log_file")]
    pub file: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for LoggingConfig {
    fn default() -> Self {
        Self {
            level: defaults::default_log_level(),
            file_enabled: defaults::default_true(),
            file: defaults::default_log_file(),
            extra: Map::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ToolsConfig {
    #[serde(default = "defaults::default_agent_query_endpoint")]
    pub agent_query_endpoint: String,
    #[serde(default = "defaults::default_agent_query_token_ref")]
    pub agent_query_token_ref: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for ToolsConfig {
    fn default() -> Self {
        Self {
            agent_query_endpoint: defaults::default_agent_query_endpoint(),
            agent_query_token_ref: defaults::default_agent_query_token_ref(),
            extra: Map::new(),
        }
    }
}

/// Runtime-facing normalized view of the root config.
///
/// `EffectiveConfig` wraps [`CozmioConfig`] and provides convenience
/// accessors that match what existing consumers expect. It is the bridge
/// between the canonical `cozmio.json` schema and legacy field paths
/// (e.g. `config.ocr.backend_id` instead of navigating the struct tree).
#[derive(Debug, Clone)]
pub struct EffectiveConfig {
    pub root: CozmioConfig,
}

impl EffectiveConfig {
    /// OCR backend identifier (e.g. "paddle_gpu", "tesseract").
    pub fn ocr_backend_id(&self) -> &str {
        &self.root.ocr.backend_id
    }

    /// OCR device selector (e.g. "auto", "gpu:0", "cpu").
    pub fn ocr_device(&self) -> &str {
        &self.root.ocr.device
    }

    /// Detection side length limit in pixels.
    pub fn ocr_det_limit_side_len(&self) -> u32 {
        self.root.ocr.det_limit_side_len
    }

    /// Confidence floor for world-memory writes.
    pub fn ocr_confidence_floor(&self) -> f64 {
        self.root.ocr.confidence_floor_for_world
    }

    /// Whether the screen pipeline is enabled.
    pub fn screen_enabled(&self) -> bool {
        self.root.screen.enabled
    }

    /// Screenpipe base URL.
    pub fn screenpipe_base_url(&self) -> &str {
        &self.root.screen.screenpipe_base_url
    }

    /// Whether the memory flywheel is enabled.
    pub fn memory_flywheel_enabled(&self) -> bool {
        self.root.memory.flywheel_enabled
    }

    /// Data root directory path.
    pub fn data_root(&self) -> &str {
        &self.root.roots.data_root
    }

    /// Retention window in days for active evidence surfaces.
    pub fn retention_fact_stream_days(&self) -> u32 {
        self.root.retention.fact_stream_days
    }

    /// Retention window in days for temporary files.
    pub fn retention_temp_files_days(&self) -> u32 {
        self.root.retention.temp_files_days
    }

    /// Retention window in days for logs.
    pub fn retention_logs_days(&self) -> u32 {
        self.root.retention.logs_days
    }

    /// Convert this effective config back to the legacy [`crate::config::Config`] type.
    ///
    /// This is a bridge for consumers that have not yet been migrated to use
    /// `EffectiveConfig` / `CozmioConfig` directly (e.g. `AgentModelRouter`,
    /// `RecallSession`, `ModelClient`).  The conversion reverses the mapping
    /// performed by [`super::migrate::map_legacy_to_new`].
    pub fn to_legacy_config(&self) -> crate::config::Config {
        use crate::config::{Config, OcrConfig as LegacyOcrConfig};

        let r = &self.root;

        // Resolve the primary model route to get model name and timeout.
        // Prefer the default route, then first explicit route, then legacy defaults.
        let (model_name, model_timeout_secs) = r
            .models
            .default_route
            .as_ref()
            .and_then(|dr| r.models.routes.get(dr))
            .map(|route| (route.model.clone(), route.timeout_secs))
            .or_else(|| {
                r.models
                    .routes
                    .values()
                    .next()
                    .map(|route| (route.model.clone(), route.timeout_secs))
            })
            .unwrap_or_else(|| ("qwen3-vl:4b".to_string(), 600));

        // Resolve ollama_url from the first provider of type "ollama".
        let ollama_url = r
            .models
            .providers
            .values()
            .find(|p| p.provider_type == "ollama")
            .map(|p| p.endpoint.clone())
            .unwrap_or_else(|| "http://127.0.0.1:11434".to_string());

        // Resolve provider_type from the default route instead of the mere
        // presence of a cloud provider. Settings may keep both providers while
        // selecting only one active route.
        let provider_type = r
            .models
            .default_route
            .as_ref()
            .and_then(|route_name| r.models.routes.get(route_name))
            .and_then(|route| r.models.providers.get(&route.provider))
            .map(|provider| provider.provider_type.clone())
            .unwrap_or_else(|| "ollama".to_string());

        // Resolve cloud fields from the first provider of type "openai_compatible".
        let (cloud_endpoint, cloud_api_key_env) = r
            .models
            .providers
            .values()
            .find(|p| p.provider_type == "openai_compatible")
            .map(|p| (p.endpoint.clone(), p.api_key_env.clone()))
            .unwrap_or_else(|| (String::new(), None));

        // Resolve API key from env var if specified.
        let cloud_api_key = cloud_api_key_env
            .as_ref()
            .and_then(|env_var| std::env::var(env_var).ok())
            .unwrap_or_default();

        // Resolve cloud model from a cloud route.
        let cloud_model = r
            .models
            .routes
            .values()
            .find(|route| {
                r.models
                    .providers
                    .get(&route.provider)
                    .map(|p| p.provider_type == "openai_compatible")
                    .unwrap_or(false)
            })
            .map(|route| route.model.clone())
            .unwrap_or_default();

        // Resolve text model timeout from a "local_text" route or fallback.
        let text_model_timeout_secs = r
            .models
            .routes
            .get("local_text")
            .map(|route| route.timeout_secs)
            .unwrap_or(model_timeout_secs);

        Config {
            ollama_url,
            model_name,
            poll_interval_secs: r.screen.poll_interval_secs,
            window_change_detection: true,
            same_window_recheck_secs: r.screen.same_window_recheck_secs,
            execute_auto: true,
            request_use_native_dialog: false,
            execute_delay_secs: 1,
            model_timeout_secs,
            text_model_timeout_secs,
            shadow_mode_enabled: false,
            memory_flywheel_enabled: r.memory.flywheel_enabled,
            memory_maintenance_mode: r.memory.maintenance_mode.clone(),
            consolidation_model_name: r.memory.consolidation_model.clone(),
            curator_model_name: r.memory.curator_model.clone(),
            screenpipe_enabled: r.screen.enabled,
            screenpipe_base_url: r.screen.screenpipe_base_url.clone(),
            screenpipe_content_type: r.screen.screenpipe_content_type.clone(),
            screenpipe_import_limit: r.screen.import_limit,
            last_check_at: None,
            update_channel: "stable".to_string(),
            provider_type,
            cloud_endpoint,
            cloud_api_key,
            cloud_model,
            curator_nightly_hour: r.memory.curator_nightly_hour,
            providers: r.models.providers.clone(),
            model_routes: r.models.routes.clone(),
            agent_routes: r.agents.clone(),
            ocr: LegacyOcrConfig {
                backend_id: r.ocr.backend_id.clone(),
                device: r.ocr.device.clone(),
                det_limit_side_len: r.ocr.det_limit_side_len,
                confidence_floor_for_world: r.ocr.confidence_floor_for_world,
            },
        }
    }
}
