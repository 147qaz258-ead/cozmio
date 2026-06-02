use std::path::Path;

use serde::{Deserialize, Serialize};

use super::paths::MemoryRuntimePaths;

/// Runtime audit record for the memory system.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeAudit {
    pub generated_at: String,
    pub spine_exists: bool,
    pub spine_bytes: Option<u64>,
    pub spine_mtime: Option<String>,
    pub branch_count: usize,
    pub chunk_count: usize,
    pub tree_index_exists: bool,
    pub canonical_dirs_exist: bool,
    pub legacy_files_as_evidence: Vec<LegacyEvidenceEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LegacyEvidenceEntry {
    pub path: String,
    pub exists: bool,
    pub byte_size: Option<u64>,
    pub is_evidence_only: bool,
}

/// Run a runtime audit of the memory system and write runtime_audit.json.
pub fn run_audit(data_dir: &Path) -> Result<RuntimeAudit, String> {
    let paths = MemoryRuntimePaths::from_data_dir(data_dir);
    let generated_at = chrono::Utc::now().to_rfc3339();

    let spine_meta = std::fs::metadata(&paths.spine_path).ok();
    let spine_exists = spine_meta.is_some();
    let spine_bytes = spine_meta.as_ref().map(|m| m.len());
    let spine_mtime = spine_meta
        .and_then(|m| m.modified().ok())
        .map(|t| {
            let dt: chrono::DateTime<chrono::Utc> = t.into();
            dt.to_rfc3339()
        });

    let branch_count = paths.list_branch_files().map(|v| v.len()).unwrap_or(0);
    let chunk_count = paths.list_chunk_files().map(|v| v.len()).unwrap_or(0);
    let tree_index_exists = paths.tree_index_path.exists();

    let canonical_dirs_exist = paths.memory_root.exists()
        && paths.branches_dir.exists()
        && paths.chunks_dir.exists()
        && paths.skill_candidates_dir.exists()
        && paths.dreams_dir.exists();

    // Check legacy files as evidence only
    let legacy_paths = [
        (
            "memory/profile.md",
            data_dir.join("memory").join("profile.md"),
        ),
        (
            "memory/context_spine.md",
            data_dir.join("memory").join("context_spine.md"),
        ),
        (
            "docs/context/human_context.md",
            data_dir.join("docs/context/human_context.md"),
        ),
    ];

    let legacy_files_as_evidence: Vec<LegacyEvidenceEntry> = legacy_paths
        .iter()
        .map(|(label, path)| {
            let meta = std::fs::metadata(path).ok();
            LegacyEvidenceEntry {
                path: label.to_string(),
                exists: meta.is_some(),
                byte_size: meta.map(|m| m.len()),
                is_evidence_only: true,
            }
        })
        .collect();

    let audit = RuntimeAudit {
        generated_at,
        spine_exists,
        spine_bytes,
        spine_mtime,
        branch_count,
        chunk_count,
        tree_index_exists,
        canonical_dirs_exist,
        legacy_files_as_evidence,
    };

    // Write audit to disk
    let json = serde_json::to_string_pretty(&audit)
        .map_err(|e| format!("serialize audit failed: {e}"))?;
    let tmp_path = paths.runtime_audit_path.with_extension("json.tmp");
    std::fs::write(&tmp_path, &json)
        .map_err(|e| format!("write audit tmp failed: {e}"))?;
    std::fs::rename(&tmp_path, &paths.runtime_audit_path)
        .map_err(|e| format!("rename audit failed: {e}"))?;

    Ok(audit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_audit_on_empty_dirs() {
        let dir = tempfile::tempdir().unwrap();
        let paths = MemoryRuntimePaths::from_data_dir(dir.path());
        paths.ensure_dirs().unwrap();

        let audit = run_audit(dir.path()).unwrap();
        assert!(!audit.spine_exists);
        assert_eq!(audit.branch_count, 0);
        assert_eq!(audit.chunk_count, 0);
        assert!(audit.canonical_dirs_exist);
    }

    #[test]
    fn run_audit_detects_spine() {
        let dir = tempfile::tempdir().unwrap();
        let paths = MemoryRuntimePaths::from_data_dir(dir.path());
        paths.ensure_dirs().unwrap();
        super::super::spine::write_spine_atomic(dir.path(), "# Test Spine\n").unwrap();

        let audit = run_audit(dir.path()).unwrap();
        assert!(audit.spine_exists);
        assert!(audit.spine_bytes.unwrap() > 0);
        assert!(audit.spine_mtime.is_some());
    }

    #[test]
    fn run_audit_writes_audit_file() {
        let dir = tempfile::tempdir().unwrap();
        let paths = MemoryRuntimePaths::from_data_dir(dir.path());
        paths.ensure_dirs().unwrap();

        run_audit(dir.path()).unwrap();
        assert!(paths.runtime_audit_path.exists());
    }

    #[test]
    fn run_audit_legacy_evidence() {
        let dir = tempfile::tempdir().unwrap();
        let paths = MemoryRuntimePaths::from_data_dir(dir.path());
        paths.ensure_dirs().unwrap();

        // Create a legacy profile.md
        std::fs::write(paths.memory_root.join("profile.md"), "# Old Profile").unwrap();

        let audit = run_audit(dir.path()).unwrap();
        let profile_entry = audit
            .legacy_files_as_evidence
            .iter()
            .find(|e| e.path == "memory/profile.md")
            .unwrap();
        assert!(profile_entry.exists);
        assert!(profile_entry.is_evidence_only);
    }
}
