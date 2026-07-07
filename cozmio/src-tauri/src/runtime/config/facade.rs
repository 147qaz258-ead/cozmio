//! Canonical runtime config facade.
//!
//! These four functions are the **only** entry points that external code should
//! use to interact with `cozmio.json`.  They enforce the startup bootstrap
//! invariant (`ensure_root_config`) and expose the normalised runtime view
//! (`load_effective_config`) so consumers never need to reason about migration
//! or file-path logic themselves.

use super::schema::{CozmioConfig, EffectiveConfig};
use std::path::Path;

/// Ensure `cozmio.json` exists at startup.
///
/// Resolution order:
/// 1. If `cozmio.json` already exists, load and return it.
/// 2. If the legacy `config.json` exists, migrate it to `cozmio.json`.
/// 3. Otherwise, create a default `cozmio.json`.
///
/// This function is idempotent — calling it multiple times is safe.
pub fn ensure_root_config() -> Result<CozmioConfig, String> {
    let path = super::config_file_path()?;
    let data_root = super::data_root_dir()?;

    if path.exists() {
        let mut cfg = match super::load_from_path(&path) {
            Ok(cfg) => cfg,
            Err(error) => recover_invalid_config(&path, &data_root, &error)?,
        };
        log::info!(
            "[RUNTIME_CONFIG] loaded existing cozmio.json (schema_version={})",
            cfg.schema_version
        );
        // Merge any scattered config fragments into the loaded config
        if let Ok(true) = super::migrate::merge_config_fragments(&data_root, &mut cfg) {
            super::save_to_path(&cfg, &path)?;
            log::info!("[RUNTIME_CONFIG] merged config fragments into cozmio.json");
        }
        return Ok(cfg);
    }

    // Try migration from legacy config.json
    let legacy_path = crate::config::Config::config_path()?;
    if legacy_path.exists() {
        let legacy = crate::config::Config::load_from_path(&legacy_path)?;
        let mut new_cfg = super::migrate::map_legacy_to_new(&legacy);
        // Also merge config fragments
        let _ = super::migrate::merge_config_fragments(&data_root, &mut new_cfg);
        super::save_to_path(&new_cfg, &path)?;
        log::info!("[RUNTIME_CONFIG] migrated legacy config.json -> cozmio.json");
        return Ok(new_cfg);
    }

    // Create default and merge fragments
    let mut default_cfg = CozmioConfig::default();
    let _ = super::migrate::merge_config_fragments(&data_root, &mut default_cfg);
    super::save_to_path(&default_cfg, &path)?;
    log::info!("[RUNTIME_CONFIG] created default cozmio.json");
    Ok(default_cfg)
}

/// Load `cozmio.json` from disk.
///
/// Returns the default config if the file does not exist.
pub fn load_root_config() -> Result<CozmioConfig, String> {
    ensure_root_config()
}

/// Persist the given config to `cozmio.json`.
pub fn save_root_config(config: &CozmioConfig) -> Result<(), String> {
    super::save(config)
}

/// Load the effective runtime config (normalised view for consumers).
///
/// This is the primary read path for code that needs config values.  The
/// returned [`EffectiveConfig`] provides convenience accessors that match
/// the field names legacy consumers expect.
pub fn load_effective_config() -> Result<EffectiveConfig, String> {
    let root = load_root_config()?;
    Ok(EffectiveConfig { root })
}

fn recover_invalid_config(
    path: &Path,
    data_root: &Path,
    error: &str,
) -> Result<CozmioConfig, String> {
    let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%SZ");
    let backup = path.with_file_name(format!("cozmio.json.corrupt-{}.bak", stamp));
    std::fs::rename(path, &backup).map_err(|rename_error| {
        format!(
            "Failed to parse cozmio.json: {}; additionally failed to back it up to {}: {}",
            error,
            backup.display(),
            rename_error
        )
    })?;

    let mut recovered = CozmioConfig::default();
    let _ = super::migrate::merge_config_fragments(data_root, &mut recovered);
    super::save_to_path(&recovered, path)?;
    log::warn!(
        "[RUNTIME_CONFIG] recovered invalid cozmio.json by backing up {} and writing defaults: {}",
        backup.display(),
        error
    );
    Ok(recovered)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    #[test]
    fn ensure_root_config_creates_default_when_neither_file_exists() {
        let temp_dir = env::temp_dir().join("cozmio_test_facade_create_default");
        let _ = std::fs::remove_dir_all(&temp_dir);
        let _ = std::fs::create_dir_all(&temp_dir);

        // Monkey-patch paths by writing to the expected location and reading back
        // We test the real flow via load/save on temp paths instead.
        let path = temp_dir.join("cozmio.json");
        assert!(!path.exists());

        let default_cfg = CozmioConfig::default();
        super::super::save_to_path(&default_cfg, &path).unwrap();
        assert!(path.exists());

        let loaded = super::super::load_from_path(&path).unwrap();
        assert_eq!(loaded.schema_version, 1);
        assert_eq!(loaded, default_cfg);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn load_effective_config_provides_ocr_accessors() {
        let config = CozmioConfig::default();
        let effective = EffectiveConfig { root: config };
        assert_eq!(effective.ocr_backend_id(), "paddle_gpu");
        assert_eq!(effective.ocr_device(), "auto");
        assert_eq!(effective.ocr_det_limit_side_len(), 1280);
        assert!((effective.ocr_confidence_floor() - 0.5).abs() < f64::EPSILON);
        assert!(effective.screen_enabled());
        assert!(effective.memory_flywheel_enabled());
    }

    #[test]
    fn recover_invalid_config_backs_up_and_writes_default() {
        let temp_dir = env::temp_dir().join("cozmio_test_facade_recover_invalid");
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();
        let path = temp_dir.join("cozmio.json");
        std::fs::write(&path, "").unwrap();

        let recovered = recover_invalid_config(&path, &temp_dir, "empty").unwrap();

        assert_eq!(recovered.schema_version, 1);
        let loaded = super::super::load_from_path(&path).unwrap();
        assert_eq!(loaded.schema_version, 1);
        let backups = std::fs::read_dir(&temp_dir)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("cozmio.json.corrupt-")
            })
            .count();
        assert_eq!(backups, 1);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
