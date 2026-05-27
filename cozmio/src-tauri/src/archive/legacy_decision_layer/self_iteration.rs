use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceFact {
    pub source_ref: String,
    pub available: bool,
    pub content: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectProfile {
    pub profile_id: String,
    pub workspace_root: PathBuf,
    pub fact_sources: Vec<FactSource>,
}

impl ProjectProfile {
    pub fn empty(workspace_root: PathBuf) -> Self {
        Self {
            profile_id: String::from("unprofiled"),
            workspace_root,
            fact_sources: Vec::new(),
        }
    }

    pub fn load_or_empty(workspace_root: PathBuf) -> Self {
        let profile_path = workspace_root.join(".cozmio").join("project.toml");
        Self::load_from_path(&profile_path, workspace_root.clone())
            .unwrap_or_else(|| Self::empty(workspace_root))
    }

    fn load_from_path(path: &Path, workspace_root: PathBuf) -> Option<Self> {
        let content = std::fs::read_to_string(path).ok()?;
        let profile_id = parse_string_value(&content, "profile_id")
            .unwrap_or_else(|| String::from("project-profile"));
        let progress_files = parse_string_array(&content, "progress_files");
        let fact_sources = progress_files
            .iter()
            .map(|relative_path| FactSource::file(relative_path, relative_path, 6000))
            .collect();

        Some(Self {
            profile_id,
            workspace_root,
            fact_sources,
        })
    }

    pub fn collect_facts(&self) -> Vec<SourceFact> {
        self.fact_sources
            .iter()
            .map(|source| source.collect(&self.workspace_root))
            .collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FactSource {
    File {
        source_ref: String,
        relative_path: String,
        max_chars: usize,
    },
    Git {
        source_ref: String,
        args: Vec<String>,
        max_chars: usize,
    },
}

impl FactSource {
    pub fn file(source_ref: &str, relative_path: &str, max_chars: usize) -> Self {
        Self::File {
            source_ref: source_ref.to_string(),
            relative_path: relative_path.to_string(),
            max_chars,
        }
    }

    pub fn git(source_ref: &str, args: &[&str], max_chars: usize) -> Self {
        Self::Git {
            source_ref: source_ref.to_string(),
            args: args.iter().map(|arg| arg.to_string()).collect(),
            max_chars,
        }
    }

    fn collect(&self, workspace: &Path) -> SourceFact {
        match self {
            Self::File {
                source_ref,
                relative_path,
                max_chars,
            } => read_fact(workspace, source_ref, relative_path, *max_chars),
            Self::Git {
                source_ref,
                args,
                max_chars,
            } => git_fact(workspace, source_ref, args, *max_chars),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FactualEvidenceRecord {
    pub source_ref: String,
    pub evidence_body: String,
    #[serde(default)]
    pub failed_count: u32,
    #[serde(default)]
    pub feedback_count: u32,
    #[serde(default)]
    pub occurred_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvidenceTriggerThreshold {
    pub min_failed_count: u32,
    pub min_feedback_count: u32,
    pub min_record_count: usize,
}

impl Default for EvidenceTriggerThreshold {
    fn default() -> Self {
        Self {
            min_failed_count: 2,
            min_feedback_count: 2,
            min_record_count: 3,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvidenceProposalInput {
    pub evidence_records: Vec<FactualEvidenceRecord>,
    #[serde(default)]
    pub project_profile: Option<ProjectProfile>,
    #[serde(default)]
    pub threshold: EvidenceTriggerThreshold,
    #[serde(default)]
    pub observed_gap: Option<String>,
    #[serde(default)]
    pub proposed_task: Option<String>,
    #[serde(default)]
    pub expected_value: Option<String>,
    #[serde(default)]
    pub risk: Option<String>,
    #[serde(default)]
    pub acceptance_criteria: Option<String>,
    #[serde(default)]
    pub suggested_executor: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingSessionProposal {
    pub proposal_id: String,
    pub created_at: i64,
    #[serde(default)]
    pub project_profile_id: Option<String>,
    pub user_goal: String,
    pub status: String,
    #[serde(default)]
    pub trigger_fact_refs: Vec<String>,
    pub source_refs: Vec<SourceFact>,
    #[serde(default)]
    pub observed_gap: String,
    #[serde(default)]
    pub proposed_task: String,
    #[serde(default)]
    pub expected_value: String,
    #[serde(default)]
    pub risk: String,
    #[serde(default)]
    pub acceptance_criteria: String,
    #[serde(default)]
    pub suggested_executor: String,
    pub proposal_text: String,
}

pub fn create_self_iteration_session(user_goal: String) -> PendingSessionProposal {
    let profile = ProjectProfile::load_or_empty(workspace_root());
    let source_refs = profile.collect_facts();

    let created_at = chrono::Utc::now().timestamp();
    let proposal_id = format!("self-iteration-{created_at}");
    let available_count = source_refs.iter().filter(|fact| fact.available).count();
    let trigger_fact_refs = source_refs
        .iter()
        .map(|fact| fact.source_ref.clone())
        .collect::<Vec<_>>();
    let proposal_text = format!(
        "待确认的自我迭代会话。\n\n用户目标:\n{}\n\n事实包: {} / {} 个来源可用。\n\n下一步: 用户检查事实来源后，再确认是否派发到执行端。",
        user_goal.trim(),
        available_count,
        source_refs.len()
    );

    crate::trace_ledger::append_factual_event(
        "self_iteration_proposal",
        Some(&proposal_id),
        None,
        "self_iteration",
        None,
        None,
        Some(&format!(
            "project_profile_id={} source_count={} available_count={}",
            profile.profile_id,
            source_refs.len(),
            available_count
        )),
    );

    let proposed_task = external_or_neutral(
        Some(user_goal.trim().to_string()),
        "用户未提供 proposed_task。",
    );

    PendingSessionProposal {
        proposal_id,
        created_at,
        project_profile_id: Some(profile.profile_id),
        user_goal,
        status: String::from("pending"),
        trigger_fact_refs,
        source_refs,
        observed_gap: String::from("手动创建入口未提供 evidence-triggered observed_gap。"),
        proposed_task,
        expected_value: String::from("手动创建入口未提供 expected_value。"),
        risk: String::from("手动创建入口未提供 risk；用户确认前不派发。"),
        acceptance_criteria: String::from("手动创建入口未提供 acceptance_criteria。"),
        suggested_executor: String::from("relay_executor"),
        proposal_text,
    }
}

pub fn create_evidence_triggered_self_iteration_proposal(
    input: EvidenceProposalInput,
) -> Option<PendingSessionProposal> {
    if !evidence_crosses_threshold(&input.evidence_records, &input.threshold) {
        return None;
    }

    let profile = input
        .project_profile
        .unwrap_or_else(|| ProjectProfile::load_or_empty(workspace_root()));
    let source_refs = evidence_records_to_source_facts(&input.evidence_records);
    let trigger_fact_refs = input
        .evidence_records
        .iter()
        .map(|record| record.source_ref.clone())
        .collect::<Vec<_>>();
    let failed_count: u32 = input
        .evidence_records
        .iter()
        .map(|record| record.failed_count)
        .sum();
    let feedback_count: u32 = input
        .evidence_records
        .iter()
        .map(|record| record.feedback_count)
        .sum();

    let created_at = chrono::Utc::now().timestamp();
    let proposal_id = format!("self-iteration-{}", Uuid::new_v4());
    let observed_gap = external_or_neutral(
        input.observed_gap,
        "外部模型/agent 未提供 observed_gap；当前提案仅记录事实证据包。",
    );
    let proposed_task = external_or_neutral(
        input.proposed_task,
        "外部模型/agent 未提供 proposed_task；需要用户或执行 agent 基于事实证据包补全任务。",
    );
    let expected_value = external_or_neutral(
        input.expected_value,
        "外部模型/agent 未提供 expected_value。",
    );
    let risk = external_or_neutral(input.risk, "外部模型/agent 未提供 risk。");
    let acceptance_criteria = external_or_neutral(
        input.acceptance_criteria,
        "外部模型/agent 未提供 acceptance_criteria。",
    );
    let suggested_executor = input
        .suggested_executor
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| String::from("pending_user_or_agent_selection"));
    let proposal_text = format!(
        "事实触发的自我迭代提案。\n\n事实计数:\n- evidence_records={}\n- failed_count={}\n- feedback_count={}\n\nobserved_gap:\n{}\n\nproposed_task:\n{}\n\n下一步: 用户检查 trigger_fact_refs 和 evidence_body 后，再决定接受、拒绝或修正。",
        input.evidence_records.len(),
        failed_count,
        feedback_count,
        observed_gap.trim(),
        proposed_task.trim()
    );

    crate::trace_ledger::append_factual_event(
        "self_iteration_proposal",
        Some(&proposal_id),
        None,
        "self_iteration",
        None,
        None,
        Some(&format!(
            "project_profile_id={} trigger_fact_count={} failed_count={} feedback_count={}",
            profile.profile_id,
            trigger_fact_refs.len(),
            failed_count,
            feedback_count
        )),
    );

    Some(PendingSessionProposal {
        proposal_id,
        created_at,
        project_profile_id: Some(profile.profile_id),
        user_goal: String::new(),
        status: String::from("pending"),
        trigger_fact_refs,
        source_refs,
        observed_gap,
        proposed_task,
        expected_value,
        risk,
        acceptance_criteria,
        suggested_executor,
        proposal_text,
    })
}

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn read_fact(
    workspace: &Path,
    source_ref: &str,
    relative_path: &str,
    max_chars: usize,
) -> SourceFact {
    let path = workspace.join(relative_path);
    match std::fs::read_to_string(&path) {
        Ok(content) => SourceFact {
            source_ref: source_ref.to_string(),
            available: true,
            content: clip(&content, max_chars),
            error: None,
        },
        Err(error) => SourceFact {
            source_ref: source_ref.to_string(),
            available: false,
            content: String::new(),
            error: Some(error.to_string()),
        },
    }
}

fn git_fact(workspace: &Path, source_ref: &str, args: &[String], max_chars: usize) -> SourceFact {
    match Command::new("git")
        .args(args)
        .current_dir(workspace)
        .output()
    {
        Ok(output) if output.status.success() => SourceFact {
            source_ref: source_ref.to_string(),
            available: true,
            content: clip(&String::from_utf8_lossy(&output.stdout), max_chars),
            error: None,
        },
        Ok(output) => SourceFact {
            source_ref: source_ref.to_string(),
            available: false,
            content: clip(&String::from_utf8_lossy(&output.stdout), 1000),
            error: Some(clip(&String::from_utf8_lossy(&output.stderr), 1000)),
        },
        Err(error) => SourceFact {
            source_ref: source_ref.to_string(),
            available: false,
            content: String::new(),
            error: Some(error.to_string()),
        },
    }
}

fn evidence_crosses_threshold(
    records: &[FactualEvidenceRecord],
    threshold: &EvidenceTriggerThreshold,
) -> bool {
    let failed_count: u32 = records.iter().map(|record| record.failed_count).sum();
    let feedback_count: u32 = records.iter().map(|record| record.feedback_count).sum();

    records.len() >= threshold.min_record_count
        || failed_count >= threshold.min_failed_count
        || feedback_count >= threshold.min_feedback_count
}

fn evidence_records_to_source_facts(records: &[FactualEvidenceRecord]) -> Vec<SourceFact> {
    records
        .iter()
        .map(|record| SourceFact {
            source_ref: record.source_ref.clone(),
            available: true,
            content: clip(&record.evidence_body, 4000),
            error: None,
        })
        .collect()
}

fn external_or_neutral(value: Option<String>, neutral: &str) -> String {
    value
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| neutral.to_string())
}

fn parse_string_value(content: &str, key: &str) -> Option<String> {
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') || !trimmed.starts_with(key) {
            continue;
        }
        let (_, value) = trimmed.split_once('=')?;
        return parse_quoted_string(value.trim());
    }
    None
}

fn parse_string_array(content: &str, key: &str) -> Vec<String> {
    let mut values = Vec::new();
    let mut in_array = false;

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') {
            continue;
        }

        if !in_array {
            if !trimmed.starts_with(key) {
                continue;
            }
            let Some((_, value)) = trimmed.split_once('=') else {
                continue;
            };
            let value = value.trim();
            if value.starts_with('[') {
                in_array = true;
                collect_array_values(value, &mut values);
                if value.contains(']') {
                    break;
                }
            }
            continue;
        }

        collect_array_values(trimmed, &mut values);
        if trimmed.contains(']') {
            break;
        }
    }

    values
}

fn collect_array_values(line: &str, values: &mut Vec<String>) {
    let mut rest = line;
    while let Some(start) = rest.find('"') {
        let after_start = &rest[start + 1..];
        let Some(end) = after_start.find('"') else {
            break;
        };
        values.push(after_start[..end].to_string());
        rest = &after_start[end + 1..];
    }
}

fn parse_quoted_string(value: &str) -> Option<String> {
    let start = value.find('"')?;
    let after_start = &value[start + 1..];
    let end = after_start.find('"')?;
    Some(after_start[..end].to_string())
}

fn clip(value: &str, max_chars: usize) -> String {
    let mut clipped = value.chars().take(max_chars).collect::<String>();
    if value.chars().count() > max_chars {
        clipped.push_str("\n...[truncated]");
    }
    clipped
}

// ---------------------------------------------------------------------------
// Self-iteration auto-trigger (mechanical threshold check)
// ---------------------------------------------------------------------------

/// Thresholds for auto-triggering self-iteration proposals.
/// All counts are mechanical facts, not semantic judgments.
pub struct SelfIterationTrigger {
    pub failed_evals: AtomicU32,
    pub repeated_recoveries: AtomicU32,
    pub unfavorable_feedback: AtomicU32,
}

const FAILED_EVAL_THRESHOLD: u32 = 3;
const REPEATED_RECOVERY_THRESHOLD: u32 = 5;
const UNFAVORABLE_FEEDBACK_THRESHOLD: u32 = 3;

impl SelfIterationTrigger {
    pub const fn new() -> Self {
        SelfIterationTrigger {
            failed_evals: AtomicU32::new(0),
            repeated_recoveries: AtomicU32::new(0),
            unfavorable_feedback: AtomicU32::new(0),
        }
    }

    pub fn record_failed_eval(&self) {
        self.failed_evals.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_recovery(&self) {
        self.repeated_recoveries.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_unfavorable_feedback(&self) {
        self.unfavorable_feedback.fetch_add(1, Ordering::Relaxed);
    }

    /// Read all three counters as a snapshot. Mechanical, no semantic interpretation.
    pub fn counters_snapshot(&self) -> SelfIterationCounters {
        SelfIterationCounters {
            failed_evals: self.failed_evals.load(Ordering::Relaxed),
            repeated_recoveries: self.repeated_recoveries.load(Ordering::Relaxed),
            unfavorable_feedback: self.unfavorable_feedback.load(Ordering::Relaxed),
            failed_eval_threshold: FAILED_EVAL_THRESHOLD,
            repeated_recovery_threshold: REPEATED_RECOVERY_THRESHOLD,
            unfavorable_feedback_threshold: UNFAVORABLE_FEEDBACK_THRESHOLD,
        }
    }

    /// Check if any threshold is reached. Returns the reason if triggered.
    pub fn should_propose(&self) -> Option<String> {
        let failed = self.failed_evals.load(Ordering::Relaxed);
        let recoveries = self.repeated_recoveries.load(Ordering::Relaxed);
        let negative = self.unfavorable_feedback.load(Ordering::Relaxed);

        if failed >= FAILED_EVAL_THRESHOLD {
            return Some(format!(
                "failed_evals={} >= threshold={}",
                failed, FAILED_EVAL_THRESHOLD
            ));
        }
        if recoveries >= REPEATED_RECOVERY_THRESHOLD {
            return Some(format!(
                "repeated_recoveries={} >= threshold={}",
                recoveries, REPEATED_RECOVERY_THRESHOLD
            ));
        }
        if negative >= UNFAVORABLE_FEEDBACK_THRESHOLD {
            return Some(format!(
                "unfavorable_feedback={} >= threshold={}",
                negative, UNFAVORABLE_FEEDBACK_THRESHOLD
            ));
        }
        None
    }

    /// Reset all counters (called after proposal is created)
    pub fn reset(&self) {
        self.failed_evals.store(0, Ordering::Relaxed);
        self.repeated_recoveries.store(0, Ordering::Relaxed);
        self.unfavorable_feedback.store(0, Ordering::Relaxed);
    }
}

static SELF_ITERATION_TRIGGER: SelfIterationTrigger = SelfIterationTrigger::new();

/// Get a reference to the global self-iteration trigger
pub fn self_iteration_trigger() -> &'static SelfIterationTrigger {
    &SELF_ITERATION_TRIGGER
}

/// Check if self-iteration should be proposed. Returns proposal text if threshold reached.
/// This is a MECHANICAL check (count thresholds), not semantic judgment.
pub fn check_self_iteration_proposal() -> Option<String> {
    let trigger = self_iteration_trigger();
    let reason = trigger.should_propose()?;

    log::info!("[SELF_ITERATION] Threshold reached: {}", reason);

    // Reset counters after proposing
    trigger.reset();

    Some(format!(
        "系统检测到需要自我改进：{}。建议运行 self-iteration session 来优化记忆和行为。",
        reason
    ))
}

/// Snapshot of trigger counters and their thresholds at a point in time.
/// Pure mechanical facts; no semantic interpretation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SelfIterationCounters {
    pub failed_evals: u32,
    pub repeated_recoveries: u32,
    pub unfavorable_feedback: u32,
    pub failed_eval_threshold: u32,
    pub repeated_recovery_threshold: u32,
    pub unfavorable_feedback_threshold: u32,
}

/// Persist a durable artifact for an auto-triggered self-iteration event.
///
/// Mechanical only: writes the trigger reason + counters snapshot + timestamp as a
/// memory-protocol checkpoint, and updates the self_iteration phase status to Pending so
/// downstream tooling can observe the open trigger. Does not perform semantic judgment,
/// does not generate a proposal body, does not invoke a model.
pub fn record_auto_trigger_artifact(
    reason: &str,
    counters: &SelfIterationCounters,
) -> Result<crate::archive::legacy_memory_v1::memory_protocol::ProtocolCheckpointRecord, String> {
    let triggered_at = chrono::Utc::now().timestamp();
    let trigger_id = format!("self_iter_auto_{}", Uuid::new_v4());
    let payload = serde_json::json!({
        "trigger_id": trigger_id,
        "trigger_kind": "auto_threshold",
        "reason": reason,
        "counters": counters,
        "triggered_at": triggered_at,
    });
    let checkpoint = crate::archive::legacy_memory_v1::memory_protocol::write_protocol_checkpoint(
        crate::archive::legacy_memory_v1::memory_protocol::MemoryProtocolPhase::SelfIteration,
        "auto_trigger",
        &payload,
    )?;
    let status = crate::archive::legacy_memory_v1::memory_protocol::ProtocolStatusRecord {
        phase: crate::archive::legacy_memory_v1::memory_protocol::MemoryProtocolPhase::SelfIteration,
        status: crate::archive::legacy_memory_v1::memory_protocol::ProtocolStatusKind::Pending,
        updated_at: triggered_at,
        run_id: Some(trigger_id.clone()),
        checkpoint_id: Some(checkpoint.checkpoint_id.clone()),
        detail: Some(format!("self_iteration auto-trigger: {}", reason)),
    };
    crate::archive::legacy_memory_v1::memory_protocol::write_protocol_status(&status)?;
    Ok(checkpoint)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_profile_reads_configured_progress_files() {
        let temp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(temp.path().join(".cozmio")).unwrap();
        std::fs::write(temp.path().join("status.txt"), "factual status").unwrap();
        std::fs::write(
            temp.path().join(".cozmio").join("project.toml"),
            "profile_id = \"demo\"\nprogress_files = [\n  \"status.txt\"\n]\n",
        )
        .unwrap();

        let profile = ProjectProfile::load_or_empty(temp.path().to_path_buf());
        let facts = profile.collect_facts();

        assert_eq!(profile.profile_id, "demo");
        assert_eq!(facts.len(), 1);
        assert_eq!(facts[0].source_ref, "status.txt");
        assert_eq!(facts[0].content, "factual status");
    }

    #[test]
    fn project_profile_without_config_has_no_project_specific_files() {
        let temp = tempfile::tempdir().unwrap();
        let profile = ProjectProfile::load_or_empty(temp.path().to_path_buf());
        let facts = profile.collect_facts();

        assert_eq!(profile.profile_id, "unprofiled");
        assert!(facts.is_empty());
    }

    #[test]
    fn trigger_no_proposal_below_thresholds() {
        let trigger = SelfIterationTrigger::new();
        assert!(trigger.should_propose().is_none());

        trigger.record_failed_eval();
        trigger.record_failed_eval();
        assert!(trigger.should_propose().is_none());

        trigger.record_recovery();
        trigger.record_recovery();
        trigger.record_recovery();
        trigger.record_recovery();
        assert!(trigger.should_propose().is_none());

        trigger.record_unfavorable_feedback();
        trigger.record_unfavorable_feedback();
        assert!(trigger.should_propose().is_none());
    }

    #[test]
    fn trigger_proposes_on_failed_eval_threshold() {
        let trigger = SelfIterationTrigger::new();
        for _ in 0..3 {
            trigger.record_failed_eval();
        }
        let reason = trigger.should_propose();
        assert!(reason.is_some());
        assert!(reason.unwrap().contains("failed_evals=3"));
    }

    #[test]
    fn trigger_proposes_on_recovery_threshold() {
        let trigger = SelfIterationTrigger::new();
        for _ in 0..5 {
            trigger.record_recovery();
        }
        let reason = trigger.should_propose();
        assert!(reason.is_some());
        assert!(reason.unwrap().contains("repeated_recoveries=5"));
    }

    #[test]
    fn trigger_proposes_on_unfavorable_feedback_threshold() {
        let trigger = SelfIterationTrigger::new();
        for _ in 0..3 {
            trigger.record_unfavorable_feedback();
        }
        let reason = trigger.should_propose();
        assert!(reason.is_some());
        assert!(reason.unwrap().contains("unfavorable_feedback=3"));
    }

    #[test]
    fn trigger_reset_clears_all_counters() {
        let trigger = SelfIterationTrigger::new();
        trigger.record_failed_eval();
        trigger.record_recovery();
        trigger.record_unfavorable_feedback();
        trigger.reset();

        assert!(trigger.should_propose().is_none());
        assert_eq!(trigger.failed_evals.load(Ordering::Relaxed), 0);
        assert_eq!(trigger.repeated_recoveries.load(Ordering::Relaxed), 0);
        assert_eq!(trigger.unfavorable_feedback.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn check_self_iteration_proposal_returns_text_when_threshold_met() {
        let trigger = self_iteration_trigger();
        // Reset to known state
        trigger.reset();

        for _ in 0..3 {
            trigger.record_failed_eval();
        }
        let proposal = check_self_iteration_proposal();
        assert!(proposal.is_some());
        assert!(proposal.unwrap().contains("自我改进"));

        // After proposal, counters should be reset
        assert!(trigger.should_propose().is_none());
    }
}
