use std::fs;
use std::path::{Path, PathBuf};

pub(crate) const COZMIO_HOOK_MARKER: &str = " cozmio-hook";

/// Returns the path to `.claude/settings.local.json` relative to the given
/// project root, or to the current working directory if `project_root` is None.
pub fn settings_local_path(project_root: Option<&Path>) -> PathBuf {
    let base = project_root
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    base.join(".claude").join("settings.local.json")
}

/// Build the Cozmio hooks configuration for Claude Code.
///
/// Returns the `hooks` JSON object that should be merged into settings.local.json.
pub fn build_hook_config(exe_path: &str) -> serde_json::Value {
    let event_names = [
        "SessionStart",
        "UserPromptSubmit",
        "PreToolUse",
        "PostToolUse",
        "Stop",
        "SessionEnd",
    ];

    let mut hooks = serde_json::Map::new();
    for event_name in &event_names {
        let command = format!("{exe_path}{COZMIO_HOOK_MARKER}");

        let hook_entry = if *event_name == "PreToolUse" || *event_name == "PostToolUse" {
            serde_json::json!({
                "matcher": "*",
                "hooks": [{"type": "command", "command": command}]
            })
        } else {
            serde_json::json!({
                "hooks": [{"type": "command", "command": command}]
            })
        };

        hooks.insert(event_name.to_string(), serde_json::json!([hook_entry]));
    }

    serde_json::Value::Object(hooks)
}

/// Check if a hook entry array contains a Cozmio hook.
pub(crate) fn hook_array_has_cozmio(arr: &[serde_json::Value]) -> bool {
    arr.iter().any(entry_is_cozmio)
}

/// Remove Cozmio hook entries from a hooks array, returning None if the result
/// would be empty.
pub(crate) fn filter_cozmio_from_array(
    arr: &[serde_json::Value],
) -> Option<Vec<serde_json::Value>> {
    let filtered: Vec<_> = arr
        .iter()
        .filter(|entry| !entry_is_cozmio(entry))
        .cloned()
        .collect();

    if filtered.is_empty() {
        None
    } else {
        Some(filtered)
    }
}

/// Read and parse settings.local.json. Returns the parsed value, or an empty
/// object if the file does not exist.
pub(crate) fn read_settings_local(path: &Path) -> Result<serde_json::Value, String> {
    if !path.exists() {
        return Ok(serde_json::json!({}));
    }
    let content =
        fs::read_to_string(path).map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    serde_json::from_str(&content).map_err(|e| format!("failed to parse {}: {e}", path.display()))
}

/// Merge Cozmio hook entries into a settings object, preserving non-Cozmio hooks.
///
/// For each event in `new_hooks`, removes existing Cozmio entries from that event's
/// array, then appends the new entries. Non-Cozmio entries are preserved.
pub(crate) fn merge_hooks_into_settings(
    settings: &mut serde_json::Value,
    new_hooks: &serde_json::Value,
) -> Result<(), String> {
    let settings_obj = settings
        .as_object_mut()
        .ok_or("settings.local.json is not a JSON object")?;

    if let Some(existing_hooks) = settings_obj.get("hooks").and_then(|h| h.as_object()) {
        let mut merged_hooks = existing_hooks.clone();

        for (event_name, new_entries) in new_hooks
            .as_object()
            .ok_or("internal: hook config is not an object")?
        {
            if let Some(existing_arr) = existing_hooks.get(event_name).and_then(|v| v.as_array()) {
                let mut result: Vec<serde_json::Value> = existing_arr
                    .iter()
                    .filter(|entry| !entry_is_cozmio(entry))
                    .cloned()
                    .collect();

                if let Some(new_arr) = new_entries.as_array() {
                    result.extend(new_arr.iter().cloned());
                }

                merged_hooks.insert(event_name.clone(), serde_json::json!(result));
            } else {
                merged_hooks.insert(event_name.clone(), new_entries.clone());
            }
        }

        settings_obj.insert("hooks".to_string(), serde_json::Value::Object(merged_hooks));
    } else {
        settings_obj.insert("hooks".to_string(), new_hooks.clone());
    }

    Ok(())
}

/// Check if a hook entry contains a Cozmio marker command.
pub(crate) fn entry_is_cozmio(entry: &serde_json::Value) -> bool {
    entry
        .get("hooks")
        .and_then(|h| h.as_array())
        .map(|hooks| {
            hooks.iter().any(|h| {
                h.get("command")
                    .and_then(|c| c.as_str())
                    .map(|cmd| cmd.contains(COZMIO_HOOK_MARKER))
                    .unwrap_or(false)
            })
        })
        .unwrap_or(false)
}

/// Preview the hooks that would be installed into settings.local.json.
///
/// Returns a JSON object with `before`, `after`, and `hooks_to_install` fields
/// showing the diff.
pub fn preview_hooks(
    exe_path: &str,
    project_root: Option<&Path>,
) -> Result<serde_json::Value, String> {
    let exe_path = validate_hook_exe_path(exe_path)?;
    let path = settings_local_path(project_root);
    let current = read_settings_local(&path)?;
    let new_hooks = build_hook_config(&exe_path);

    let mut after = current.clone();
    merge_hooks_into_settings(&mut after, &new_hooks)?;

    Ok(serde_json::json!({
        "path": path.to_string_lossy(),
        "before": current,
        "after": after,
        "hooks_to_install": new_hooks,
    }))
}

/// Install Cozmio hooks into `.claude/settings.local.json`.
///
/// Backs up the existing file as `settings.local.json.bak` before writing.
/// Merges the Cozmio hooks into the existing configuration without overwriting
/// other fields.
pub fn install_hooks(
    exe_path: &str,
    project_root: Option<&Path>,
) -> Result<serde_json::Value, String> {
    let exe_path = validate_hook_exe_path(exe_path)?;
    let path = settings_local_path(project_root);
    let mut settings = read_settings_local(&path)?;

    // Backup existing file
    if path.exists() {
        let bak_path = path.with_extension("json.bak");
        fs::copy(&path, &bak_path)
            .map_err(|e| format!("failed to backup {}: {e}", path.display()))?;
    }

    let new_hooks = build_hook_config(&exe_path);

    // Merge: preserve existing hooks from other tools, add/replace Cozmio hooks
    merge_hooks_into_settings(&mut settings, &new_hooks)?;

    // Ensure parent directory exists
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create directory {}: {e}", parent.display()))?;
    }

    let content = serde_json::to_string_pretty(&settings)
        .map_err(|e| format!("failed to serialize settings: {e}"))?;
    fs::write(&path, content).map_err(|e| format!("failed to write {}: {e}", path.display()))?;

    Ok(serde_json::json!({
        "path": path.to_string_lossy(),
        "installed": true,
    }))
}

pub(crate) fn validate_hook_exe_path(exe_path: &str) -> Result<String, String> {
    let trimmed = exe_path.trim();
    if trimmed.is_empty() {
        return Err(String::from("exe_path is required"));
    }

    super::reject_path_traversal("exe_path", trimmed)?;

    let path = Path::new(trimmed);
    if !path.is_absolute() {
        return Err(String::from("exe_path must be an absolute path"));
    }

    Ok(trimmed.to_string())
}

/// Remove Cozmio hooks from `.claude/settings.local.json`.
///
/// Only removes Cozmio hook entries; preserves all other configuration.
pub fn remove_hooks(project_root: Option<&Path>) -> Result<serde_json::Value, String> {
    let path = settings_local_path(project_root);
    if !path.exists() {
        return Ok(serde_json::json!({
            "path": path.to_string_lossy(),
            "removed": false,
            "reason": "file does not exist",
        }));
    }

    let mut settings = read_settings_local(&path)?;

    let settings_obj = settings
        .as_object_mut()
        .ok_or("settings.local.json is not a JSON object")?;

    if let Some(hooks) = settings_obj.get("hooks").and_then(|h| h.as_object()) {
        let mut new_hooks = serde_json::Map::new();
        let mut removed_any = false;

        for (event_name, entries) in hooks {
            if let Some(arr) = entries.as_array() {
                if hook_array_has_cozmio(arr) {
                    removed_any = true;
                    if let Some(filtered) = filter_cozmio_from_array(arr) {
                        new_hooks.insert(event_name.clone(), serde_json::json!(filtered));
                    }
                    // If filtered is None, don't insert (all entries were Cozmio)
                } else {
                    new_hooks.insert(event_name.clone(), entries.clone());
                }
            } else {
                new_hooks.insert(event_name.clone(), entries.clone());
            }
        }

        if new_hooks.is_empty() {
            settings_obj.remove("hooks");
        } else {
            settings_obj.insert("hooks".to_string(), serde_json::Value::Object(new_hooks));
        }

        if !removed_any {
            return Ok(serde_json::json!({
                "path": path.to_string_lossy(),
                "removed": false,
                "reason": "no cozmio hooks found",
            }));
        }
    } else {
        return Ok(serde_json::json!({
            "path": path.to_string_lossy(),
            "removed": false,
            "reason": "no hooks field found",
        }));
    }

    let content = serde_json::to_string_pretty(&settings)
        .map_err(|e| format!("failed to serialize settings: {e}"))?;
    fs::write(&path, content).map_err(|e| format!("failed to write {}: {e}", path.display()))?;

    Ok(serde_json::json!({
        "path": path.to_string_lossy(),
        "removed": true,
    }))
}
