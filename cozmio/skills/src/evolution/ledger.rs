use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::schemas::SKILL_USAGE_EVENT_SCHEMA_VERSION;
use super::types::{
    SkillId, SkillMechanicalDetails, SkillSourceRef, SkillSourceStatus, SkillUsageEvent,
    SkillUsageEventKind,
};

impl SkillUsageEvent {
    pub fn new(skill_id: impl Into<String>, event_kind: SkillUsageEventKind) -> Self {
        Self {
            event_id: Uuid::new_v4().to_string(),
            timestamp: Utc::now().to_rfc3339(),
            skill_id: SkillId::new(skill_id.into()),
            event_kind,
            run_ref: None,
            source_refs: Vec::new(),
            mechanical_details: SkillMechanicalDetails::default(),
            note: None,
            schema_version: SKILL_USAGE_EVENT_SCHEMA_VERSION,
        }
    }

    pub fn rollback(skill_id: impl Into<String>, snapshot_id: impl Into<String>) -> Self {
        let snapshot_id = snapshot_id.into();
        let mut event = Self::new(skill_id, SkillUsageEventKind::RolledBack);
        event.source_refs = vec![string_source_ref(
            "snapshot",
            format!("snapshot:{snapshot_id}"),
        )];
        event.note = Some("library state restored from retained snapshot".to_string());
        event
    }

    pub fn restored(skill_id: impl Into<String>, ref_id: impl Into<String>) -> Self {
        let ref_id = ref_id.into();
        let mut event = Self::new(skill_id, SkillUsageEventKind::Restored);
        event.source_refs = vec![string_source_ref("ref", ref_id)];
        event
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillLedgerCursor {
    pub path: String,
    pub line_count: usize,
    pub byte_cursor: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SkillReviewTriggerKind {
    Correction,
    RejectionStreak,
    ErrorStreak,
    HighToolCallCount,
    ExplicitApproval,
    StaleUsage,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillReviewTrigger {
    pub kind: SkillReviewTriggerKind,
    pub skill_id: String,
    pub evidence_refs: Vec<String>,
    pub explanation: String,
}

#[derive(Debug, Clone)]
pub struct SkillUsageLedger {
    path: PathBuf,
}

impl SkillUsageLedger {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn append(&self, event: &SkillUsageEvent) -> Result<SkillLedgerCursor, String> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("failed to create ledger directory: {err}"))?;
        }

        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .map_err(|err| format!("failed to open ledger append handle: {err}"))?;
        serde_json::to_writer(&mut file, event)
            .map_err(|err| format!("failed to serialize ledger event: {err}"))?;
        file.write_all(b"\n")
            .map_err(|err| format!("failed to terminate ledger event line: {err}"))?;
        file.flush()
            .map_err(|err| format!("failed to flush ledger event: {err}"))?;
        self.cursor()
    }

    pub fn append_rollback(
        &self,
        skill_id: impl Into<String>,
        snapshot_id: impl Into<String>,
    ) -> Result<SkillLedgerCursor, String> {
        self.append(&SkillUsageEvent::rollback(skill_id, snapshot_id))
    }

    pub fn read_all(&self) -> Result<Vec<SkillUsageEvent>, String> {
        if !self.path.exists() {
            return Ok(Vec::new());
        }
        let file = fs::File::open(&self.path)
            .map_err(|err| format!("failed to open ledger for read: {err}"))?;
        let reader = BufReader::new(file);
        let mut events = Vec::new();
        for (line_index, line) in reader.lines().enumerate() {
            let line = line.map_err(|err| format!("failed to read ledger line: {err}"))?;
            if line.trim().is_empty() {
                continue;
            }
            let event: SkillUsageEvent = serde_json::from_str(&line)
                .map_err(|err| format!("invalid ledger JSONL at line {}: {err}", line_index + 1))?;
            events.push(event);
        }
        Ok(events)
    }

    pub fn cursor(&self) -> Result<SkillLedgerCursor, String> {
        let byte_cursor = fs::metadata(&self.path).map(|m| m.len()).unwrap_or(0);
        let line_count = self.read_all()?.len();
        Ok(SkillLedgerCursor {
            path: self.path.display().to_string(),
            line_count,
            byte_cursor,
        })
    }

    pub fn review_triggers(
        &self,
        config: &SkillLedgerReviewConfig,
    ) -> Result<Vec<SkillReviewTrigger>, String> {
        Ok(review_triggers_from_events(&self.read_all()?, config))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillLedgerReviewConfig {
    pub rejection_threshold: usize,
    pub consecutive_error_threshold: usize,
    pub high_tool_call_threshold: u32,
    pub stale_after_days: Option<i64>,
}

impl Default for SkillLedgerReviewConfig {
    fn default() -> Self {
        Self {
            rejection_threshold: 2,
            consecutive_error_threshold: 3,
            high_tool_call_threshold: 20,
            stale_after_days: None,
        }
    }
}

pub fn review_triggers_from_events(
    events: &[SkillUsageEvent],
    config: &SkillLedgerReviewConfig,
) -> Vec<SkillReviewTrigger> {
    let mut triggers = Vec::new();
    let mut sorted = events.to_vec();
    sorted.sort_by_key(|event| event.timestamp.clone());

    let mut by_skill: std::collections::BTreeMap<String, Vec<SkillUsageEvent>> =
        std::collections::BTreeMap::new();
    for event in sorted {
        by_skill
            .entry(event.skill_id.as_str().to_string())
            .or_default()
            .push(event);
    }

    for (skill_id, skill_events) in by_skill {
        for event in skill_events
            .iter()
            .filter(|event| event.event_kind == SkillUsageEventKind::Corrected)
        {
            triggers.push(SkillReviewTrigger {
                kind: SkillReviewTriggerKind::Correction,
                skill_id: skill_id.clone(),
                evidence_refs: vec![event.event_id.clone()],
                explanation: "correction evidence queues patch review with explicit refs"
                    .to_string(),
            });
        }

        let rejected: Vec<String> = skill_events
            .iter()
            .filter(|event| event.event_kind == SkillUsageEventKind::UserRejected)
            .map(|event| event.event_id.clone())
            .collect();
        if rejected.len() >= config.rejection_threshold {
            triggers.push(SkillReviewTrigger {
                kind: SkillReviewTriggerKind::RejectionStreak,
                skill_id: skill_id.clone(),
                evidence_refs: rejected,
                explanation:
                    "explicit rejection count queues curator review; silence is not approval"
                        .to_string(),
            });
        }

        let mut consecutive_errors = Vec::new();
        for event in &skill_events {
            match event.event_kind {
                SkillUsageEventKind::Errored => consecutive_errors.push(event.event_id.clone()),
                SkillUsageEventKind::Completed | SkillUsageEventKind::Corrected => {
                    consecutive_errors.clear()
                }
                _ => {}
            }
        }
        if consecutive_errors.len() >= config.consecutive_error_threshold {
            triggers.push(SkillReviewTrigger {
                kind: SkillReviewTriggerKind::ErrorStreak,
                skill_id: skill_id.clone(),
                evidence_refs: consecutive_errors,
                explanation:
                    "mechanical error streak queues review without creating a broken state"
                        .to_string(),
            });
        }

        for event in &skill_events {
            if event.mechanical_details.tool_call_count.unwrap_or(0)
                > u64::from(config.high_tool_call_threshold)
            {
                triggers.push(SkillReviewTrigger {
                    kind: SkillReviewTriggerKind::HighToolCallCount,
                    skill_id: skill_id.clone(),
                    evidence_refs: vec![event.event_id.clone()],
                    explanation:
                        "tool call count is cost evidence only, not proof the skill is bad"
                            .to_string(),
                });
            }
        }

        for event in skill_events
            .iter()
            .filter(|event| event.event_kind == SkillUsageEventKind::UserApproved)
        {
            triggers.push(SkillReviewTrigger {
                kind: SkillReviewTriggerKind::ExplicitApproval,
                skill_id: skill_id.clone(),
                evidence_refs: vec![event.event_id.clone()],
                explanation: "explicit approval is review evidence without a hidden score"
                    .to_string(),
            });
        }

        if let Some(days) = config.stale_after_days {
            let last_used = skill_events
                .iter()
                .filter(|event| event.event_kind == SkillUsageEventKind::Used)
                .filter_map(|event| chrono::DateTime::parse_from_rfc3339(&event.timestamp).ok())
                .map(|event| event.with_timezone(&Utc))
                .max();
            if let Some(last_used) = last_used {
                if Utc::now().signed_duration_since(last_used).num_days() >= days {
                    triggers.push(SkillReviewTrigger {
                        kind: SkillReviewTriggerKind::StaleUsage,
                        skill_id: skill_id.clone(),
                        evidence_refs: Vec::new(),
                        explanation:
                            "configured elapsed time since last use can propose stale/archive review"
                                .to_string(),
                    });
                }
            }
        }
    }

    triggers
}

pub fn string_source_ref(source_kind: &str, source_ref: impl Into<String>) -> SkillSourceRef {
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

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;

    #[test]
    fn ledger_appends_jsonl_without_rewriting() {
        let tmp = tempfile::tempdir().unwrap();
        let ledger = SkillUsageLedger::new(tmp.path().join("usage.jsonl"));

        let first = SkillUsageEvent::new("skill-a", SkillUsageEventKind::Matched);
        let second = SkillUsageEvent::new("skill-a", SkillUsageEventKind::Used);

        let cursor_one = ledger.append(&first).unwrap();
        let cursor_two = ledger.append(&second).unwrap();

        assert_eq!(cursor_one.line_count, 1);
        assert_eq!(cursor_two.line_count, 2);
        assert!(cursor_two.byte_cursor > cursor_one.byte_cursor);
        assert_eq!(
            ledger.read_all().unwrap()[0].event_kind,
            SkillUsageEventKind::Matched
        );
    }

    #[test]
    fn rollback_event_increases_line_count() {
        let tmp = tempfile::tempdir().unwrap();
        let ledger = SkillUsageLedger::new(tmp.path().join("usage.jsonl"));
        ledger
            .append(&SkillUsageEvent::new("skill-a", SkillUsageEventKind::Used))
            .unwrap();
        let before = ledger.cursor().unwrap();

        let after = ledger.append_rollback("skill-a", "snapshot-1").unwrap();

        assert_eq!(after.line_count, before.line_count + 1);
        let events = ledger.read_all().unwrap();
        assert_eq!(
            events.last().unwrap().event_kind,
            SkillUsageEventKind::RolledBack
        );
    }

    #[test]
    fn trigger_table_uses_evidence_without_scores() {
        let now = Utc::now();
        let mut events = Vec::new();
        let mut used = SkillUsageEvent::new("skill-a", SkillUsageEventKind::Used);
        used.timestamp = (now - Duration::days(8)).to_rfc3339();
        used.mechanical_details = SkillMechanicalDetails {
            tool_call_count: Some(25),
            ..SkillMechanicalDetails::default()
        };
        events.push(used);
        events.push(SkillUsageEvent::new(
            "skill-a",
            SkillUsageEventKind::Corrected,
        ));
        events.push(SkillUsageEvent::new(
            "skill-a",
            SkillUsageEventKind::UserRejected,
        ));
        events.push(SkillUsageEvent::new(
            "skill-a",
            SkillUsageEventKind::UserRejected,
        ));
        events.push(SkillUsageEvent::new(
            "skill-b",
            SkillUsageEventKind::Errored,
        ));
        events.push(SkillUsageEvent::new(
            "skill-b",
            SkillUsageEventKind::Errored,
        ));
        events.push(SkillUsageEvent::new(
            "skill-b",
            SkillUsageEventKind::Errored,
        ));

        let triggers = review_triggers_from_events(
            &events,
            &SkillLedgerReviewConfig {
                stale_after_days: Some(7),
                ..SkillLedgerReviewConfig::default()
            },
        );

        assert!(triggers
            .iter()
            .any(|trigger| trigger.kind == SkillReviewTriggerKind::Correction));
        assert!(triggers
            .iter()
            .any(|trigger| trigger.kind == SkillReviewTriggerKind::RejectionStreak));
        assert!(triggers
            .iter()
            .any(|trigger| trigger.kind == SkillReviewTriggerKind::ErrorStreak));
        assert!(triggers
            .iter()
            .any(|trigger| trigger.kind == SkillReviewTriggerKind::HighToolCallCount));
        assert!(triggers
            .iter()
            .any(|trigger| trigger.kind == SkillReviewTriggerKind::StaleUsage));

        let serialized = serde_json::to_string(&triggers).unwrap();
        assert!(!serialized.contains("confidence"));
        assert!(!serialized.contains("quality_score"));
        assert!(!serialized.contains("maturity_score"));
        assert!(!serialized.contains("success_rate"));
    }
}
