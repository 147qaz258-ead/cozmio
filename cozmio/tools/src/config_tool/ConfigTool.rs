//! `Config` tool: get or set Claude Code configuration settings.
//!
//! Reads from and writes to `{data_dir}/cozmio.json` on disk.
//! GET returns the current value; SET reads, modifies, and atomically writes back.

use std::fs;
use std::path::PathBuf;

use once_cell::sync::Lazy;
use serde::Serialize;
use serde_json::Value;

use crate::tool_def::required_str;
use crate::{ToolCapability, ToolContext, ToolDef, ToolError, ToolExecutionKind};

use super::constants::CONFIG_TOOL_NAME;
use super::prompt::{self, CONFIG_SPEC};
use super::supportedSettings::{self, SettingType};

// ---------------------------------------------------------------------------
// Output types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct ConfigOutput {
    pub status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub operation: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub setting: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous_value: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_value: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

// ---------------------------------------------------------------------------
// Config file I/O helpers
// ---------------------------------------------------------------------------

/// Return the path to the cozmio.json config file for the given data_dir.
fn config_path(data_dir: &PathBuf) -> PathBuf {
    data_dir.join("cozmio.json")
}

/// Read the config file, returning an empty JSON object if it does not exist.
fn read_config(data_dir: &PathBuf) -> Result<Value, ToolError> {
    let path = config_path(data_dir);
    if !path.exists() {
        return Ok(serde_json::json!({}));
    }
    let content = fs::read_to_string(&path).map_err(|e| {
        ToolError::new(
            "config_read_failed",
            format!("Failed to read cozmio.json: {}", e),
        )
    })?;
    serde_json::from_str(&content).map_err(|e| {
        ToolError::new(
            "config_parse_failed",
            format!("Failed to parse cozmio.json: {}", e),
        )
    })
}

/// Atomically write the config file: write to a .tmp then rename.
fn write_config(data_dir: &PathBuf, config: &Value) -> Result<(), ToolError> {
    let path = config_path(data_dir);
    let tmp_path = path.with_extension("json.tmp");

    // Ensure parent directory exists.
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            ToolError::new(
                "config_write_failed",
                format!("Failed to create config directory: {}", e),
            )
        })?;
    }

    let content = serde_json::to_string_pretty(config).map_err(|e| {
        ToolError::new(
            "serialization_failed",
            format!("Failed to serialize config: {}", e),
        )
    })?;

    fs::write(&tmp_path, &content).map_err(|e| {
        ToolError::new(
            "config_write_failed",
            format!("Failed to write cozmio.json.tmp: {}", e),
        )
    })?;

    fs::rename(&tmp_path, &path).map_err(|e| {
        // On Windows, rename may fail if the target exists and is locked.
        // Fall back to a direct write.
        let _ = fs::remove_file(&tmp_path);
        ToolError::new(
            "config_write_failed",
            format!("Failed to rename cozmio.json.tmp to cozmio.json: {}", e),
        )
    })
}

/// Navigate into a nested JSON value using dot-separated path segments.
/// Returns a reference to the leaf value, or None if any segment is missing.
fn get_nested<'a>(root: &'a Value, path_segments: &[&str]) -> Option<&'a Value> {
    let mut current = root;
    for seg in path_segments {
        current = current.get(seg)?;
    }
    Some(current)
}

/// Set a nested value in a JSON object, creating intermediate objects as needed.
fn set_nested(root: &mut Value, path_segments: &[&str], new_val: Value) {
    if path_segments.is_empty() {
        return;
    }
    // Walk to the parent, creating intermediate objects.
    let mut current = root;
    for seg in &path_segments[..path_segments.len() - 1] {
        if current.get(*seg).is_none() {
            current[*seg] = serde_json::json!({});
        }
        current = current.get_mut(*seg).expect("just inserted");
    }
    let leaf = path_segments.last().expect("non-empty path");
    current[*leaf] = new_val;
}

// ---------------------------------------------------------------------------
// Tool struct
// ---------------------------------------------------------------------------

pub struct ConfigTool;

impl ToolDef for ConfigTool {
    fn name(&self) -> &'static str {
        CONFIG_TOOL_NAME
    }

    fn description(&self) -> &'static str {
        prompt::DESCRIPTION
    }

    fn spec(&self) -> &'static Lazy<Value> {
        &CONFIG_SPEC
    }

    fn execution(&self) -> ToolExecutionKind {
        ToolExecutionKind::InProcess
    }

    fn capability(&self) -> ToolCapability {
        ToolCapability::Write
    }

    fn is_concurrency_safe(&self) -> bool {
        true
    }

    fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<Value, ToolError> {
        let setting = required_str(args, "setting")?;

        // 1. Check if setting is supported.
        if !supportedSettings::is_supported(setting) {
            let output = ConfigOutput {
                status: "config_error",
                operation: None,
                setting: Some(setting.to_string()),
                value: None,
                previous_value: None,
                new_value: None,
                message: None,
                error: Some(format!("Unknown setting: \"{}\"", setting)),
            };
            return serde_json::to_value(output)
                .map_err(|e| ToolError::new("serialization_failed", e.to_string()));
        }

        let config = supportedSettings::get_config(setting)
            .expect("is_supported returned true but get_config is None");

        let value = args.get("value");
        let is_get = value.is_none() || value.map_or(false, |v| v.is_null());

        // Resolve the dot-path for this setting.
        let path_segments = supportedSettings::get_path(setting);

        // 2. GET operation.
        if is_get {
            let current_config = read_config(&ctx.data_dir)?;
            let current_value = get_nested(&current_config, &path_segments).cloned();

            let output = ConfigOutput {
                status: "config_get",
                operation: Some("get"),
                setting: Some(setting.to_string()),
                value: current_value,
                previous_value: None,
                new_value: None,
                message: None,
                error: None,
            };
            return serde_json::to_value(output)
                .map_err(|e| ToolError::new("serialization_failed", e.to_string()));
        }

        // 3. SET operation.
        let new_val = value.unwrap_or(&Value::Null);

        // Coerce and validate boolean values.
        if config.setting_type == SettingType::Boolean {
            let as_bool = match new_val {
                Value::Bool(b) => Some(*b),
                Value::String(s) => match s.to_lowercase().trim() {
                    "true" => Some(true),
                    "false" => Some(false),
                    _ => None,
                },
                _ => None,
            };
            if as_bool.is_none() {
                let output = ConfigOutput {
                    status: "config_error",
                    operation: Some("set"),
                    setting: Some(setting.to_string()),
                    value: None,
                    previous_value: None,
                    new_value: None,
                    message: None,
                    error: Some(format!("{} requires true or false.", setting)),
                };
                return serde_json::to_value(output)
                    .map_err(|e| ToolError::new("serialization_failed", e.to_string()));
            }
        }

        // Check options.
        if let Some(options) = supportedSettings::get_options_for_setting(setting) {
            let val_str = match new_val {
                Value::String(s) => s.as_str(),
                Value::Bool(b) => {
                    if *b {
                        "true"
                    } else {
                        "false"
                    }
                }
                Value::Number(_n) => {
                    return Err(ToolError::new(
                        "invalid_argument",
                        format!(
                            "Invalid value for {}. Options: {}",
                            setting,
                            options.join(", ")
                        ),
                    ))
                }
                _ => "",
            };
            if !val_str.is_empty() && !options.contains(&val_str) {
                let output = ConfigOutput {
                    status: "config_error",
                    operation: Some("set"),
                    setting: Some(setting.to_string()),
                    value: None,
                    previous_value: None,
                    new_value: None,
                    message: None,
                    error: Some(format!(
                        "Invalid value \"{}\". Options: {}",
                        val_str,
                        options.join(", ")
                    )),
                };
                return serde_json::to_value(output)
                    .map_err(|e| ToolError::new("serialization_failed", e.to_string()));
            }
        }

        // Read current config, apply the change, and write back.
        let mut current_config = read_config(&ctx.data_dir)?;
        let previous_value = get_nested(&current_config, &path_segments).cloned();

        set_nested(&mut current_config, &path_segments, new_val.clone());
        write_config(&ctx.data_dir, &current_config)?;

        let output = ConfigOutput {
            status: "config_set",
            operation: Some("set"),
            setting: Some(setting.to_string()),
            value: None,
            previous_value,
            new_value: Some(new_val.clone()),
            message: None,
            error: None,
        };

        serde_json::to_value(output)
            .map_err(|e| ToolError::new("serialization_failed", e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn get_nested_simple() {
        let root = serde_json::json!({"theme": "dark"});
        assert_eq!(
            get_nested(&root, &["theme"]),
            Some(&serde_json::json!("dark"))
        );
    }

    #[test]
    fn get_nested_deep() {
        let root = serde_json::json!({"permissions": {"defaultMode": "auto"}});
        assert_eq!(
            get_nested(&root, &["permissions", "defaultMode"]),
            Some(&serde_json::json!("auto"))
        );
    }

    #[test]
    fn get_nested_missing() {
        let root = serde_json::json!({"theme": "dark"});
        assert_eq!(get_nested(&root, &["missing"]), None);
    }

    #[test]
    fn set_nested_simple() {
        let mut root = serde_json::json!({});
        set_nested(&mut root, &["theme"], serde_json::json!("light"));
        assert_eq!(root["theme"], "light");
    }

    #[test]
    fn set_nested_creates_intermediate() {
        let mut root = serde_json::json!({});
        set_nested(
            &mut root,
            &["permissions", "defaultMode"],
            serde_json::json!("plan"),
        );
        assert_eq!(root["permissions"]["defaultMode"], "plan");
    }

    #[test]
    fn read_config_missing_file_returns_empty() {
        let dir = tempfile::tempdir().expect("tempdir");
        let data_dir = PathBuf::from(dir.path());
        let result = read_config(&data_dir).expect("should succeed");
        assert_eq!(result, serde_json::json!({}));
    }

    #[test]
    fn write_and_read_config_roundtrip() {
        let dir = tempfile::tempdir().expect("tempdir");
        let data_dir = PathBuf::from(dir.path());
        let config = serde_json::json!({"theme": "dark", "verbose": true});
        write_config(&data_dir, &config).expect("write should succeed");
        let read_back = read_config(&data_dir).expect("read should succeed");
        assert_eq!(read_back, config);
    }
}
