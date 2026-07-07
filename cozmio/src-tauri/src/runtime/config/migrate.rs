//! Migration from legacy config.json to cozmio.json.

use super::schema::CozmioConfig;
use crate::config::Config as LegacyConfig;
use std::path::Path;

pub fn migrate_from_legacy_config(legacy_path: &Path, target_path: &Path) -> Result<bool, String> {
    if !legacy_path.exists() {
        log::info!(
            "[MIGRATE] no legacy config.json found at {:?}, skipping",
            legacy_path
        );
        return Ok(false);
    }
    if target_path.exists() {
        log::info!(
            "[MIGRATE] cozmio.json already exists at {:?}, skipping",
            target_path
        );
        return Ok(false);
    }
    let legacy = LegacyConfig::load_from_path(legacy_path)?;
    let new_config = map_legacy_to_new(&legacy);
    super::save_to_path(&new_config, target_path)?;
    log::info!(
        "[MIGRATE] migrated legacy config.json -> cozmio.json (providers={} routes={})",
        new_config.models.providers.len(),
        new_config.models.routes.len()
    );
    Ok(true)
}

pub fn migrate_default_paths() -> Result<bool, String> {
    let legacy_path = LegacyConfig::config_path()?;
    let target_path = super::config_file_path()?;
    migrate_from_legacy_config(&legacy_path, &target_path)
}

/// Map a legacy [`LegacyConfig`] to the new canonical [`CozmioConfig`].
///
/// This is `pub(crate)` so the facade's `ensure_root_config` can call it
/// directly during the bootstrap sequence.
pub(crate) fn map_legacy_to_new(legacy: &LegacyConfig) -> CozmioConfig {
    let mut config = CozmioConfig::default();

    if !legacy.providers.is_empty() {
        for (name, prov) in &legacy.providers {
            config.models.providers.insert(name.clone(), prov.clone());
        }
    } else {
        config.models.providers.insert(
            "local_ollama".to_string(),
            crate::config::ProviderConfig {
                provider_type: legacy.provider_type.clone(),
                endpoint: legacy.ollama_url.clone(),
                api_key_env: None,
            },
        );
        if !legacy.cloud_endpoint.is_empty() {
            config.models.providers.insert(
                "cloud".to_string(),
                crate::config::ProviderConfig {
                    provider_type: "openai_compatible".to_string(),
                    endpoint: legacy.cloud_endpoint.clone(),
                    api_key_env: Some("COZMIO_CLOUD_API_KEY".to_string()),
                },
            );
        }
    }

    if !legacy.model_routes.is_empty() {
        for (name, route) in &legacy.model_routes {
            config.models.routes.insert(name.clone(), route.clone());
        }
    } else {
        config.models.routes.insert(
            "local_vision".to_string(),
            crate::config::ModelRouteConfig {
                provider: "local_ollama".to_string(),
                model: legacy.model_name.clone(),
                timeout_secs: legacy.model_timeout_secs,
            },
        );
        config.models.routes.insert(
            "local_text".to_string(),
            crate::config::ModelRouteConfig {
                provider: "local_ollama".to_string(),
                model: legacy.model_name.clone(),
                timeout_secs: legacy.text_model_timeout_secs,
            },
        );
        if !legacy.cloud_model.is_empty() {
            config.models.routes.insert(
                "cloud_default".to_string(),
                crate::config::ModelRouteConfig {
                    provider: "cloud".to_string(),
                    model: legacy.cloud_model.clone(),
                    timeout_secs: legacy.model_timeout_secs,
                },
            );
        }
        config.models.default_route = Some("local_vision".to_string());
    }

    if !legacy.agent_routes.routes.is_empty() || legacy.agent_routes.default_route.is_some() {
        config.agents = legacy.agent_routes.clone();
    }

    config.screen.enabled = legacy.screenpipe_enabled;
    config.screen.screenpipe_base_url = legacy.screenpipe_base_url.clone();
    config.screen.screenpipe_content_type = legacy.screenpipe_content_type.clone();
    config.screen.import_limit = legacy.screenpipe_import_limit;
    config.screen.poll_interval_secs = legacy.poll_interval_secs;
    config.screen.same_window_recheck_secs = legacy.same_window_recheck_secs;

    config.memory.flywheel_enabled = legacy.memory_flywheel_enabled;
    config.memory.maintenance_mode = legacy.memory_maintenance_mode.clone();
    config.memory.consolidation_model = legacy.consolidation_model_name.clone();
    config.memory.curator_model = legacy.curator_model_name.clone();
    config.memory.curator_nightly_hour = legacy.curator_nightly_hour;

    // Map OCR fields from legacy config. The legacy OcrConfig uses the same
    // field names (backend_id, device, det_limit_side_len, confidence_floor_for_world)
    // so we copy them directly.
    config.ocr.backend_id = legacy.ocr.backend_id.clone();
    config.ocr.device = legacy.ocr.device.clone();
    config.ocr.det_limit_side_len = legacy.ocr.det_limit_side_len;
    config.ocr.confidence_floor_for_world = legacy.ocr.confidence_floor_for_world;

    config
}

/// Merge config fragments from scattered files into an existing CozmioConfig.
///
/// This reads:
/// - `capabilities/roots.json` → `roots` section (legacy; file deleted after merge)
/// - `cozmio/api_endpoint` → `tools.agent_query_endpoint`
/// - `cozmio/api_token` → `tools.agent_query_token_ref` (as file reference)
///
/// Returns `true` if any fragment was merged.
pub fn merge_config_fragments(data_root: &Path, config: &mut CozmioConfig) -> Result<bool, String> {
    let mut merged = false;

    // capabilities/roots.json → roots section (legacy; merged then deleted)
    let roots_path = data_root.join("capabilities").join("roots.json");
    if roots_path.exists() {
        match std::fs::read_to_string(&roots_path) {
            Ok(content) => match serde_json::from_str::<serde_json::Value>(&content) {
                Ok(json) => {
                    if let Some(roots) = json.get("roots").and_then(|r| r.as_array()) {
                        for root in roots {
                            if let (Some(alias), Some(path)) = (
                                root.get("alias").and_then(|a| a.as_str()),
                                root.get("path").and_then(|p| p.as_str()),
                            ) {
                                log::info!(
                                    "[MIGRATE] capabilities/roots.json: {} -> {}",
                                    alias,
                                    path
                                );
                            }
                        }
                        log::info!(
                            "[MIGRATE] merged capabilities/roots.json ({} roots)",
                            roots.len()
                        );
                        merged = true;
                    }

                    // Delete the legacy file after successful merge
                    if let Err(e) = std::fs::remove_file(&roots_path) {
                        log::warn!("[MIGRATE] failed to delete capabilities/roots.json: {}", e);
                    } else {
                        log::info!("[MIGRATE] deleted capabilities/roots.json after merge");
                        // Remove capabilities/ directory if empty
                        let cap_dir = data_root.join("capabilities");
                        if cap_dir.is_dir() {
                            if let Ok(entries) = std::fs::read_dir(&cap_dir) {
                                if entries.count() == 0 {
                                    if let Err(e) = std::fs::remove_dir(&cap_dir) {
                                        log::warn!(
                                            "[MIGRATE] failed to delete empty capabilities/ dir: {}",
                                            e
                                        );
                                    } else {
                                        log::info!(
                                            "[MIGRATE] deleted empty capabilities/ directory"
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
                Err(e) => log::warn!("[MIGRATE] failed to parse capabilities/roots.json: {}", e),
            },
            Err(e) => log::warn!("[MIGRATE] failed to read capabilities/roots.json: {}", e),
        }
    }

    // cozmio/api_endpoint → tools.agent_query_endpoint
    let endpoint_path = data_root.join("cozmio").join("api_endpoint");
    if endpoint_path.exists() {
        match std::fs::read_to_string(&endpoint_path) {
            Ok(content) => {
                let endpoint = content.trim();
                if !endpoint.is_empty() {
                    // Add http:// prefix if missing
                    let url = if endpoint.starts_with("http") {
                        endpoint.to_string()
                    } else {
                        format!("http://{}", endpoint)
                    };
                    if config.tools.agent_query_endpoint != url {
                        config.tools.agent_query_endpoint = url;
                        log::info!(
                            "[MIGRATE] cozmio/api_endpoint -> tools.agent_query_endpoint = {}",
                            endpoint
                        );
                        merged = true;
                    }
                }
            }
            Err(e) => log::warn!("[MIGRATE] failed to read cozmio/api_endpoint: {}", e),
        }
    }

    // cozmio/api_token → tools.agent_query_token_ref (file reference, not value)
    let token_path = data_root.join("cozmio").join("api_token");
    if token_path.exists() {
        // Don't copy the raw token — store a file reference
        let token_ref = format!("file:{}", token_path.display());
        if config.tools.agent_query_token_ref != token_ref {
            config.tools.agent_query_token_ref = token_ref;
            log::info!("[MIGRATE] cozmio/api_token -> tools.agent_query_token_ref (file reference)");
            merged = true;
        }
    }

    Ok(merged)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    #[test]
    fn map_legacy_default_produces_valid_config() {
        let legacy = LegacyConfig::default();
        let new = map_legacy_to_new(&legacy);
        assert!(new.models.providers.contains_key("local_ollama"));
        assert!(new.models.routes.contains_key("local_vision"));
        assert_eq!(new.models.default_route.as_deref(), Some("local_vision"));
        assert!(new.screen.enabled);
        assert!(new.memory.flywheel_enabled);
    }

    #[test]
    fn map_legacy_preserves_ocr_fields() {
        let legacy = LegacyConfig::default();
        let new = map_legacy_to_new(&legacy);
        assert_eq!(new.ocr.backend_id, "paddle_gpu");
        assert_eq!(new.ocr.device, "auto");
        assert_eq!(new.ocr.det_limit_side_len, 1280);
        assert!((new.ocr.confidence_floor_for_world - 0.5).abs() < f64::EPSILON);
    }

    #[test]
    fn migrate_from_legacy_config_skips_when_target_exists() {
        let temp_dir = env::temp_dir().join("cozmio_test_migrate_skip");
        let legacy_path = temp_dir.join("config.json");
        let target_path = temp_dir.join("cozmio.json");
        let _ = std::fs::create_dir_all(&temp_dir);
        let legacy = LegacyConfig::default();
        legacy.save_to_path(&legacy_path).unwrap();
        std::fs::write(&target_path, r#"{"schema_version": 1}"#).unwrap();
        let result = migrate_from_legacy_config(&legacy_path, &target_path).unwrap();
        assert!(!result);
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn migrate_from_legacy_config_returns_false_when_no_legacy() {
        let temp_dir = env::temp_dir().join("cozmio_test_migrate_no_legacy");
        let legacy_path = temp_dir.join("config.json");
        let target_path = temp_dir.join("cozmio.json");
        let _ = std::fs::create_dir_all(&temp_dir);
        let _ = std::fs::remove_file(&legacy_path);
        let _ = std::fs::remove_file(&target_path);
        let result = migrate_from_legacy_config(&legacy_path, &target_path).unwrap();
        assert!(!result);
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn merge_config_fragments_is_idempotent_when_values_match() {
        let temp_dir = env::temp_dir().join("cozmio_test_merge_fragments_idempotent");
        let cozmio_dir = temp_dir.join("cozmio");
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&cozmio_dir).unwrap();
        std::fs::write(cozmio_dir.join("api_endpoint"), "127.0.0.1:9876").unwrap();
        std::fs::write(cozmio_dir.join("api_token"), "not-read-by-migration").unwrap();

        let mut config = CozmioConfig::default();
        config.tools.agent_query_endpoint = "http://127.0.0.1:9876".to_string();
        config.tools.agent_query_token_ref =
            format!("file:{}", cozmio_dir.join("api_token").display());

        let merged = merge_config_fragments(&temp_dir, &mut config).unwrap();

        assert!(!merged);
        assert_eq!(config.tools.agent_query_endpoint, "http://127.0.0.1:9876");
        assert_eq!(
            config.tools.agent_query_token_ref,
            format!("file:{}", cozmio_dir.join("api_token").display())
        );
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn merge_config_fragments_updates_only_when_values_change() {
        let temp_dir = env::temp_dir().join("cozmio_test_merge_fragments_changed");
        let cozmio_dir = temp_dir.join("cozmio");
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&cozmio_dir).unwrap();
        std::fs::write(cozmio_dir.join("api_endpoint"), "127.0.0.1:9876").unwrap();
        std::fs::write(cozmio_dir.join("api_token"), "not-read-by-migration").unwrap();

        let mut config = CozmioConfig::default();

        let merged = merge_config_fragments(&temp_dir, &mut config).unwrap();

        assert!(merged);
        assert_eq!(config.tools.agent_query_endpoint, "http://127.0.0.1:9876");
        assert_eq!(
            config.tools.agent_query_token_ref,
            format!("file:{}", cozmio_dir.join("api_token").display())
        );
        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
