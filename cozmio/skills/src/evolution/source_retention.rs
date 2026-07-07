use std::fs;
use std::path::{Path, PathBuf};

use chrono::Utc;
use serde::{Deserialize, Serialize};

use super::source_refs::aggregate_source_status;
use super::store::SkillStore;
use super::types::{SkillMetadata, SkillSourceRef, SkillSourceStatus};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceRetentionRefreshReport {
    pub refreshed_at: String,
    pub skill_count: usize,
    pub source_ref_count: usize,
    pub changed_ref_count: usize,
    pub available_count: usize,
    pub missing_count: usize,
    pub redacted_count: usize,
    pub provenance_refs: Vec<String>,
    pub audit_refs: Vec<String>,
}

pub fn refresh_source_retention_status(
    data_dir: impl AsRef<Path>,
) -> Result<SourceRetentionRefreshReport, String> {
    let data_dir = data_dir.as_ref();
    let store = SkillStore::new(data_dir);
    let mut report = SourceRetentionRefreshReport {
        refreshed_at: Utc::now().to_rfc3339(),
        skill_count: 0,
        source_ref_count: 0,
        changed_ref_count: 0,
        available_count: 0,
        missing_count: 0,
        redacted_count: 0,
        provenance_refs: Vec::new(),
        audit_refs: Vec::new(),
    };

    for entry in store.list_entries().map_err(|err| err.to_string())? {
        let Some(mut metadata) = store
            .read_metadata(&entry.slug)
            .map_err(|err| err.to_string())?
        else {
            continue;
        };

        report.skill_count += 1;
        let mut changed = false;
        for source_ref in &mut metadata.source_refs {
            report.source_ref_count += 1;
            let before = source_ref.clone();
            refresh_one_source_ref(data_dir, source_ref);
            if before != *source_ref {
                changed = true;
                report.changed_ref_count += 1;
            }
            match source_ref.status {
                SkillSourceStatus::Available => report.available_count += 1,
                SkillSourceStatus::Missing => report.missing_count += 1,
                SkillSourceStatus::Redacted => report.redacted_count += 1,
                SkillSourceStatus::Mixed => {}
            }
            report.provenance_refs.push(format!(
                "{}:{}:{:?}",
                source_ref.source_kind, source_ref.source_ref, source_ref.status
            ));
        }

        let aggregate = aggregate_source_status(&metadata.source_refs);
        if metadata.source_status != aggregate {
            metadata.source_status = aggregate;
            changed = true;
        }

        if changed {
            metadata.updated_at = Utc::now().to_rfc3339();
            write_metadata(
                &store
                    .metadata_path(&entry.slug)
                    .map_err(|err| err.to_string())?,
                &metadata,
            )?;
            report
                .audit_refs
                .push(format!("metadata:{}", metadata.relative_path));
        }
    }

    Ok(report)
}

fn refresh_one_source_ref(data_dir: &Path, source_ref: &mut SkillSourceRef) {
    if source_ref.redaction_ref.is_some() {
        source_ref.status = SkillSourceStatus::Redacted;
        return;
    }

    let Some(path) = source_path(data_dir, source_ref) else {
        source_ref.status = SkillSourceStatus::Missing;
        return;
    };

    if !path.is_file() {
        source_ref.status = SkillSourceStatus::Missing;
        return;
    }

    source_ref.status = SkillSourceStatus::Available;
    if let Ok(bytes) = fs::read(&path) {
        source_ref.content_hash = Some(format!("sha256:{}", sha256::digest(bytes)));
    }
}

fn source_path(data_dir: &Path, source_ref: &SkillSourceRef) -> Option<PathBuf> {
    let candidate = source_ref
        .display_path
        .as_deref()
        .or_else(|| source_ref.source_ref.strip_prefix("file:"))?;
    let path = Path::new(candidate);
    if path.is_absolute() {
        return Some(path.to_path_buf());
    }
    Some(data_dir.join(path))
}

fn write_metadata(path: &Path, metadata: &SkillMetadata) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(metadata)
        .map_err(|err| format!("failed to serialize metadata: {err}"))?;
    fs::write(path, bytes).map_err(|err| format!("failed to write metadata: {err}"))
}

#[cfg(test)]
mod tests {
    use super::super::store::{SkillStore, SkillWriteRequest};
    use super::super::types::SkillSourceRef;
    use super::*;

    #[test]
    fn refresh_marks_missing_and_redacted_without_deleting_sources() {
        let tmp = tempfile::tempdir().unwrap();
        let evidence_path = tmp.path().join("evidence").join("trace.jsonl");
        fs::create_dir_all(evidence_path.parent().unwrap()).unwrap();
        fs::write(&evidence_path, "{\"event\":1}\n").unwrap();
        SkillStore::new(tmp.path())
            .write_skill(SkillWriteRequest {
                slug: "trace-skill".to_string(),
                body: "# Trace\n\n## Trigger\n\nx\n\n## Procedure\n\ny\n".to_string(),
                source_refs: vec![
                    SkillSourceRef {
                        source_ref: "file:evidence/trace.jsonl".to_string(),
                        source_kind: "trace".to_string(),
                        display_path: None,
                        timestamp_range: None,
                        content_hash: None,
                        status: SkillSourceStatus::Missing,
                        redaction_ref: None,
                    },
                    SkillSourceRef {
                        source_ref: "file:evidence/missing.jsonl".to_string(),
                        source_kind: "trace".to_string(),
                        display_path: None,
                        timestamp_range: None,
                        content_hash: None,
                        status: SkillSourceStatus::Available,
                        redaction_ref: None,
                    },
                    SkillSourceRef {
                        source_ref: "file:evidence/redacted.jsonl".to_string(),
                        source_kind: "trace".to_string(),
                        display_path: None,
                        timestamp_range: None,
                        content_hash: None,
                        status: SkillSourceStatus::Available,
                        redaction_ref: Some("redaction:1".to_string()),
                    },
                ],
            })
            .unwrap();

        let report = refresh_source_retention_status(tmp.path()).unwrap();

        assert_eq!(report.skill_count, 1);
        assert_eq!(report.available_count, 1);
        assert_eq!(report.missing_count, 1);
        assert_eq!(report.redacted_count, 1);
        assert!(
            evidence_path.exists(),
            "refresh must not delete raw evidence"
        );
        let metadata = SkillStore::new(tmp.path())
            .read_metadata("trace-skill")
            .unwrap()
            .unwrap();
        assert_eq!(metadata.source_status, SkillSourceStatus::Mixed);
    }
}
