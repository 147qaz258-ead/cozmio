use std::path::Path;

use super::audit::AuditResult;

/// Contract verification report written to verification/stage1/.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ContractReport {
    pub schema_version: u32,
    pub verified_at: String,
    pub runtime_root: String,
    pub total_dirs: usize,
    pub classified_dirs: usize,
    pub unknown_dirs: usize,
    pub legacy_dirs: Vec<String>,
    pub evidence_dirs: Vec<String>,
    pub model_visible_dirs: Vec<String>,
    pub manifests_written: usize,
    pub all_manifests_present: bool,
    pub legacy_not_model_visible: bool,
}

impl ContractReport {
    pub fn from_audit(audit: &AuditResult) -> Self {
        let classified = audit
            .entries
            .iter()
            .filter(|e| e.exists)
            .count();
        let manifests = audit
            .entries
            .iter()
            .filter(|e| e.manifest_written)
            .count();
        let legacy: Vec<String> = audit
            .entries
            .iter()
            .filter(|e| e.class == super::classify::RuntimeDataClass::LegacyArtifact)
            .map(|e| e.dir_name.clone())
            .collect();
        let evidence: Vec<String> = audit
            .entries
            .iter()
            .filter(|e| e.class == super::classify::RuntimeDataClass::ActiveEvidence)
            .map(|e| e.dir_name.clone())
            .collect();
        let model_visible: Vec<String> = audit
            .entries
            .iter()
            .filter(|e| {
                e.class == super::classify::RuntimeDataClass::ModelVisibleMemory
            })
            .map(|e| e.dir_name.clone())
            .collect();

        // Check that no legacy dir has model visibility
        let legacy_not_model_visible = audit.entries.iter().all(|e| {
            if e.class == super::classify::RuntimeDataClass::LegacyArtifact {
                e.model_visibility == "none"
            } else {
                true
            }
        });

        let existing_count = audit.entries.iter().filter(|e| e.exists).count();

        Self {
            schema_version: 1,
            verified_at: audit.verified_at.clone(),
            runtime_root: audit.runtime_root.clone(),
            total_dirs: audit.entries.len(),
            classified_dirs: classified,
            unknown_dirs: audit.unknown_dirs.len(),
            legacy_dirs: legacy,
            evidence_dirs: evidence,
            model_visible_dirs: model_visible,
            manifests_written: manifests,
            all_manifests_present: manifests >= existing_count,
            legacy_not_model_visible,
        }
    }
}

/// Write the contract verification report to disk.
pub fn write_contract_report(
    audit: &AuditResult,
    output_path: &Path,
) -> Result<ContractReport, String> {
    let report = ContractReport::from_audit(audit);
    let json = serde_json::to_string_pretty(&report)
        .map_err(|e| format!("report serialize failed: {e}"))?;

    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("create report dir failed: {e}"))?;
    }

    let tmp_path = output_path.with_extension("json.tmp");
    std::fs::write(&tmp_path, &json)
        .map_err(|e| format!("write report tmp failed: {e}"))?;
    std::fs::rename(&tmp_path, output_path)
        .map_err(|e| format!("rename report failed: {e}"))?;

    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime_data_contract::audit::audit_runtime_root;

    #[test]
    fn report_from_audit_has_required_fields() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("fact_stream")).unwrap();
        std::fs::create_dir_all(dir.path().join("memory")).unwrap();
        std::fs::create_dir_all(dir.path().join("memory_compaction")).unwrap();

        let audit = audit_runtime_root(dir.path()).unwrap();
        let report = ContractReport::from_audit(&audit);

        assert_eq!(report.schema_version, 1);
        assert!(report.evidence_dirs.contains(&"fact_stream".to_string()));
        assert!(report.model_visible_dirs.contains(&"memory".to_string()));
        assert!(report.legacy_dirs.contains(&"memory_compaction".to_string()));
        assert!(report.legacy_not_model_visible);
    }

    #[test]
    fn write_contract_report_creates_file() {
        let dir = tempfile::tempdir().unwrap();
        let audit = audit_runtime_root(dir.path()).unwrap();
        let output = dir.path().join("report.json");
        let report = write_contract_report(&audit, &output).unwrap();
        assert!(output.exists());
        assert!(report.all_manifests_present);
    }
}
