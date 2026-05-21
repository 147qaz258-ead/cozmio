use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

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
    120
}

fn default_text_model_timeout_secs() -> u64 {
    30
}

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
            model_timeout_secs: 120,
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
            last_check_at: None,                  // 新增
            update_channel: "stable".to_string(), // 新增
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
    fn config_path() -> Result<PathBuf, String> {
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

        serde_json::from_str(&content).map_err(|e| format!("Failed to parse config file: {}", e))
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
        assert_eq!(config.model_timeout_secs, 120);
        assert_eq!(config.text_model_timeout_secs, 30);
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
}
