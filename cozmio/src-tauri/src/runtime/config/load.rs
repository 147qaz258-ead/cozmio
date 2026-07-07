//! Loading and saving cozmio.json.

use super::schema::CozmioConfig;
use std::fs;
use std::path::{Path, PathBuf};

pub fn data_root_dir() -> Result<PathBuf, String> {
    let base =
        dirs::data_local_dir().ok_or_else(|| "Could not find local data directory".to_string())?;
    Ok(base.join("cozmio"))
}

pub fn config_file_path() -> Result<PathBuf, String> {
    Ok(data_root_dir()?.join("cozmio.json"))
}

pub fn load_from_path(path: &Path) -> Result<CozmioConfig, String> {
    if !path.exists() {
        return Ok(CozmioConfig::default());
    }
    let content =
        fs::read_to_string(path).map_err(|e| format!("Failed to read cozmio.json: {}", e))?;
    let mut config: CozmioConfig = serde_json::from_str(&content)
        .map_err(|e| format!("Failed to parse cozmio.json: {}", e))?;
    config.normalize_core_defaults();
    Ok(config)
}

pub fn save_to_path(config: &CozmioConfig, path: &Path) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        if !dir.exists() {
            fs::create_dir_all(dir)
                .map_err(|e| format!("Failed to create config directory: {}", e))?;
        }
    }
    let mut normalized = config.clone();
    normalized.normalize_core_defaults();
    let json = serde_json::to_string_pretty(&normalized)
        .map_err(|e| format!("Failed to serialize cozmio.json: {}", e))?;
    fs::write(path, json).map_err(|e| format!("Failed to write cozmio.json: {}", e))
}

pub fn load() -> Result<CozmioConfig, String> {
    let path = config_file_path()?;
    load_from_path(&path)
}

pub fn save(config: &CozmioConfig) -> Result<(), String> {
    let path = config_file_path()?;
    save_to_path(config, &path)
}
