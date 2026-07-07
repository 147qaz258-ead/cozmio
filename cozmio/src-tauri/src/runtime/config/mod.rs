//! Root runtime configuration (`cozmio.json`).

pub mod defaults;
pub mod facade;
pub mod load;
pub mod migrate;
pub mod schema;

pub use facade::{ensure_root_config, load_effective_config, load_root_config, save_root_config};
pub use load::{config_file_path, data_root_dir, load, load_from_path, save, save_to_path};
pub use migrate::{migrate_default_paths, migrate_from_legacy_config};
pub use schema::*;

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    #[test]
    fn default_config_has_all_sections() {
        let config = CozmioConfig::default();
        assert_eq!(config.schema_version, 1);
        assert!(!config.roots.data_root.is_empty());
        assert!(config.models.providers.contains_key("local_ollama"));
        assert!(config.models.routes.contains_key("local_vision"));
        assert_eq!(config.models.default_route.as_deref(), Some("local_vision"));
        assert_eq!(
            config.agents.routes.get("recall_agent").map(String::as_str),
            Some("local_vision")
        );
        assert!(config.screen.enabled);
        assert!(config.desktop_pet.enabled);
        assert_eq!(config.desktop_pet.preset, "cozmio_pixel_bot");
        assert!(config.memory.flywheel_enabled);
    }

    #[test]
    fn partial_json_fills_defaults() {
        let json = r#"{"schema_version": 1, "roots": {"screen": "custom/screen"}}"#;
        let config: CozmioConfig = serde_json::from_str(json).unwrap();
        assert_eq!(config.schema_version, 1);
        assert_eq!(config.roots.screen, "custom/screen");
        assert_eq!(config.screen.poll_interval_secs, 3);
        assert!(config.desktop_pet.launch_on_startup);
    }

    #[test]
    fn round_trip_serialization() {
        let config = CozmioConfig::default();
        let json = serde_json::to_string(&config).unwrap();
        let parsed: CozmioConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(config, parsed);
    }

    #[test]
    fn load_from_missing_path_returns_default() {
        let temp_dir = env::temp_dir().join("cozmio_test_runtime_config_missing");
        let path = temp_dir.join("cozmio.json");
        let _ = std::fs::remove_file(&path);
        let config = load_from_path(&path).unwrap();
        assert_eq!(config, CozmioConfig::default());
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn load_partial_maps_forces_core_agents_to_default_route() {
        let temp_dir = env::temp_dir().join("cozmio_test_runtime_config_core_agent_defaults");
        let path = temp_dir.join("cozmio.json");
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();
        std::fs::write(
            &path,
            r#"{
                "schema_version": 1,
                "models": {
                    "providers": {
                        "local_ollama": {
                            "provider_type": "ollama",
                            "endpoint": "http://127.0.0.1:11434",
                            "api_key_env": null
                        }
                    },
                    "routes": {
                        "memory_curator_local_fast": {
                            "provider": "local_ollama",
                            "model": "qwen2.5:0.5b",
                            "timeout_secs": 120
                        }
                    },
                    "default_route": null
                },
                "agents": {
                    "routes": {
                        "memory_curator": "memory_curator_local_fast"
                    },
                    "default_route": null
                }
            }"#,
        )
        .unwrap();

        let loaded = load_from_path(&path).unwrap();
        assert!(loaded.models.routes.contains_key("local_vision"));
        assert_eq!(loaded.models.default_route.as_deref(), Some("local_vision"));
        assert_eq!(
            loaded.agents.routes.get("recall_agent").map(String::as_str),
            Some("local_vision")
        );
        assert_eq!(
            loaded
                .agents
                .routes
                .get("memory_curator")
                .map(String::as_str),
            Some("local_vision")
        );
        assert_eq!(loaded.agents.default_route.as_deref(), Some("local_vision"));
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn stale_single_curator_route_is_not_used_by_core_agents() {
        let temp_dir = env::temp_dir().join("cozmio_test_runtime_config_single_curator_route");
        let path = temp_dir.join("cozmio.json");
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();
        std::fs::write(
            &path,
            r#"{
                "schema_version": 1,
                "models": {
                    "providers": {
                        "local_ollama": {
                            "provider_type": "ollama",
                            "endpoint": "http://127.0.0.1:11434",
                            "api_key_env": null
                        }
                    },
                    "routes": {
                        "memory_curator_local_fast": {
                            "provider": "local_ollama",
                            "model": "qwen2.5:0.5b",
                            "timeout_secs": 120
                        }
                    },
                    "default_route": null
                },
                "agents": {
                    "routes": {
                        "memory_curator": "memory_curator_local_fast"
                    },
                    "default_route": null
                }
            }"#,
        )
        .unwrap();

        let loaded = load_from_path(&path).unwrap();
        assert_eq!(loaded.models.default_route.as_deref(), Some("local_vision"));
        assert_eq!(
            loaded.agents.routes.get("recall_agent").map(String::as_str),
            Some("local_vision")
        );
        assert_eq!(
            loaded
                .agents
                .routes
                .get("memory_curator")
                .map(String::as_str),
            Some("local_vision")
        );
        assert_eq!(loaded.agents.default_route.as_deref(), Some("local_vision"));
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn stale_curator_route_does_not_override_selected_core_model() {
        let temp_dir = env::temp_dir().join("cozmio_test_runtime_config_no_curator_fallback");
        let path = temp_dir.join("cozmio.json");
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();
        std::fs::write(
            &path,
            r#"{
                "schema_version": 1,
                "models": {
                    "providers": {
                        "local_ollama": {
                            "provider_type": "ollama",
                            "endpoint": "http://127.0.0.1:11434",
                            "api_key_env": null
                        }
                    },
                    "routes": {
                        "memory_curator_local_fast": {
                            "provider": "local_ollama",
                            "model": "qwen2.5:0.5b",
                            "timeout_secs": 120
                        },
                        "secondary_local": {
                            "provider": "local_ollama",
                            "model": "qwen3-vl:4b",
                            "timeout_secs": 600
                        }
                    },
                    "default_route": null
                },
                "agents": {
                    "routes": {
                        "memory_curator": "memory_curator_local_fast"
                    },
                    "default_route": null
                }
            }"#,
        )
        .unwrap();

        let loaded = load_from_path(&path).unwrap();
        assert_eq!(loaded.models.default_route.as_deref(), Some("local_vision"));
        assert_eq!(
            loaded.agents.routes.get("recall_agent").map(String::as_str),
            Some("local_vision")
        );
        assert_eq!(
            loaded
                .agents
                .routes
                .get("memory_curator")
                .map(String::as_str),
            Some("local_vision")
        );
        assert_eq!(loaded.agents.default_route.as_deref(), Some("local_vision"));
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn save_and_load_round_trip() {
        let temp_dir = env::temp_dir().join("cozmio_test_runtime_config_roundtrip");
        let path = temp_dir.join("cozmio.json");
        let mut config = CozmioConfig::default();
        config.screen.enabled = false;
        config.ocr.backend_id = "paddle".to_string();
        save_to_path(&config, &path).unwrap();
        let loaded = load_from_path(&path).unwrap();
        assert_eq!(loaded.screen.enabled, false);
        assert_eq!(loaded.ocr.backend_id, "paddle");
        assert_eq!(loaded, config);
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn config_file_path_points_to_cozmio_json() {
        let path = config_file_path().unwrap();
        assert_eq!(path.file_name().unwrap(), "cozmio.json");
    }

    #[test]
    fn tools_token_ref_is_not_a_secret() {
        let config = CozmioConfig::default();
        assert!(
            config.tools.agent_query_token_ref.starts_with("env:")
                || config.tools.agent_query_token_ref.starts_with("file:")
        );
    }

    #[test]
    fn root_config_preserves_unknown_top_level_sections() {
        let json = r#"{
            "schema_version": 1,
            "screen": {"poll_interval_secs": 9},
            "future_section": {"keep": "yes"}
        }"#;
        let config: CozmioConfig = serde_json::from_str(json).unwrap();
        assert_eq!(config.screen.poll_interval_secs, 9);
        assert_eq!(
            config
                .extra
                .get("future_section")
                .and_then(|section| section.get("keep"))
                .and_then(|value| value.as_str()),
            Some("yes")
        );
        let serialized = serde_json::to_value(&config).unwrap();
        assert_eq!(serialized["future_section"]["keep"], "yes");
    }

    #[test]
    fn save_and_load_preserves_unknown_top_level_and_nested_sections() {
        let temp_dir = env::temp_dir().join("cozmio_test_runtime_config_future_fields");
        let path = temp_dir.join("cozmio.json");
        let _ = std::fs::remove_dir_all(&temp_dir);
        let _ = std::fs::create_dir_all(&temp_dir);
        let json = r#"{
            "schema_version": 1,
            "models": {
                "providers": {
                    "local_ollama": {
                        "provider_type": "ollama",
                        "endpoint": "http://127.0.0.1:11434",
                        "api_key_env": null
                    }
                },
                "routes": {
                    "local_vision": {
                        "provider": "local_ollama",
                        "model": "qwen3-vl:4b",
                        "timeout_secs": 600
                    }
                },
                "default_route": "local_vision",
                "future_nested": {
                    "preserve": true
                }
            },
            "future_top": {
                "keep": "yes"
            }
        }"#;
        let config: CozmioConfig = serde_json::from_str(json).unwrap();
        save_to_path(&config, &path).unwrap();

        let serialized: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(serialized["future_top"]["keep"], "yes");
        assert_eq!(serialized["models"]["future_nested"]["preserve"], true);

        let loaded = load_from_path(&path).unwrap();
        let reserialized = serde_json::to_value(&loaded).unwrap();
        assert_eq!(reserialized["future_top"]["keep"], "yes");
        assert_eq!(reserialized["models"]["future_nested"]["preserve"], true);
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn legacy_bridge_uses_default_route_provider_type() {
        let mut config = CozmioConfig::default();
        config.models.providers.insert(
            "local_ollama".to_string(),
            crate::config::ProviderConfig {
                provider_type: "ollama".to_string(),
                endpoint: "http://localhost:11434".to_string(),
                api_key_env: None,
            },
        );
        config.models.providers.insert(
            "cloud".to_string(),
            crate::config::ProviderConfig {
                provider_type: "openai_compatible".to_string(),
                endpoint: "https://api.example.test".to_string(),
                api_key_env: Some("COZMIO_CLOUD_API_KEY".to_string()),
            },
        );
        config.models.routes.insert(
            "local_vision".to_string(),
            crate::config::ModelRouteConfig {
                provider: "local_ollama".to_string(),
                model: "local-model".to_string(),
                timeout_secs: 600,
            },
        );
        config.models.routes.insert(
            "cloud_default".to_string(),
            crate::config::ModelRouteConfig {
                provider: "cloud".to_string(),
                model: "cloud-model".to_string(),
                timeout_secs: 600,
            },
        );
        config.models.default_route = Some("local_vision".to_string());

        let legacy = EffectiveConfig { root: config }.to_legacy_config();
        assert_eq!(legacy.provider_type, "ollama");
        assert_eq!(legacy.cloud_endpoint, "https://api.example.test");
    }
}
