use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::dedupe::{
    build_merge_proposals, find_dedupe_candidates, FixtureSkillMergeAdapter, SkillDedupeCandidate,
    SkillMergeProposal,
};
use super::index::{CompactSkillIndex, SkillIndex};
use super::ledger::{
    review_triggers_from_events, SkillLedgerReviewConfig, SkillReviewTrigger, SkillUsageLedger,
};
use super::lifecycle::{
    archive, evaluate_policy, mark_stale, SkillLifecyclePolicy, SkillLifecyclePolicyAction,
    SkillLifecycleRecord,
};
use super::source_refs::SkillSourceSummary;
use super::store::SkillStore;
use super::types::{SkillLifecycle, SkillUsageEvent, SkillUsageEventKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillCuratorMode {
    DryRun,
    Review,
    Apply,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillCuratorInput {
    pub mode: SkillCuratorMode,
    pub actor: String,
    pub run_id: String,
    pub lifecycle_policy: SkillLifecyclePolicyInput,
    pub ledger_review: SkillLedgerReviewInput,
    pub source_summaries: Vec<SkillSourceSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillLifecyclePolicyInput {
    pub stale_after_days: Option<i64>,
    pub archive_after_days: Option<i64>,
}

impl From<SkillLifecyclePolicyInput> for SkillLifecyclePolicy {
    fn from(value: SkillLifecyclePolicyInput) -> Self {
        Self {
            stale_after_days: value.stale_after_days,
            archive_after_days: value.archive_after_days,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillLedgerReviewInput {
    pub rejection_threshold: usize,
    pub consecutive_error_threshold: usize,
    pub high_tool_call_threshold: u32,
    pub stale_after_days: Option<i64>,
}

impl From<SkillLedgerReviewInput> for SkillLedgerReviewConfig {
    fn from(value: SkillLedgerReviewInput) -> Self {
        Self {
            rejection_threshold: value.rejection_threshold,
            consecutive_error_threshold: value.consecutive_error_threshold,
            high_tool_call_threshold: value.high_tool_call_threshold,
            stale_after_days: value.stale_after_days,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillCuratorReport {
    pub run_id: String,
    pub mode: SkillCuratorMode,
    pub generated_at: DateTime<Utc>,
    pub index: CompactSkillIndex,
    pub review_triggers: Vec<SkillReviewTrigger>,
    pub lifecycle_actions: Vec<SkillCuratorLifecycleAction>,
    pub dedupe_candidates: Vec<SkillDedupeCandidate>,
    pub merge_proposals: Vec<SkillMergeProposal>,
    pub source_summaries: Vec<SkillSourceSummary>,
    pub applied_event_ids: Vec<String>,
    pub wrote_state: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillCuratorLifecycleAction {
    pub skill_id: String,
    pub action: String,
    pub evidence_refs: Vec<String>,
}

pub struct SkillEvolutionCurator {
    data_dir: std::path::PathBuf,
}

impl SkillEvolutionCurator {
    pub fn new(data_dir: impl Into<std::path::PathBuf>) -> Self {
        Self {
            data_dir: data_dir.into(),
        }
    }

    pub fn run(&self, input: SkillCuratorInput) -> Result<SkillCuratorReport, String> {
        let store = SkillStore::new(&self.data_dir);
        let index = SkillIndex::new(&self.data_dir)
            .rebuild()
            .map_err(|err| err.to_string())?;
        let ledger = SkillUsageLedger::new(store.runtime_root().join("usage.jsonl"));
        let events = ledger.read_all()?;
        let review_triggers =
            review_triggers_from_events(&events, &input.ledger_review.clone().into());
        let lifecycle_actions = lifecycle_actions_from_index(
            &index,
            &events,
            &input.lifecycle_policy.clone().into(),
            Utc::now(),
        );
        let dedupe_candidates = find_dedupe_candidates(&index.entries);
        let merge_proposals = build_merge_proposals(&dedupe_candidates, &FixtureSkillMergeAdapter)?;

        let mut applied_event_ids = Vec::new();
        if input.mode == SkillCuratorMode::Apply {
            for action in &lifecycle_actions {
                let record = SkillLifecycleRecord {
                    skill_id: action.skill_id.clone(),
                    lifecycle: match action.action.as_str() {
                        "archive" => SkillLifecycle::Stale,
                        _ => SkillLifecycle::Active,
                    },
                    pinned: false,
                    superseded_by: None,
                    invalid_reason_ref: None,
                    updated_at: Utc::now(),
                    updated_by: input.actor.clone(),
                    tombstone_ref: None,
                };
                let event = match action.action.as_str() {
                    "archive" => archive(&record, &input.actor, action.evidence_refs.clone())
                        .map(|(_, _, event)| event)?,
                    "mark_stale" => {
                        let (_, _) =
                            mark_stale(&record, &input.actor, action.evidence_refs.clone())?;
                        let mut event =
                            SkillUsageEvent::new(&action.skill_id, SkillUsageEventKind::Viewed);
                        event.note = Some(format!("actor:{}", input.actor));
                        event.source_refs = action
                            .evidence_refs
                            .iter()
                            .map(|source_ref| {
                                super::ledger::string_source_ref("evidence", source_ref.clone())
                            })
                            .collect();
                        event
                    }
                    _ => continue,
                };
                let event_id = event.event_id.clone();
                ledger.append(&event)?;
                applied_event_ids.push(event_id);
            }
        }

        Ok(SkillCuratorReport {
            run_id: input.run_id,
            mode: input.mode,
            generated_at: Utc::now(),
            index,
            review_triggers,
            lifecycle_actions,
            dedupe_candidates,
            merge_proposals,
            source_summaries: input.source_summaries,
            wrote_state: input.mode == SkillCuratorMode::Apply,
            applied_event_ids,
        })
    }
}

fn lifecycle_actions_from_index(
    index: &CompactSkillIndex,
    events: &[SkillUsageEvent],
    policy: &SkillLifecyclePolicy,
    now: DateTime<Utc>,
) -> Vec<SkillCuratorLifecycleAction> {
    index
        .entries
        .iter()
        .filter_map(|entry| {
            let lifecycle = entry.lifecycle;
            let record = SkillLifecycleRecord {
                skill_id: entry.skill_id.as_str().to_string(),
                lifecycle,
                pinned: entry.pinned,
                superseded_by: None,
                invalid_reason_ref: None,
                updated_at: now,
                updated_by: "index".to_string(),
                tombstone_ref: None,
            };
            match evaluate_policy(&record, events, policy, now) {
                SkillLifecyclePolicyAction::None => None,
                SkillLifecyclePolicyAction::MarkStale { evidence_refs } => {
                    Some(SkillCuratorLifecycleAction {
                        skill_id: entry.skill_id.as_str().to_string(),
                        action: "mark_stale".to_string(),
                        evidence_refs,
                    })
                }
                SkillLifecyclePolicyAction::Archive { evidence_refs } => {
                    Some(SkillCuratorLifecycleAction {
                        skill_id: entry.skill_id.as_str().to_string(),
                        action: "archive".to_string(),
                        evidence_refs,
                    })
                }
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::super::store::{SkillStore, SkillWriteRequest};
    use super::super::types::SkillUsageEvent;
    use super::*;

    fn input(mode: SkillCuratorMode) -> SkillCuratorInput {
        SkillCuratorInput {
            mode,
            actor: "test".to_string(),
            run_id: "run-curator-1".to_string(),
            lifecycle_policy: SkillLifecyclePolicyInput {
                stale_after_days: Some(7),
                archive_after_days: Some(30),
            },
            ledger_review: SkillLedgerReviewInput {
                rejection_threshold: 2,
                consecutive_error_threshold: 3,
                high_tool_call_threshold: 20,
                stale_after_days: None,
            },
            source_summaries: Vec::new(),
        }
    }

    #[test]
    fn dry_run_reports_without_writing_ledger() {
        let temp = tempfile::tempdir().unwrap();
        let store = SkillStore::new(temp.path());
        store
            .write_skill(SkillWriteRequest {
                slug: "build-check".to_string(),
                body: "# Build\n\nRun checks.".to_string(),
                source_refs: Vec::new(),
            })
            .unwrap();
        let ledger = SkillUsageLedger::new(store.runtime_root().join("usage.jsonl"));
        let mut used = SkillUsageEvent::new("build-check", SkillUsageEventKind::Used);
        used.timestamp = (Utc::now() - Duration::days(10)).to_rfc3339();
        ledger.append(&used).unwrap();
        let before = ledger.cursor().unwrap().line_count;

        let report = SkillEvolutionCurator::new(temp.path())
            .run(input(SkillCuratorMode::DryRun))
            .unwrap();

        assert!(!report.wrote_state);
        assert_eq!(ledger.cursor().unwrap().line_count, before);
        assert_eq!(report.lifecycle_actions.len(), 1);
    }

    #[test]
    fn apply_appends_mechanical_lifecycle_events() {
        let temp = tempfile::tempdir().unwrap();
        let store = SkillStore::new(temp.path());
        store
            .write_skill(SkillWriteRequest {
                slug: "build-check".to_string(),
                body: "# Build\n\nRun checks.".to_string(),
                source_refs: Vec::new(),
            })
            .unwrap();
        let ledger = SkillUsageLedger::new(store.runtime_root().join("usage.jsonl"));
        let mut used = SkillUsageEvent::new("build-check", SkillUsageEventKind::Used);
        used.timestamp = (Utc::now() - Duration::days(10)).to_rfc3339();
        ledger.append(&used).unwrap();

        let report = SkillEvolutionCurator::new(temp.path())
            .run(input(SkillCuratorMode::Apply))
            .unwrap();

        assert!(report.wrote_state);
        assert_eq!(report.applied_event_ids.len(), 1);
        assert_eq!(ledger.read_all().unwrap().len(), 2);
    }
}
