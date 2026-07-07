use std::path::Path;

use super::classify::{classify_top_level, RuntimeDataClass};
use super::manifest::{write_manifest, RuntimeManifest};

/// Audit result for a single top-level directory.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DirAuditEntry {
    pub dir_name: String,
    pub exists: bool,
    pub owner: String,
    pub class: RuntimeDataClass,
    pub model_visibility: String,
    pub retention: String,
    pub cleanup_rule: String,
    pub legacy_replacement: Option<String>,
    pub manifest_written: bool,
}

/// Audit result for the entire runtime root.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AuditResult {
    pub runtime_root: String,
    pub verified_at: String,
    pub entries: Vec<DirAuditEntry>,
    pub unknown_dirs: Vec<String>,
}

/// Walk the runtime root, classify each top-level entry, write manifests,
/// and return the audit result. Does not delete or move anything.
pub fn audit_runtime_root(data_dir: &Path) -> Result<AuditResult, String> {
    let classification_table = classify_top_level();
    let verified_at = chrono::Utc::now().to_rfc3339();

    // Write root manifest
    let root_manifest = RuntimeManifest::from_classification(
        "cozmio_app",
        &RuntimeDataClass::RuntimeState,
        "none",
        "keep_all",
        "manual",
        &None,
        &verified_at,
    );
    write_manifest(data_dir, &root_manifest)?;

    let mut entries = Vec::new();
    let mut unknown_dirs = Vec::new();

    // Read actual top-level entries
    let read_dir =
        std::fs::read_dir(data_dir).map_err(|e| format!("read runtime root failed: {e}"))?;

    for entry in read_dir {
        let entry = entry.map_err(|e| format!("read dir entry failed: {e}"))?;
        let file_name = entry.file_name().to_string_lossy().to_string();

        // Skip manifest files and non-directory entries
        if file_name.starts_with('_') || file_name == ".git" {
            continue;
        }

        let is_dir = entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false);

        if !is_dir {
            continue;
        }

        // Find classification for this directory
        let classification = classification_table
            .iter()
            .find(|c| c.dir_name == file_name);

        match classification {
            Some(cls) => {
                let manifest = RuntimeManifest::from_classification(
                    &cls.owner,
                    &cls.class,
                    &cls.model_visibility,
                    &cls.retention,
                    &cls.cleanup_rule,
                    &cls.legacy_replacement,
                    &verified_at,
                );
                let dir_path = data_dir.join(&file_name);
                let manifest_written = write_manifest(&dir_path, &manifest).is_ok();

                entries.push(DirAuditEntry {
                    dir_name: file_name,
                    exists: true,
                    owner: cls.owner.clone(),
                    class: cls.class.clone(),
                    model_visibility: cls.model_visibility.clone(),
                    retention: cls.retention.clone(),
                    cleanup_rule: cls.cleanup_rule.clone(),
                    legacy_replacement: cls.legacy_replacement.clone(),
                    manifest_written,
                });
            }
            None => {
                unknown_dirs.push(file_name);
            }
        }
    }

    // Also add known classification entries that don't exist on disk
    for cls in &classification_table {
        if !entries.iter().any(|e| e.dir_name == cls.dir_name) {
            entries.push(DirAuditEntry {
                dir_name: cls.dir_name.clone(),
                exists: false,
                owner: cls.owner.clone(),
                class: cls.class.clone(),
                model_visibility: cls.model_visibility.clone(),
                retention: cls.retention.clone(),
                cleanup_rule: cls.cleanup_rule.clone(),
                legacy_replacement: cls.legacy_replacement.clone(),
                manifest_written: false,
            });
        }
    }

    Ok(AuditResult {
        runtime_root: data_dir.to_string_lossy().to_string(),
        verified_at,
        entries,
        unknown_dirs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_empty_dir_writes_root_manifest() {
        let dir = tempfile::tempdir().unwrap();
        let result = audit_runtime_root(dir.path()).unwrap();
        assert_eq!(result.runtime_root, dir.path().to_string_lossy());

        // Root manifest should exist
        let manifest_path = dir.path().join("_cozmio_manifest.json");
        assert!(manifest_path.exists());
    }

    #[test]
    fn audit_classified_dirs_get_manifests() {
        let dir = tempfile::tempdir().unwrap();
        // Create a known directory
        std::fs::create_dir_all(
            dir.path()
                .join("perception")
                .join("events")
                .join("fact_stream"),
        )
        .unwrap();
        std::fs::create_dir_all(dir.path().join("memory")).unwrap();

        let result = audit_runtime_root(dir.path()).unwrap();

        let fs_entry = result
            .entries
            .iter()
            .find(|e| e.dir_name == "fact_stream")
            .unwrap();
        assert!(fs_entry.manifest_written);
        assert_eq!(fs_entry.class, RuntimeDataClass::ActiveEvidence);

        let mem_entry = result
            .entries
            .iter()
            .find(|e| e.dir_name == "memory")
            .unwrap();
        assert!(mem_entry.manifest_written);
        assert_eq!(mem_entry.class, RuntimeDataClass::ModelVisibleMemory);
    }

    #[test]
    fn audit_unknown_dirs_reported() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("mystery_folder")).unwrap();

        let result = audit_runtime_root(dir.path()).unwrap();
        assert!(result.unknown_dirs.contains(&"mystery_folder".to_string()));
    }

    #[test]
    fn audit_legacy_dirs_classified() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("memory_compaction")).unwrap();
        std::fs::create_dir_all(dir.path().join("memory_protocol")).unwrap();

        let result = audit_runtime_root(dir.path()).unwrap();
        let mc = result
            .entries
            .iter()
            .find(|e| e.dir_name == "memory_compaction")
            .unwrap();
        assert_eq!(mc.class, RuntimeDataClass::LegacyArtifact);
    }
}
