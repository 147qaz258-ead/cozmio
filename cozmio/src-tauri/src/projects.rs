//! Project management — CRUD operations for user workspace directories.
//!
//! Projects are persisted as `projects.json` and `active_project.json` in the
//! Cozmio local data directory (`%LOCALAPPDATA%\cozmio`). All writes use an
//! atomic write-to-tmp-then-rename strategy to avoid partial corruption.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// Data model
// ---------------------------------------------------------------------------

/// A single project entry representing a workspace directory.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectEntry {
    /// Absolute filesystem path to the project directory.
    pub path: String,
    /// Human-readable name (derived from the folder name).
    pub name: String,
    /// Unix-epoch timestamp of when this project was last opened.
    pub last_opened_at: i64,
    /// Whether the project path is currently accessible on the filesystem.
    #[serde(default)]
    pub is_accessible: bool,
}

// ---------------------------------------------------------------------------
// Persistence helpers
// ---------------------------------------------------------------------------

/// Returns the directory used for Cozmio local data.
fn data_dir() -> Result<PathBuf, String> {
    dirs::data_local_dir()
        .map(|p| p.join("cozmio"))
        .ok_or_else(|| "cannot resolve local data directory".to_string())
}

/// Path to `projects.json`.
fn projects_path() -> Result<PathBuf, String> {
    data_dir().map(|d| d.join("projects.json"))
}

/// Path to `active_project.json`.
fn active_project_path() -> Result<PathBuf, String> {
    data_dir().map(|d| d.join("active_project.json"))
}

/// Ensure the data directory exists before writing.
fn ensure_data_dir() -> Result<PathBuf, String> {
    let dir = data_dir()?;
    fs::create_dir_all(&dir).map_err(|e| format!("io error: cannot create data dir: {}", e))?;
    Ok(dir)
}

/// Read a JSON file, returning `Ok(None)` if the file does not exist.
fn read_json_optional<T: serde::de::DeserializeOwned>(path: &Path) -> Result<Option<T>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let data = fs::read_to_string(path)
        .map_err(|e| format!("io error: cannot read {}: {}", path.display(), e))?;
    serde_json::from_str(&data)
        .map(Some)
        .map_err(|e| format!("io error: cannot parse {}: {}", path.display(), e))
}

/// Write a value as JSON using an atomic write (tmp + rename).
///
/// On Windows, `fs::rename` cannot overwrite an existing file, so we remove
/// the target first if it already exists.
fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let tmp_path = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(value)
        .map_err(|e| format!("io error: cannot serialize {}: {}", path.display(), e))?;
    fs::write(&tmp_path, json)
        .map_err(|e| format!("io error: cannot write {}: {}", tmp_path.display(), e))?;
    // Windows cannot rename over an existing file; remove it first.
    if path.exists() {
        fs::remove_file(path)
            .map_err(|e| format!("io error: cannot remove old {}: {}", path.display(), e))?;
    }
    fs::rename(&tmp_path, path).map_err(|e| {
        format!(
            "io error: cannot rename {} -> {}: {}",
            tmp_path.display(),
            path.display(),
            e
        )
    })?;
    Ok(())
}

/// Delete a file if it exists. No error if the file is already gone.
fn delete_file_if_exists(path: &Path) -> Result<(), String> {
    if path.exists() {
        fs::remove_file(path)
            .map_err(|e| format!("io error: cannot delete {}: {}", path.display(), e))?;
    }
    Ok(())
}

/// Read the current projects list from disk. Returns empty vec if file missing.
fn read_projects() -> Result<Vec<ProjectEntry>, String> {
    let path = projects_path()?;
    match read_json_optional::<Vec<ProjectEntry>>(&path)? {
        Some(entries) => Ok(entries),
        None => Ok(Vec::new()),
    }
}

/// Write the projects list to disk.
fn write_projects(entries: &[ProjectEntry]) -> Result<(), String> {
    ensure_data_dir()?;
    let path = projects_path()?;
    write_json_atomic(&path, &entries)
}

/// Extract the folder name from a path for use as the project name.
///
/// Defensive against trailing separators: `C:\Users\test\my-app\` should
/// yield `my-app`, not the full path.
fn folder_name(path_str: &str) -> String {
    let trimmed = path_str.trim_end_matches(std::path::is_separator);
    Path::new(trimmed)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| trimmed.to_string())
}

/// Current Unix-epoch timestamp in seconds.
fn now_timestamp() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Core logic (testable without Tauri command wrapper)
// ---------------------------------------------------------------------------

/// List all registered projects.
///
/// Each entry's `is_accessible` field is populated by checking whether the
/// path still exists and is a directory on the local filesystem.
pub fn list_projects_inner() -> Result<Vec<ProjectEntry>, String> {
    let mut projects = read_projects()?;
    for entry in &mut projects {
        entry.is_accessible = fs::metadata(&entry.path)
            .map(|m| m.is_dir())
            .unwrap_or(false);
    }
    Ok(projects)
}

/// Register a new project or update an existing one.
///
/// Validates that the path is an accessible directory, then adds or replaces
/// the entry in `projects.json` and sets it as the active project.
pub fn create_project_inner(path: String) -> Result<ProjectEntry, String> {
    // Normalize: strip trailing separators so paths are comparable.
    let path = path.trim_end_matches(std::path::is_separator).to_string();

    // Validate path exists and is a directory.
    let metadata = fs::metadata(&path).map_err(|e| format!("path not accessible: {}", e))?;
    if !metadata.is_dir() {
        return Err(format!("path not accessible: {} is not a directory", path));
    }

    let name = folder_name(&path);
    let last_opened_at = now_timestamp();
    let entry = ProjectEntry {
        path: path.clone(),
        name,
        last_opened_at,
        is_accessible: true,
    };

    // Read existing, upsert, write back.
    let mut entries = read_projects()?;
    if let Some(existing) = entries.iter_mut().find(|e| e.path == path) {
        *existing = entry.clone();
    } else {
        entries.push(entry.clone());
    }
    write_projects(&entries)?;

    // Set as active project.
    ensure_data_dir()?;
    let active_path = active_project_path()?;
    write_json_atomic(&active_path, &path)?;

    log::info!(
        "[PROJECTS] created/updated project: {} ({})",
        entry.name,
        entry.path
    );
    Ok(entry)
}

/// Remove a project from the list.
///
/// If the removed project is the active project, `active_project.json` is
/// cleared.
pub fn delete_project_inner(path: String) -> Result<(), String> {
    let mut entries = read_projects()?;
    let original_len = entries.len();
    entries.retain(|e| e.path != path);

    if entries.len() == original_len {
        // Nothing was removed — not an error, but log it.
        log::warn!(
            "[PROJECTS] delete_project: path not found in list: {}",
            path
        );
        return Ok(());
    }

    write_projects(&entries)?;

    // Clear active project if it was the one deleted.
    let active_path = active_project_path()?;
    if let Some(active) = read_json_optional::<String>(&active_path)? {
        if active == path {
            delete_file_if_exists(&active_path)?;
        }
    }

    log::info!("[PROJECTS] deleted project: {}", path);
    Ok(())
}

/// Set the active project.
///
/// Validates that the path exists in the projects list, updates
/// `last_opened_at`, writes back, and updates `active_project.json`.
pub fn set_active_project_inner(path: String) -> Result<ProjectEntry, String> {
    let mut entries = read_projects()?;
    let entry = entries.iter_mut().find(|e| e.path == path).ok_or_else(|| {
        format!(
            "path not accessible: project {} not found in projects list",
            path
        )
    })?;

    entry.last_opened_at = now_timestamp();
    entry.is_accessible = fs::metadata(&entry.path)
        .map(|m| m.is_dir())
        .unwrap_or(false);
    let result = entry.clone();
    write_projects(&entries)?;

    // Write active project marker.
    ensure_data_dir()?;
    let active_path = active_project_path()?;
    write_json_atomic(&active_path, &path)?;

    log::info!(
        "[PROJECTS] set active project: {} ({})",
        result.name,
        result.path
    );
    Ok(result)
}

/// Get the currently active project, if any.
///
/// Reads `active_project.json` and looks up the full entry from the
/// projects list.
pub fn get_active_project_inner() -> Result<Option<ProjectEntry>, String> {
    let active_path = active_project_path()?;
    let active_path_str: Option<String> = read_json_optional(&active_path)?;

    match active_path_str {
        Some(path) => {
            let mut entries = read_projects()?;
            let found = entries.iter_mut().find(|e| e.path == path);
            if let Some(entry) = found {
                entry.is_accessible = fs::metadata(&entry.path)
                    .map(|m| m.is_dir())
                    .unwrap_or(false);
            }
            // Re-find to clone after mutation (borrow checker: cannot clone
            // a mutable reference after partial move in if-let).
            Ok(entries.into_iter().find(|e| e.path == path))
        }
        None => Ok(None),
    }
}

// ---------------------------------------------------------------------------
// Tauri commands (thin wrappers delegating to core logic)
// ---------------------------------------------------------------------------

/// List all registered projects.
#[tauri::command]
pub fn list_projects() -> Result<Vec<ProjectEntry>, String> {
    list_projects_inner()
}

/// Register a new project or update an existing one.
#[tauri::command]
pub fn create_project(path: String) -> Result<ProjectEntry, String> {
    create_project_inner(path)
}

/// Remove a project from the list.
#[tauri::command]
pub fn delete_project(path: String) -> Result<(), String> {
    delete_project_inner(path)
}

/// Set the active project.
#[tauri::command]
pub fn set_active_project(path: String) -> Result<ProjectEntry, String> {
    set_active_project_inner(path)
}

/// Get the currently active project, if any.
#[tauri::command]
pub fn get_active_project() -> Result<Option<ProjectEntry>, String> {
    get_active_project_inner()
}

#[cfg(test)]
#[path = "projects_tests.rs"]
mod tests;
