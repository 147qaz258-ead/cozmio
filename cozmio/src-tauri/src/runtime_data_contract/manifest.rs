use serde::{Deserialize, Serialize};
use std::path::Path;

use super::classify::RuntimeDataClass;

/// A manifest describing the ownership and lifecycle of a runtime directory.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeManifest {
    pub schema_version: u32,
    pub owner: String,
    pub class: RuntimeDataClass,
    pub model_visibility: String,
    pub retention: String,
    pub cleanup_rule: String,
    pub legacy_replacement: Option<String>,
    pub last_verified_at: String,
}

impl RuntimeManifest {
    pub fn from_classification(
        owner: &str,
        class: &RuntimeDataClass,
        model_visibility: &str,
        retention: &str,
        cleanup_rule: &str,
        legacy_replacement: &Option<String>,
        verified_at: &str,
    ) -> Self {
        Self {
            schema_version: 1,
            owner: owner.to_string(),
            class: class.clone(),
            model_visibility: model_visibility.to_string(),
            retention: retention.to_string(),
            cleanup_rule: cleanup_rule.to_string(),
            legacy_replacement: legacy_replacement.clone(),
            last_verified_at: verified_at.to_string(),
        }
    }
}

/// Write a `_cozmio_manifest.json` file at the given directory path.
/// Uses atomic tmp+rename pattern.
pub fn write_manifest(dir: &Path, manifest: &RuntimeManifest) -> Result<(), String> {
    let manifest_path = dir.join("_cozmio_manifest.json");
    let json = serde_json::to_string_pretty(manifest)
        .map_err(|e| format!("manifest serialize failed: {e}"))?;
    let tmp_path = dir.join("_cozmio_manifest.json.tmp");
    std::fs::write(&tmp_path, &json)
        .map_err(|e| format!("write manifest tmp failed: {e}"))?;
    std::fs::rename(&tmp_path, &manifest_path)
        .map_err(|e| format!("rename manifest failed: {e}"))?;
    Ok(())
}

/// Read a `_cozmio_manifest.json` from a directory, if it exists.
pub fn read_manifest(dir: &Path) -> Option<RuntimeManifest> {
    let manifest_path = dir.join("_cozmio_manifest.json");
    let data = std::fs::read_to_string(&manifest_path).ok()?;
    serde_json::from_str(&data).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime_data_contract::classify::RuntimeDataClass;

    #[test]
    fn manifest_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let m = RuntimeManifest {
            schema_version: 1,
            owner: "test_owner".to_string(),
            class: RuntimeDataClass::ActiveEvidence,
            model_visibility: "never_default".to_string(),
            retention: "7d".to_string(),
            cleanup_rule: "delete_old".to_string(),
            legacy_replacement: None,
            last_verified_at: "2026-06-01T00:00:00Z".to_string(),
        };
        write_manifest(dir.path(), &m).unwrap();
        let loaded = read_manifest(dir.path()).unwrap();
        assert_eq!(loaded.owner, "test_owner");
        assert_eq!(loaded.class, RuntimeDataClass::ActiveEvidence);
        assert_eq!(loaded.schema_version, 1);
    }
}
