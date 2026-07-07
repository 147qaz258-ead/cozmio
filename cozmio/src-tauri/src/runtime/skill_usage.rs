use std::path::{Path, PathBuf};
use std::sync::Arc;

use cozmio_skills::evolution::{
    SkillIndex, SkillMechanicalDetails, SkillSourceRef, SkillSourceStatus, SkillStore,
    SkillUsageEvent, SkillUsageEventKind, SkillUsageLedger,
};
use cozmio_tools::{SkillUsageRecord, SkillUsageRecorder};

#[derive(Debug)]
pub struct RuntimeSkillUsageRecorder {
    data_dir: PathBuf,
}

impl RuntimeSkillUsageRecorder {
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        Self {
            data_dir: data_dir.into(),
        }
    }

    fn ledger(&self) -> SkillUsageLedger {
        SkillUsageLedger::new(
            self.data_dir
                .join("memory")
                .join("skills")
                .join("usage.jsonl"),
        )
    }
}

impl SkillUsageRecorder for RuntimeSkillUsageRecorder {
    fn record_skill_used(&self, record: SkillUsageRecord) -> Result<(), String> {
        let mut event = SkillUsageEvent::new(&record.skill_name, SkillUsageEventKind::Used);
        event.run_ref = record.run_id.as_ref().map(|run_id| format!("run:{run_id}"));
        event.source_refs = source_refs_from_record(&record);
        event.mechanical_details = SkillMechanicalDetails {
            tool_call_count: Some(1),
            retry_count: Some(0),
            duration_ms: None,
            error_count: Some(0),
            changed_file_count: Some(0),
            artifact_refs: Vec::new(),
            user_feedback_ref: None,
            correction_ref: None,
            truncation_status: Some("not_truncated".to_string()),
        };
        event.note = Some(format!(
            "tool=Skill; args_chars={}; content_chars={}",
            record.arguments_chars, record.content_chars
        ));

        let timestamp = event.timestamp.clone();
        self.ledger().append(&event)?;
        if let Err(error) =
            bump_runtime_skill_metadata(&self.data_dir, &record.skill_name, &timestamp)
        {
            log::warn!(
                "skill usage ledger appended but metadata update failed for skill={}: {}",
                record.skill_name,
                error
            );
        }
        Ok(())
    }
}

pub fn install_recall_skill_usage_recorder(data_dir: &Path) {
    cozmio_recall::session::set_runtime_skill_usage_recorder(Arc::new(
        RuntimeSkillUsageRecorder::new(data_dir),
    ));
}

fn source_refs_from_record(record: &SkillUsageRecord) -> Vec<SkillSourceRef> {
    let mut refs = Vec::new();
    if let Some(session_id) = &record.session_id {
        refs.push(string_source_ref(
            "session",
            format!("session:{session_id}"),
        ));
    }
    if let Some(run_id) = &record.run_id {
        refs.push(string_source_ref("run", format!("run:{run_id}")));
    }
    if let Some(tool_use_id) = &record.tool_use_id {
        refs.push(string_source_ref(
            "tool_use",
            format!("tool_use:{tool_use_id}"),
        ));
    }
    refs
}

fn string_source_ref(source_kind: &str, source_ref: impl Into<String>) -> SkillSourceRef {
    SkillSourceRef {
        source_ref: source_ref.into(),
        source_kind: source_kind.to_string(),
        display_path: None,
        timestamp_range: None,
        content_hash: None,
        status: SkillSourceStatus::Available,
        redaction_ref: None,
    }
}

fn bump_runtime_skill_metadata(
    data_dir: &Path,
    skill_name: &str,
    timestamp: &str,
) -> Result<(), String> {
    let store = SkillStore::new(data_dir);
    let Some(mut metadata) = store
        .read_metadata(skill_name)
        .map_err(|error| error.to_string())?
    else {
        return Ok(());
    };

    metadata.use_count = metadata.use_count.saturating_add(1);
    metadata.last_used_at = Some(timestamp.to_string());
    metadata.updated_at = timestamp.to_string();
    let metadata_path = store
        .metadata_path(skill_name)
        .map_err(|error| error.to_string())?;
    let bytes = serde_json::to_vec_pretty(&metadata)
        .map_err(|error| format!("failed to serialize metadata: {error}"))?;
    std::fs::write(&metadata_path, bytes)
        .map_err(|error| format!("failed to write metadata: {error}"))?;
    if let Err(error) = SkillIndex::new(data_dir).write_compact_index() {
        log::warn!(
            "skill compact index refresh failed after usage record: {}",
            error
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cozmio_skills::evolution::{SkillStore, SkillWriteRequest};

    #[test]
    fn records_usage_event_and_updates_runtime_metadata() {
        let temp = tempfile::tempdir().unwrap();
        let store = SkillStore::new(temp.path());
        store
            .write_skill(SkillWriteRequest {
                slug: "daily-build".to_string(),
                body: "# Daily Build\n\nRun focused checks.".to_string(),
                source_refs: Vec::new(),
            })
            .unwrap();

        let recorder = RuntimeSkillUsageRecorder::new(temp.path());
        recorder
            .record_skill_used(SkillUsageRecord {
                skill_name: "daily-build".to_string(),
                session_id: Some("session-1".to_string()),
                run_id: Some("run-1".to_string()),
                tool_use_id: Some("tool-1".to_string()),
                arguments_chars: 11,
                content_chars: 37,
            })
            .unwrap();

        let events = SkillUsageLedger::new(
            temp.path()
                .join("memory")
                .join("skills")
                .join("usage.jsonl"),
        )
        .read_all()
        .unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].skill_id.as_str(), "daily-build");
        assert_eq!(events[0].event_kind, SkillUsageEventKind::Used);
        assert_eq!(events[0].run_ref.as_deref(), Some("run:run-1"));
        assert!(events[0]
            .source_refs
            .iter()
            .any(|source_ref| source_ref.source_kind == "tool_use"));
        assert!(events[0]
            .note
            .as_deref()
            .unwrap_or("")
            .contains("args_chars=11"));

        let metadata = store.read_metadata("daily-build").unwrap().unwrap();
        assert_eq!(metadata.use_count, 1);
        assert!(metadata.last_used_at.is_some());
    }
}
