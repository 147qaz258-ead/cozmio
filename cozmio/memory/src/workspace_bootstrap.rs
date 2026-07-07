//! World Workspace Bootstrap (Plan 15 RP-1 + RP-2 + RP-3).
//!
//! Ensures the minimal workspace exists on first startup:
//! - model-owned memory files from `model_memory_files`
//! - `world/time_index/` — mechanical time index
//! - `config/roots.json` — capability root manifest
//!
//! Lazy directories (created on first write, not at startup):
//! - `memory/skills/` — reusable workflow files
//! - `workspace/` — model scratchpad
//! - `memory/write_audit/` — write audit trail
//!
//! Default capability roots:
//!   world      -> <data_dir>/world          read=true  write=false
//!   memory     -> <data_dir>/memory         read=true  write=true
//!   workspace  -> <data_dir>/workspace      read=true  write=true
//!   skills     -> <data_dir>/memory/skills  read=true  write=true
//!
//! The manifest is a physical permission map, not a memory taxonomy.
//! Users do not manually edit it. The app creates defaults and later
//! app/UI flows may add connected folders.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::model_memory_files::{build_memory_index, MEMORY_INDEX_FILE, MODEL_MEMORY_FILES};

const CURRENT_CORE_MEMORY_DEFAULT: &str =
    "# Core Memory\n\nmemory/ is a read/write root for model-authored files.\n";
const LEGACY_CORE_MEMORY_DEFAULT: &str = "# Core Memory\n\nThis is the always-loaded memory file. See `user.md`, `world.md`, and `workflow.md` for wide-entry content.\n";
const LEGACY_USER_MEMORY_DEFAULT: &str =
    "# User Memory\n\nWide-entry file for user-owned content. The model can read and write this file.\n";
const LEGACY_WORLD_MEMORY_DEFAULT: &str =
    "# World Memory\n\nWide-entry file for world-sourced content.\n";
const LEGACY_WORKFLOW_MEMORY_DEFAULT: &str =
    "# Workflow Memory\n\nWide-entry file for workflow and procedure content.\n";

/// A single capability root entry in the manifest.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CapabilityRoot {
    /// Short alias used in tool paths (e.g. "world", "memory").
    pub alias: String,
    /// Absolute path on disk.
    pub path: String,
    /// Whether tools with read semantics may access this root.
    pub read: bool,
    /// Whether the `write` tool may access this root.
    pub write: bool,
    /// Where this root came from (e.g. "app_default", "ui_added").
    #[serde(default = "default_source")]
    pub source: String,
}

fn default_source() -> String {
    "app_default".to_string()
}

/// The full capability root manifest.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilityManifest {
    pub roots: Vec<CapabilityRoot>,
}

/// Build the default capability roots for a given data_dir.
pub fn default_roots(data_dir: &Path) -> Vec<CapabilityRoot> {
    let to_str = |p: &Path| p.display().to_string();
    vec![
        CapabilityRoot {
            alias: "world".to_string(),
            path: to_str(&data_dir.join("state").join("world")),
            read: true,
            write: false,
            source: "app_default".to_string(),
        },
        CapabilityRoot {
            alias: "memory".to_string(),
            path: to_str(&data_dir.join("memory")),
            read: true,
            write: true,
            source: "app_default".to_string(),
        },
        CapabilityRoot {
            alias: "workspace".to_string(),
            path: to_str(&data_dir.join("workspace")),
            read: true,
            write: true,
            source: "app_default".to_string(),
        },
        CapabilityRoot {
            alias: "skills".to_string(),
            path: to_str(&data_dir.join("memory").join("skills")),
            read: true,
            write: true,
            source: "app_default".to_string(),
        },
    ]
}

/// Bootstrap the World Workspace.
///
/// - Creates default `config/roots.json` if missing.
/// - Creates model-owned memory files if missing.
/// - Does NOT overwrite existing user-edited files.
/// - Idempotent: safe to call multiple times.
pub fn bootstrap_workspace(data_dir: &Path) -> Result<(), String> {
    let app_paths = crate::utils::paths::AppPaths::new(data_dir);

    // 1. Capability roots manifest (now at config/roots.json)
    bootstrap_capability_roots(data_dir, &app_paths.config.roots_path)?;

    // 2. Auto-loaded memory index and model-owned detail files.
    let memory_root = data_dir.join("memory");
    ensure_file_if_missing(&memory_root.join(MEMORY_INDEX_FILE), &build_memory_index())?;
    ensure_canonical_file_case(&memory_root, MEMORY_INDEX_FILE)?;
    for file in MODEL_MEMORY_FILES {
        ensure_file_if_missing(&memory_root.join(file.rel_path), "")?;
        ensure_canonical_file_case(&memory_root, file.rel_path)?;
    }
    repair_known_memory_scaffolds(data_dir)?;

    // 3. skills directory — lazy, created on first write (RP-3).
    // The capability manifest still includes "skills" as an alias.

    // 4. Ensure memory_entries table exists (RP-1)
    if let Ok(conn) = super::memory_entries_store::open_entries_db(data_dir) {
        if let Err(e) = super::memory_entries_store::ensure_memory_entries_table(&conn) {
            log::warn!("[workspace_bootstrap] memory_entries ensure table failed: {e}");
        }
    }

    log::info!("[workspace_bootstrap] workspace bootstrap complete");
    Ok(())
}

/// Repair only known bootstrap scaffolds from older workspace contracts.
///
/// User-authored content is preserved because each change requires exact
/// scaffold content, or whitespace-only content for deprecated note files.
fn repair_known_memory_scaffolds(data_dir: &Path) -> Result<(), String> {
    let memory = data_dir.join("memory");
    let core = memory.join("core.md");
    remove_if_scaffold(
        &core,
        &[LEGACY_CORE_MEMORY_DEFAULT, CURRENT_CORE_MEMORY_DEFAULT],
    )?;

    clear_if_scaffold(&memory.join("user.md"), &[LEGACY_USER_MEMORY_DEFAULT])?;
    remove_if_scaffold(&memory.join("world.md"), &[LEGACY_WORLD_MEMORY_DEFAULT])?;
    remove_if_scaffold(
        &memory.join("workflow.md"),
        &[LEGACY_WORKFLOW_MEMORY_DEFAULT],
    )?;
    remove_if_generated_legacy(&memory.join("context_spine.md"), "# Cozmio Context Spine")?;
    remove_if_generated_legacy(&memory.join("spine.md"), "# Memory Spine")?;

    Ok(())
}

fn ensure_canonical_file_case(dir: &Path, rel_name: &str) -> Result<(), String> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return Ok(()),
    };
    for entry in entries.filter_map(|entry| entry.ok()) {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.eq_ignore_ascii_case(rel_name) && name != rel_name {
            let from = entry.path();
            let to = dir.join(rel_name);
            let tmp = dir.join(format!(".{}.casefix", rel_name));
            std::fs::rename(&from, &tmp).map_err(|e| {
                format!("rename {} -> {} failed: {e}", from.display(), tmp.display())
            })?;
            std::fs::rename(&tmp, &to)
                .map_err(|e| format!("rename {} -> {} failed: {e}", tmp.display(), to.display()))?;
            log::info!(
                "[workspace_bootstrap] normalized file case {} -> {}",
                name,
                rel_name
            );
            break;
        }
    }
    Ok(())
}

fn clear_if_scaffold(path: &Path, scaffold_contents: &[&str]) -> Result<(), String> {
    let content = match std::fs::read_to_string(path) {
        Ok(content) => content,
        Err(_) => return Ok(()),
    };
    let normalized = normalize_newlines(&content);
    let is_scaffold = scaffold_contents
        .iter()
        .any(|scaffold| normalized == normalize_newlines(scaffold));
    if is_scaffold {
        atomic_write(path, b"")?;
        log::info!("[workspace_bootstrap] cleared scaffold {}", path.display());
    }
    Ok(())
}

fn remove_if_scaffold(path: &Path, scaffold_contents: &[&str]) -> Result<(), String> {
    let content = match std::fs::read_to_string(path) {
        Ok(content) => content,
        Err(_) => return Ok(()),
    };
    let normalized = normalize_newlines(&content);
    let is_scaffold = content.trim().is_empty()
        || scaffold_contents
            .iter()
            .any(|scaffold| normalized == normalize_newlines(scaffold));
    if is_scaffold {
        std::fs::remove_file(path)
            .map_err(|e| format!("remove scaffold {} failed: {e}", path.display()))?;
        log::info!("[workspace_bootstrap] removed scaffold {}", path.display());
    }
    Ok(())
}

fn remove_if_generated_legacy(path: &Path, generated_header: &str) -> Result<(), String> {
    let content = match std::fs::read_to_string(path) {
        Ok(content) => content,
        Err(_) => return Ok(()),
    };
    if content.trim_start().starts_with(generated_header) {
        std::fs::remove_file(path)
            .map_err(|e| format!("remove generated legacy {} failed: {e}", path.display()))?;
        log::info!(
            "[workspace_bootstrap] removed generated legacy {}",
            path.display()
        );
    }
    Ok(())
}

fn normalize_newlines(input: &str) -> String {
    input.replace("\r\n", "\n")
}

/// Create or load the capability root manifest.
///
/// If `roots.json` exists, it is loaded and returned (user/app additions preserved).
/// If missing, default roots are written and returned.
fn bootstrap_capability_roots(
    data_dir: &Path,
    roots_json_path: &Path,
) -> Result<CapabilityManifest, String> {
    if roots_json_path.exists() {
        let content = std::fs::read_to_string(roots_json_path)
            .map_err(|e| format!("read roots.json failed: {e}"))?;
        let manifest: CapabilityManifest =
            serde_json::from_str(&content).map_err(|e| format!("parse roots.json failed: {e}"))?;
        return Ok(manifest);
    }

    let roots = default_roots(data_dir);
    let manifest = CapabilityManifest { roots };
    let json = serde_json::to_string_pretty(&manifest)
        .map_err(|e| format!("serialize roots.json failed: {e}"))?;
    atomic_write(roots_json_path, json.as_bytes())?;
    log::info!(
        "[workspace_bootstrap] created default roots.json at {}",
        roots_json_path.display()
    );
    Ok(manifest)
}

/// Create a file with default content only if it does not already exist.
fn ensure_file_if_missing(path: &Path, default_content: &str) -> Result<(), String> {
    if path.exists() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("create parent for {} failed: {e}", path.display()))?;
    }
    atomic_write(path, default_content.as_bytes())?;
    log::info!("[workspace_bootstrap] created {}", path.display());
    Ok(())
}

/// Atomic write: write to a .tmp sibling, then rename.
fn atomic_write(path: &Path, content: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, content)
        .map_err(|e| format!("write tmp {} failed: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path)
        .map_err(|e| format!("rename {} -> {} failed: {e}", tmp.display(), path.display()))?;
    Ok(())
}

/// Load the capability manifest from disk.
///
/// Returns `None` if the file does not exist (bootstrap not yet run).
pub fn load_capability_manifest(
    roots_json_path: &Path,
) -> Result<Option<CapabilityManifest>, String> {
    if !roots_json_path.exists() {
        return Ok(None);
    }
    let content = std::fs::read_to_string(roots_json_path)
        .map_err(|e| format!("read roots.json failed: {e}"))?;
    let manifest: CapabilityManifest =
        serde_json::from_str(&content).map_err(|e| format!("parse roots.json failed: {e}"))?;
    Ok(Some(manifest))
}

/// Add a new root to the manifest. Idempotent if alias already exists with same path.
pub fn add_root(roots_json_path: &Path, root: CapabilityRoot) -> Result<(), String> {
    let mut manifest = load_capability_manifest(roots_json_path)?
        .ok_or_else(|| "roots.json does not exist; run bootstrap first".to_string())?;

    // Check for alias conflict with different path
    if let Some(existing) = manifest.roots.iter().find(|r| r.alias == root.alias) {
        if existing.path != root.path {
            return Err(format!(
                "alias '{}' already exists with path '{}', cannot add with path '{}'",
                root.alias, existing.path, root.path
            ));
        }
        // Same alias + same path = already there, no-op
        return Ok(());
    }

    manifest.roots.push(root);
    let json = serde_json::to_string_pretty(&manifest)
        .map_err(|e| format!("serialize roots.json failed: {e}"))?;
    atomic_write(roots_json_path, json.as_bytes())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_data_dir() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn fresh_dir_creates_minimal_workspace_files() {
        let dir = temp_data_dir();
        let data_dir = dir.path();
        let paths = super::super::MemoryRuntimePaths::from_app_paths(
            &crate::utils::paths::AppPaths::new(data_dir),
        );
        paths.ensure_dirs().unwrap();

        bootstrap_workspace(data_dir).unwrap();

        assert!(!data_dir.join("memory").join("core.md").exists());
        assert!(data_dir.join("memory").join("MEMORY.md").exists());
        assert!(data_dir.join("memory").join("USER.md").exists());
        assert!(!data_dir.join("memory").join("world.md").exists());
        assert!(!data_dir.join("memory").join("workflow.md").exists());
        // RP-3: workspace, skills, write_audit are lazy — NOT created at bootstrap
        assert!(!data_dir.join("memory").join("skills").exists());
        assert!(!data_dir.join("workspace").exists());
        assert!(!data_dir.join("memory").join("write_audit").exists());
        assert!(data_dir
            .join("state")
            .join("world")
            .join("time_index")
            .exists());
        assert!(data_dir.join("config").join("roots.json").exists());
    }

    #[test]
    fn legacy_scaffold_files_are_removed_or_repaired() {
        let dir = temp_data_dir();
        let data_dir = dir.path();
        let paths = super::super::MemoryRuntimePaths::from_app_paths(
            &crate::utils::paths::AppPaths::new(data_dir),
        );
        paths.ensure_dirs().unwrap();

        let memory = data_dir.join("memory");
        std::fs::write(memory.join("core.md"), LEGACY_CORE_MEMORY_DEFAULT).unwrap();
        std::fs::write(memory.join("user.md"), LEGACY_USER_MEMORY_DEFAULT).unwrap();
        std::fs::write(memory.join("world.md"), LEGACY_WORLD_MEMORY_DEFAULT).unwrap();
        std::fs::write(memory.join("workflow.md"), LEGACY_WORKFLOW_MEMORY_DEFAULT).unwrap();

        bootstrap_workspace(data_dir).unwrap();

        assert!(!memory.join("core.md").exists());
        assert_eq!(std::fs::read_to_string(memory.join("USER.md")).unwrap(), "");
        assert!(!memory.join("world.md").exists());
        assert!(!memory.join("workflow.md").exists());
    }

    #[test]
    fn generated_legacy_spines_are_removed() {
        let dir = temp_data_dir();
        let data_dir = dir.path();
        let paths = super::super::MemoryRuntimePaths::from_app_paths(
            &crate::utils::paths::AppPaths::new(data_dir),
        );
        paths.ensure_dirs().unwrap();

        let memory = data_dir.join("memory");
        std::fs::write(
            memory.join("spine.md"),
            "# Memory Spine\n\nThis is the living memory entrance for the Recall agent.\n",
        )
        .unwrap();
        std::fs::write(
            memory.join("context_spine.md"),
            "# Cozmio Context Spine\n\ngenerated_at: test\n",
        )
        .unwrap();

        bootstrap_workspace(data_dir).unwrap();

        assert!(!memory.join("spine.md").exists());
        assert!(!memory.join("context_spine.md").exists());
    }

    #[test]
    fn user_authored_wide_files_are_preserved() {
        let dir = temp_data_dir();
        let data_dir = dir.path();
        let paths = super::super::MemoryRuntimePaths::from_app_paths(
            &crate::utils::paths::AppPaths::new(data_dir),
        );
        paths.ensure_dirs().unwrap();

        let memory = data_dir.join("memory");
        std::fs::write(memory.join("USER.md"), "# User\n\nreal note\n").unwrap();
        std::fs::write(memory.join("world.md"), "# World\n\nreal note\n").unwrap();
        std::fs::write(memory.join("workflow.md"), "# Workflow\n\nreal note\n").unwrap();

        bootstrap_workspace(data_dir).unwrap();

        assert!(memory.join("USER.md").exists());
        assert!(memory.join("world.md").exists());
        assert!(memory.join("workflow.md").exists());
    }

    #[test]
    fn fresh_dir_creates_default_capability_roots() {
        let dir = temp_data_dir();
        let data_dir = dir.path();
        let paths = super::super::MemoryRuntimePaths::from_app_paths(
            &crate::utils::paths::AppPaths::new(data_dir),
        );
        paths.ensure_dirs().unwrap();

        bootstrap_workspace(data_dir).unwrap();

        let manifest = load_capability_manifest(&paths.roots_json_path)
            .unwrap()
            .unwrap();
        assert_eq!(manifest.roots.len(), 4);

        let world = manifest.roots.iter().find(|r| r.alias == "world").unwrap();
        assert!(world.read);
        assert!(!world.write);
        assert_eq!(world.source, "app_default");

        let memory = manifest.roots.iter().find(|r| r.alias == "memory").unwrap();
        assert!(memory.read);
        assert!(memory.write);

        let workspace = manifest
            .roots
            .iter()
            .find(|r| r.alias == "workspace")
            .unwrap();
        assert!(workspace.read);
        assert!(workspace.write);

        let skills = manifest.roots.iter().find(|r| r.alias == "skills").unwrap();
        assert!(skills.read);
        assert!(skills.write);
    }

    #[test]
    fn existing_user_edited_files_are_not_overwritten() {
        let dir = temp_data_dir();
        let data_dir = dir.path();
        let paths = super::super::MemoryRuntimePaths::from_app_paths(
            &crate::utils::paths::AppPaths::new(data_dir),
        );
        paths.ensure_dirs().unwrap();

        // Pre-create a user-edited core.md
        let core_path = data_dir.join("memory").join("core.md");
        std::fs::write(&core_path, "# My Custom Core\n\nUser wrote this.\n").unwrap();

        bootstrap_workspace(data_dir).unwrap();

        let content = std::fs::read_to_string(&core_path).unwrap();
        assert!(
            content.contains("User wrote this"),
            "user-edited core.md must not be overwritten"
        );
    }

    #[test]
    fn bootstrap_is_idempotent() {
        let dir = temp_data_dir();
        let data_dir = dir.path();
        let paths = super::super::MemoryRuntimePaths::from_app_paths(
            &crate::utils::paths::AppPaths::new(data_dir),
        );
        paths.ensure_dirs().unwrap();

        bootstrap_workspace(data_dir).unwrap();
        bootstrap_workspace(data_dir).unwrap();

        let manifest = load_capability_manifest(&paths.roots_json_path)
            .unwrap()
            .unwrap();
        assert_eq!(
            manifest.roots.len(),
            4,
            "roots must not duplicate on second run"
        );
    }

    #[test]
    fn add_root_extends_manifest() {
        let dir = temp_data_dir();
        let data_dir = dir.path();
        let paths = super::super::MemoryRuntimePaths::from_app_paths(
            &crate::utils::paths::AppPaths::new(data_dir),
        );
        paths.ensure_dirs().unwrap();

        bootstrap_workspace(data_dir).unwrap();

        let notes_root = CapabilityRoot {
            alias: "notes".to_string(),
            path: data_dir.join("notes").display().to_string(),
            read: true,
            write: true,
            source: "test".to_string(),
        };
        add_root(&paths.roots_json_path, notes_root).unwrap();

        let manifest = load_capability_manifest(&paths.roots_json_path)
            .unwrap()
            .unwrap();
        assert_eq!(manifest.roots.len(), 5);
        let notes = manifest.roots.iter().find(|r| r.alias == "notes").unwrap();
        assert!(notes.write);
    }

    #[test]
    fn add_root_same_alias_same_path_is_idempotent() {
        let dir = temp_data_dir();
        let data_dir = dir.path();
        let paths = super::super::MemoryRuntimePaths::from_app_paths(
            &crate::utils::paths::AppPaths::new(data_dir),
        );
        paths.ensure_dirs().unwrap();

        bootstrap_workspace(data_dir).unwrap();

        let root = CapabilityRoot {
            alias: "memory".to_string(),
            path: data_dir.join("memory").display().to_string(),
            read: true,
            write: true,
            source: "app_default".to_string(),
        };
        add_root(&paths.roots_json_path, root).unwrap();

        let manifest = load_capability_manifest(&paths.roots_json_path)
            .unwrap()
            .unwrap();
        assert_eq!(manifest.roots.len(), 4, "must not duplicate existing root");
    }

    #[test]
    fn add_root_same_alias_different_path_rejects() {
        let dir = temp_data_dir();
        let data_dir = dir.path();
        let paths = super::super::MemoryRuntimePaths::from_app_paths(
            &crate::utils::paths::AppPaths::new(data_dir),
        );
        paths.ensure_dirs().unwrap();

        bootstrap_workspace(data_dir).unwrap();

        let root = CapabilityRoot {
            alias: "memory".to_string(),
            path: "/some/other/path".to_string(),
            read: true,
            write: true,
            source: "test".to_string(),
        };
        let result = add_root(&paths.roots_json_path, root);
        assert!(result.is_err(), "must reject alias conflict");
    }

    #[test]
    fn default_root_source_is_app_default() {
        let dir = temp_data_dir();
        let roots = default_roots(dir.path());
        for r in &roots {
            assert_eq!(r.source, "app_default");
        }
    }
}
