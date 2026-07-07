use std::fs;
use std::path::Path;

use chrono::Utc;
use serde::{Deserialize, Serialize};

use super::curator::{
    SkillCuratorInput, SkillCuratorMode, SkillCuratorReport, SkillEvolutionCurator,
    SkillLedgerReviewInput, SkillLifecyclePolicyInput,
};
use super::index::{CompactSkillIndex, SkillIndex};
use super::ledger::SkillUsageLedger;
use super::lifecycle::{
    archive, explicit_delete_tombstone, pin, restore, unpin, SkillLifecycleRecord,
};
use super::snapshot::SkillSnapshotStore;
use super::source_refs::{summarize_source_refs, SkillSourceSummary};
use super::store::SkillStore;
use super::types::{SkillMetadata, SkillSourceRef, SkillUsageEvent, SkillUsageEventKind};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillCommandResult<T> {
    pub value: T,
    pub provenance_refs: Vec<String>,
    pub audit_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillDetail {
    pub metadata: SkillMetadata,
    pub body: String,
    pub source_summary: SkillSourceSummary,
    pub ledger_event_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillMutationResult {
    pub metadata: SkillMetadata,
    pub ledger_event_id: Option<String>,
    pub lifecycle_action: String,
}

pub fn list_skill_activity(
    data_dir: impl AsRef<Path>,
) -> Result<SkillCommandResult<CompactSkillIndex>, String> {
    let data_dir = data_dir.as_ref();
    let index = SkillIndex::new(data_dir)
        .write_compact_index()
        .map_err(|err| err.to_string())?;
    Ok(SkillCommandResult {
        provenance_refs: vec![format!(
            "skill_index:{}",
            data_dir
                .join("memory")
                .join("skills")
                .join("index.json")
                .display()
        )],
        audit_refs: Vec::new(),
        value: index,
    })
}

pub fn get_skill_detail(
    data_dir: impl AsRef<Path>,
    slug: &str,
) -> Result<SkillCommandResult<SkillDetail>, String> {
    let data_dir = data_dir.as_ref();
    let store = SkillStore::new(data_dir);
    let metadata = store
        .read_metadata(slug)
        .map_err(|err| err.to_string())?
        .ok_or_else(|| format!("skill metadata not found: {slug}"))?;
    let body = store.read_skill_body(slug).map_err(|err| err.to_string())?;
    let ledger = usage_ledger(data_dir);
    let ledger_event_count = ledger.read_all()?.len();
    let source_summary = summarize_source_refs(metadata.source_refs.clone());
    Ok(SkillCommandResult {
        provenance_refs: detail_refs(&metadata, ledger.path()),
        audit_refs: Vec::new(),
        value: SkillDetail {
            metadata,
            body,
            source_summary,
            ledger_event_count,
        },
    })
}

pub fn pin_skill(
    data_dir: impl AsRef<Path>,
    slug: &str,
) -> Result<SkillCommandResult<SkillMutationResult>, String> {
    mutate_lifecycle(data_dir, slug, "pin", |record| {
        let (next, audit, event) = pin(record, "skill_lifecycle_command");
        Ok((next, audit.action, Some(event)))
    })
}

pub fn unpin_skill(
    data_dir: impl AsRef<Path>,
    slug: &str,
) -> Result<SkillCommandResult<SkillMutationResult>, String> {
    mutate_lifecycle(data_dir, slug, "unpin", |record| {
        let (next, audit) = unpin(record, "skill_lifecycle_command");
        Ok((next, audit.action, None))
    })
}

pub fn archive_skill(
    data_dir: impl AsRef<Path>,
    slug: &str,
) -> Result<SkillCommandResult<SkillMutationResult>, String> {
    mutate_lifecycle(data_dir, slug, "archive", |record| {
        let (next, audit, event) = archive(
            record,
            "skill_lifecycle_command",
            vec![format!("skill:{slug}")],
        )?;
        Ok((next, audit.action, Some(event)))
    })
}

pub fn restore_skill(
    data_dir: impl AsRef<Path>,
    slug: &str,
) -> Result<SkillCommandResult<SkillMutationResult>, String> {
    mutate_lifecycle(data_dir, slug, "restore", |record| {
        let (next, audit, event) = restore(
            record,
            "skill_lifecycle_command",
            vec![format!("skill:{slug}")],
        )?;
        Ok((next, audit.action, Some(event)))
    })
}

pub fn delete_skill_explicit(
    data_dir: impl AsRef<Path>,
    slug: &str,
    reason_ref: &str,
) -> Result<SkillCommandResult<SkillMutationResult>, String> {
    mutate_lifecycle(data_dir, slug, "explicit_delete_tombstone", |record| {
        let (next, audit) =
            explicit_delete_tombstone(record, reason_ref, "skill_lifecycle_command");
        let mut event = SkillUsageEvent::new(slug, SkillUsageEventKind::Archived);
        event.note = Some(format!("explicit_delete_tombstone:{reason_ref}"));
        Ok((next, audit.action, Some(event)))
    })
}

pub fn rollback_skill_library(
    data_dir: impl AsRef<Path>,
    snapshot_id: &str,
) -> Result<SkillCommandResult<SkillCuratorReport>, String> {
    let data_dir = data_dir.as_ref();
    let ledger = usage_ledger(data_dir);
    let snapshot_store = SkillSnapshotStore::new(data_dir, ledger);
    let manifest = snapshot_store.rollback(snapshot_id, "skill_lifecycle_command")?;
    let report = default_curator(data_dir, SkillCuratorMode::Review)?;
    Ok(SkillCommandResult {
        provenance_refs: vec![format!("snapshot:{}", manifest.snapshot_id)],
        audit_refs: vec![format!("snapshot_manifest:{}", manifest.snapshot_path)],
        value: report,
    })
}

pub fn run_skill_curator_dry_run(
    data_dir: impl AsRef<Path>,
) -> Result<SkillCommandResult<SkillCuratorReport>, String> {
    let data_dir = data_dir.as_ref();
    let report = default_curator(data_dir, SkillCuratorMode::DryRun)?;
    Ok(SkillCommandResult {
        provenance_refs: vec![format!("skill_curator_run:{}", report.run_id)],
        audit_refs: Vec::new(),
        value: report,
    })
}

pub fn apply_skill_curator_review(
    data_dir: impl AsRef<Path>,
) -> Result<SkillCommandResult<SkillCuratorReport>, String> {
    let data_dir = data_dir.as_ref();
    let report = default_curator(data_dir, SkillCuratorMode::Apply)?;
    Ok(SkillCommandResult {
        provenance_refs: vec![format!("skill_curator_run:{}", report.run_id)],
        audit_refs: report
            .applied_event_ids
            .iter()
            .map(|event_id| format!("ledger_event:{event_id}"))
            .collect(),
        value: report,
    })
}

fn mutate_lifecycle<F>(
    data_dir: impl AsRef<Path>,
    slug: &str,
    command_name: &str,
    action: F,
) -> Result<SkillCommandResult<SkillMutationResult>, String>
where
    F: FnOnce(
        &SkillLifecycleRecord,
    ) -> Result<(SkillLifecycleRecord, String, Option<SkillUsageEvent>), String>,
{
    let data_dir = data_dir.as_ref();
    let store = SkillStore::new(data_dir);
    let mut metadata = store
        .read_metadata(slug)
        .map_err(|err| err.to_string())?
        .ok_or_else(|| format!("skill metadata not found: {slug}"))?;
    let record = record_from_metadata(&metadata);
    let (next, lifecycle_action, event) = action(&record)?;
    apply_record_to_metadata(&mut metadata, &next);
    write_metadata(
        &store.metadata_path(slug).map_err(|err| err.to_string())?,
        &metadata,
    )?;
    let ledger = usage_ledger(data_dir);
    let ledger_event_id = if let Some(event) = event {
        let event_id = event.event_id.clone();
        ledger.append(&event)?;
        Some(event_id)
    } else {
        None
    };
    let _ = SkillIndex::new(data_dir).write_compact_index();
    Ok(SkillCommandResult {
        provenance_refs: detail_refs(&metadata, ledger.path()),
        audit_refs: ledger_event_id
            .iter()
            .map(|event_id| format!("ledger_event:{event_id}"))
            .chain(std::iter::once(format!("command:{command_name}")))
            .collect(),
        value: SkillMutationResult {
            metadata,
            ledger_event_id,
            lifecycle_action,
        },
    })
}

fn default_curator(data_dir: &Path, mode: SkillCuratorMode) -> Result<SkillCuratorReport, String> {
    let source_summaries = source_summaries(data_dir)?;
    let input = SkillCuratorInput {
        mode,
        actor: "skill_lifecycle_command".to_string(),
        run_id: format!("skill-command-{}", Utc::now().format("%Y%m%dT%H%M%SZ")),
        lifecycle_policy: SkillLifecyclePolicyInput {
            stale_after_days: None,
            archive_after_days: None,
        },
        ledger_review: SkillLedgerReviewInput {
            rejection_threshold: 2,
            consecutive_error_threshold: 3,
            high_tool_call_threshold: 20,
            stale_after_days: None,
        },
        source_summaries,
    };
    SkillEvolutionCurator::new(data_dir).run(input)
}

fn source_summaries(data_dir: &Path) -> Result<Vec<SkillSourceSummary>, String> {
    let store = SkillStore::new(data_dir);
    let mut summaries = Vec::new();
    for entry in store.list_entries().map_err(|err| err.to_string())? {
        if let Some(metadata) = store
            .read_metadata(&entry.slug)
            .map_err(|err| err.to_string())?
        {
            summaries.push(summarize_source_refs(metadata.source_refs));
        }
    }
    Ok(summaries)
}

fn record_from_metadata(metadata: &SkillMetadata) -> SkillLifecycleRecord {
    SkillLifecycleRecord {
        skill_id: metadata.skill_id.as_str().to_string(),
        lifecycle: metadata.lifecycle,
        pinned: metadata.pinned,
        superseded_by: metadata
            .superseded_by
            .as_ref()
            .map(|skill_id| skill_id.as_str().to_string()),
        invalid_reason_ref: None,
        updated_at: Utc::now(),
        updated_by: "metadata".to_string(),
        tombstone_ref: None,
    }
}

fn apply_record_to_metadata(metadata: &mut SkillMetadata, record: &SkillLifecycleRecord) {
    metadata.lifecycle = record.lifecycle;
    metadata.pinned = record.pinned;
    metadata.updated_at = record.updated_at.to_rfc3339();
    metadata.superseded_by = record
        .superseded_by
        .as_ref()
        .map(|value| super::types::SkillId::new(value.clone()));
}

fn write_metadata(path: &Path, metadata: &SkillMetadata) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(metadata)
        .map_err(|err| format!("failed to serialize metadata: {err}"))?;
    fs::write(path, bytes).map_err(|err| format!("failed to write metadata: {err}"))
}

fn usage_ledger(data_dir: &Path) -> SkillUsageLedger {
    SkillUsageLedger::new(data_dir.join("memory").join("skills").join("usage.jsonl"))
}

fn detail_refs(metadata: &SkillMetadata, ledger_path: &Path) -> Vec<String> {
    let mut refs = vec![
        format!("skill:{}", metadata.skill_id.as_str()),
        format!("path:{}", metadata.relative_path),
        format!("ledger:{}", ledger_path.display()),
    ];
    refs.extend(source_ref_strings(&metadata.source_refs));
    refs
}

fn source_ref_strings(source_refs: &[SkillSourceRef]) -> Vec<String> {
    source_refs
        .iter()
        .map(|source_ref| {
            format!(
                "{}:{}:{:?}",
                source_ref.source_kind, source_ref.source_ref, source_ref.status
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::store::{SkillStore, SkillWriteRequest};
    use super::super::types::SkillLifecycle;
    use super::*;

    fn write_fixture_skill(data_dir: &Path) {
        SkillStore::new(data_dir)
            .write_skill(SkillWriteRequest {
                slug: "build-check".to_string(),
                body: "# Build\n\n## Trigger\n\nx\n\n## Procedure\n\ny\n".to_string(),
                source_refs: Vec::new(),
            })
            .unwrap();
    }

    #[test]
    fn commands_list_detail_and_mutate_with_refs() {
        let tmp = tempfile::tempdir().unwrap();
        write_fixture_skill(tmp.path());

        let list = list_skill_activity(tmp.path()).unwrap();
        assert_eq!(list.value.entries.len(), 1);
        assert!(list
            .provenance_refs
            .iter()
            .any(|value| value.contains("index")));

        let detail = get_skill_detail(tmp.path(), "build-check").unwrap();
        assert!(detail.value.body.contains("Procedure"));
        assert!(detail
            .provenance_refs
            .iter()
            .any(|value| value.starts_with("skill:")));

        let pinned = pin_skill(tmp.path(), "build-check").unwrap();
        assert!(pinned.value.metadata.pinned);
        assert!(pinned.value.ledger_event_id.is_some());

        let archived = archive_skill(tmp.path(), "build-check");
        assert!(archived.is_err(), "pinned skills cannot be archived");

        let unpinned = unpin_skill(tmp.path(), "build-check").unwrap();
        assert!(!unpinned.value.metadata.pinned);

        let archived = archive_skill(tmp.path(), "build-check").unwrap();
        assert_eq!(archived.value.metadata.lifecycle, SkillLifecycle::Archived);
        assert!(archived
            .audit_refs
            .iter()
            .any(|value| value.contains("ledger_event")));

        let restored = restore_skill(tmp.path(), "build-check").unwrap();
        assert_eq!(restored.value.metadata.lifecycle, SkillLifecycle::Active);
    }

    #[test]
    fn explicit_delete_is_tombstone_not_physical_delete() {
        let tmp = tempfile::tempdir().unwrap();
        write_fixture_skill(tmp.path());
        let skill_path = tmp
            .path()
            .join("memory")
            .join("skills")
            .join("build-check")
            .join("SKILL.md");

        let deleted = delete_skill_explicit(tmp.path(), "build-check", "user-request:1").unwrap();

        assert_eq!(deleted.value.metadata.lifecycle, SkillLifecycle::Archived);
        assert!(skill_path.exists());
        assert!(deleted.value.ledger_event_id.is_some());
    }

    #[test]
    fn curator_commands_return_provenance_and_apply_audits() {
        let tmp = tempfile::tempdir().unwrap();
        write_fixture_skill(tmp.path());

        let dry_run = run_skill_curator_dry_run(tmp.path()).unwrap();
        assert_eq!(dry_run.value.mode, SkillCuratorMode::DryRun);
        assert!(!dry_run.value.wrote_state);
        assert!(dry_run
            .provenance_refs
            .iter()
            .any(|value| value.starts_with("skill_curator_run:")));

        let apply = apply_skill_curator_review(tmp.path()).unwrap();
        assert_eq!(apply.value.mode, SkillCuratorMode::Apply);
    }
}
