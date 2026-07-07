use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::ledger::{string_source_ref, SkillUsageLedger};
use super::types::{SkillLifecycle, SkillUsageEvent, SkillUsageEventKind};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillLifecycleRecord {
    pub skill_id: String,
    pub lifecycle: SkillLifecycle,
    pub pinned: bool,
    pub superseded_by: Option<String>,
    pub invalid_reason_ref: Option<String>,
    pub updated_at: DateTime<Utc>,
    pub updated_by: String,
    pub tombstone_ref: Option<String>,
}

impl SkillLifecycleRecord {
    pub fn active(skill_id: impl Into<String>) -> Self {
        Self {
            skill_id: skill_id.into(),
            lifecycle: SkillLifecycle::Active,
            pinned: false,
            superseded_by: None,
            invalid_reason_ref: None,
            updated_at: Utc::now(),
            updated_by: "system".to_string(),
            tombstone_ref: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillLifecycleAudit {
    pub skill_id: String,
    pub from: SkillLifecycle,
    pub to: SkillLifecycle,
    pub pinned: bool,
    pub action: String,
    pub actor: String,
    pub evidence_refs: Vec<String>,
    pub occurred_at: DateTime<Utc>,
}

pub fn activate(
    record: &SkillLifecycleRecord,
    actor: &str,
) -> Result<(SkillLifecycleRecord, SkillLifecycleAudit, SkillUsageEvent), String> {
    transition(
        record,
        SkillLifecycle::Active,
        "activate",
        SkillUsageEventKind::Restored,
        actor,
        Vec::new(),
    )
}

pub fn mark_stale(
    record: &SkillLifecycleRecord,
    actor: &str,
    evidence_refs: Vec<String>,
) -> Result<(SkillLifecycleRecord, SkillLifecycleAudit), String> {
    let (record, audit, _) = transition(
        record,
        SkillLifecycle::Stale,
        "mark_stale",
        SkillUsageEventKind::Viewed,
        actor,
        evidence_refs,
    )?;
    Ok((record, audit))
}

pub fn archive(
    record: &SkillLifecycleRecord,
    actor: &str,
    evidence_refs: Vec<String>,
) -> Result<(SkillLifecycleRecord, SkillLifecycleAudit, SkillUsageEvent), String> {
    if record.pinned {
        return Err("pinned skills are excluded from archival".to_string());
    }
    transition(
        record,
        SkillLifecycle::Archived,
        "archive",
        SkillUsageEventKind::Archived,
        actor,
        evidence_refs,
    )
}

pub fn restore(
    record: &SkillLifecycleRecord,
    actor: &str,
    evidence_refs: Vec<String>,
) -> Result<(SkillLifecycleRecord, SkillLifecycleAudit, SkillUsageEvent), String> {
    transition(
        record,
        SkillLifecycle::Active,
        "restore",
        SkillUsageEventKind::Restored,
        actor,
        evidence_refs,
    )
}

pub fn supersede(
    record: &SkillLifecycleRecord,
    replacement_skill_id: &str,
    actor: &str,
    evidence_refs: Vec<String>,
) -> Result<(SkillLifecycleRecord, SkillLifecycleAudit, SkillUsageEvent), String> {
    let (mut next, audit, event) = transition(
        record,
        SkillLifecycle::Superseded,
        "supersede",
        SkillUsageEventKind::Superseded,
        actor,
        evidence_refs,
    )?;
    next.superseded_by = Some(replacement_skill_id.to_string());
    Ok((next, audit, event))
}

pub fn invalidate(
    record: &SkillLifecycleRecord,
    reason_ref: &str,
    actor: &str,
    evidence_refs: Vec<String>,
) -> Result<(SkillLifecycleRecord, SkillLifecycleAudit), String> {
    let (mut next, audit, _) = transition(
        record,
        SkillLifecycle::Invalid,
        "invalidate",
        SkillUsageEventKind::Errored,
        actor,
        evidence_refs,
    )?;
    next.invalid_reason_ref = Some(reason_ref.to_string());
    Ok((next, audit))
}

pub fn pin(
    record: &SkillLifecycleRecord,
    actor: &str,
) -> (SkillLifecycleRecord, SkillLifecycleAudit, SkillUsageEvent) {
    let mut next = record.clone();
    next.pinned = true;
    next.updated_at = Utc::now();
    next.updated_by = actor.to_string();
    let audit = audit(record, &next, "pin", actor, Vec::new());
    let mut event = SkillUsageEvent::new(&record.skill_id, SkillUsageEventKind::Pinned);
    event.note = Some(format!("actor:{actor}"));
    (next, audit, event)
}

pub fn unpin(
    record: &SkillLifecycleRecord,
    actor: &str,
) -> (SkillLifecycleRecord, SkillLifecycleAudit) {
    let mut next = record.clone();
    next.pinned = false;
    next.updated_at = Utc::now();
    next.updated_by = actor.to_string();
    let audit = audit(record, &next, "unpin", actor, Vec::new());
    (next, audit)
}

pub fn explicit_delete_tombstone(
    record: &SkillLifecycleRecord,
    tombstone_ref: &str,
    actor: &str,
) -> (SkillLifecycleRecord, SkillLifecycleAudit) {
    let mut next = record.clone();
    next.lifecycle = SkillLifecycle::Archived;
    next.tombstone_ref = Some(tombstone_ref.to_string());
    next.updated_at = Utc::now();
    next.updated_by = actor.to_string();
    let audit = audit(
        record,
        &next,
        "explicit_delete_tombstone",
        actor,
        vec![tombstone_ref.to_string()],
    );
    (next, audit)
}

pub fn append_lifecycle_event(
    ledger: &SkillUsageLedger,
    event: &SkillUsageEvent,
) -> Result<(), String> {
    ledger.append(event)?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillLifecyclePolicy {
    pub stale_after_days: Option<i64>,
    pub archive_after_days: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkillLifecyclePolicyAction {
    None,
    MarkStale { evidence_refs: Vec<String> },
    Archive { evidence_refs: Vec<String> },
}

pub fn evaluate_policy(
    record: &SkillLifecycleRecord,
    events: &[SkillUsageEvent],
    policy: &SkillLifecyclePolicy,
    now: DateTime<Utc>,
) -> SkillLifecyclePolicyAction {
    if record.pinned || record.lifecycle == SkillLifecycle::Archived {
        return SkillLifecyclePolicyAction::None;
    }

    let last_used = events
        .iter()
        .filter(|event| {
            event.skill_id.as_str() == record.skill_id
                && event.event_kind == SkillUsageEventKind::Used
        })
        .filter_map(|event| {
            chrono::DateTime::parse_from_rfc3339(&event.timestamp)
                .ok()
                .map(|timestamp| (event, timestamp.with_timezone(&Utc)))
        })
        .max_by_key(|(_, timestamp)| *timestamp);

    let Some((last_used, last_used_timestamp)) = last_used else {
        return SkillLifecyclePolicyAction::None;
    };
    let elapsed_days = now.signed_duration_since(last_used_timestamp).num_days();

    if record.lifecycle == SkillLifecycle::Stale {
        if let Some(days) = policy.archive_after_days {
            if elapsed_days >= days {
                return SkillLifecyclePolicyAction::Archive {
                    evidence_refs: vec![last_used.event_id.clone()],
                };
            }
        }
    }

    if record.lifecycle == SkillLifecycle::Active {
        if let Some(days) = policy.stale_after_days {
            if elapsed_days >= days {
                return SkillLifecyclePolicyAction::MarkStale {
                    evidence_refs: vec![last_used.event_id.clone()],
                };
            }
        }
    }

    SkillLifecyclePolicyAction::None
}

fn transition(
    record: &SkillLifecycleRecord,
    to: SkillLifecycle,
    action: &str,
    event_kind: SkillUsageEventKind,
    actor: &str,
    evidence_refs: Vec<String>,
) -> Result<(SkillLifecycleRecord, SkillLifecycleAudit, SkillUsageEvent), String> {
    validate_transition(record.lifecycle, to)?;
    let mut next = record.clone();
    next.lifecycle = to;
    next.updated_at = Utc::now();
    next.updated_by = actor.to_string();
    let audit = audit(record, &next, action, actor, evidence_refs.clone());
    let mut event = SkillUsageEvent::new(&record.skill_id, event_kind);
    event.note = Some(format!("actor:{actor}"));
    event.source_refs = evidence_refs
        .into_iter()
        .map(|source_ref| string_source_ref("evidence", source_ref))
        .collect();
    Ok((next, audit, event))
}

fn validate_transition(from: SkillLifecycle, to: SkillLifecycle) -> Result<(), String> {
    match (from, to) {
        (SkillLifecycle::Invalid, SkillLifecycle::Active) => {
            Err("invalid skills require explicit validation before activation".to_string())
        }
        (_, _) => Ok(()),
    }
}

fn audit(
    before: &SkillLifecycleRecord,
    after: &SkillLifecycleRecord,
    action: &str,
    actor: &str,
    evidence_refs: Vec<String>,
) -> SkillLifecycleAudit {
    SkillLifecycleAudit {
        skill_id: before.skill_id.clone(),
        from: before.lifecycle,
        to: after.lifecycle,
        pinned: after.pinned,
        action: action.to_string(),
        actor: actor.to_string(),
        evidence_refs,
        occurred_at: Utc::now(),
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;

    #[test]
    fn lifecycle_transition_matrix_covers_allowed_states() {
        let record = SkillLifecycleRecord::active("alpha");

        let (stale, audit) = mark_stale(&record, "test", vec!["event:used".to_string()]).unwrap();
        assert_eq!(stale.lifecycle, SkillLifecycle::Stale);
        assert_eq!(audit.from, SkillLifecycle::Active);
        assert_eq!(audit.to, SkillLifecycle::Stale);

        let (archived, _, event) = archive(&stale, "test", Vec::new()).unwrap();
        assert_eq!(archived.lifecycle, SkillLifecycle::Archived);
        assert_eq!(event.event_kind, SkillUsageEventKind::Archived);

        let (restored, _, event) = restore(&archived, "test", Vec::new()).unwrap();
        assert_eq!(restored.lifecycle, SkillLifecycle::Active);
        assert_eq!(event.event_kind, SkillUsageEventKind::Restored);

        let (superseded, _, event) = supersede(&restored, "beta", "test", Vec::new()).unwrap();
        assert_eq!(superseded.lifecycle, SkillLifecycle::Superseded);
        assert_eq!(superseded.superseded_by, Some("beta".to_string()));
        assert_eq!(event.event_kind, SkillUsageEventKind::Superseded);

        let (invalid, _) =
            invalidate(&restored, "validation-report:1", "test", Vec::new()).unwrap();
        assert_eq!(invalid.lifecycle, SkillLifecycle::Invalid);
        assert_eq!(
            invalid.invalid_reason_ref,
            Some("validation-report:1".to_string())
        );
        assert!(activate(&invalid, "test").is_err());
    }

    #[test]
    fn pinned_is_overlay_and_blocks_archive_policy() {
        let record = SkillLifecycleRecord::active("alpha");
        let (pinned, _, event) = pin(&record, "user");
        assert_eq!(pinned.lifecycle, SkillLifecycle::Active);
        assert!(pinned.pinned);
        assert_eq!(event.event_kind, SkillUsageEventKind::Pinned);
        assert!(archive(&pinned, "policy", Vec::new()).is_err());

        let mut used = SkillUsageEvent::new("alpha", SkillUsageEventKind::Used);
        used.timestamp = (Utc::now() - Duration::days(60)).to_rfc3339();
        let action = evaluate_policy(
            &pinned,
            &[used],
            &SkillLifecyclePolicy {
                stale_after_days: Some(30),
                archive_after_days: Some(45),
            },
            Utc::now(),
        );
        assert_eq!(action, SkillLifecyclePolicyAction::None);
    }

    #[test]
    fn policy_marks_stale_then_archives_without_magic_numbers() {
        let record = SkillLifecycleRecord::active("alpha");
        let mut used = SkillUsageEvent::new("alpha", SkillUsageEventKind::Used);
        used.timestamp = (Utc::now() - Duration::days(10)).to_rfc3339();
        let policy = SkillLifecyclePolicy {
            stale_after_days: Some(7),
            archive_after_days: Some(30),
        };

        assert!(matches!(
            evaluate_policy(&record, &[used.clone()], &policy, Utc::now()),
            SkillLifecyclePolicyAction::MarkStale { .. }
        ));

        let mut stale = record.clone();
        stale.lifecycle = SkillLifecycle::Stale;
        used.timestamp = (Utc::now() - Duration::days(45)).to_rfc3339();
        assert!(matches!(
            evaluate_policy(&stale, &[used], &policy, Utc::now()),
            SkillLifecyclePolicyAction::Archive { .. }
        ));
    }

    #[test]
    fn explicit_delete_creates_tombstone_without_physical_delete() {
        let record = SkillLifecycleRecord::active("alpha");
        let (next, audit) = explicit_delete_tombstone(&record, "tombstone:alpha", "user");

        assert_eq!(next.lifecycle, SkillLifecycle::Archived);
        assert_eq!(next.tombstone_ref, Some("tombstone:alpha".to_string()));
        assert_eq!(audit.action, "explicit_delete_tombstone");
    }

    #[test]
    fn serialized_lifecycle_has_no_forbidden_quality_states_or_scores() {
        let serialized = serde_json::to_string(&SkillLifecycleRecord::active("alpha")).unwrap();
        assert!(!serialized.contains("fresh"));
        assert!(!serialized.contains("verified"));
        assert!(!serialized.contains("trusted"));
        assert!(!serialized.contains("mature"));
        assert!(!serialized.contains("broken"));
        assert!(!serialized.contains("confidence"));
        assert!(!serialized.contains("quality_score"));
        assert!(!serialized.contains("maturity_score"));
        assert!(!serialized.contains("success_rate"));
    }
}
