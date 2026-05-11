use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;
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
    pub fn cozmio_default() -> Self {
        Self {
            profile_id: String::from("cozmio"),
            workspace_root: workspace_root(),
            fact_sources: vec![
                FactSource::file("claude-progress.txt", "claude-progress.txt", 6000),
                FactSource::file("feature_list.json", "feature_list.json", 6000),
                FactSource::file(
                    "verification/last_result.json",
                    "verification/last_result.json",
                    5000,
                ),
                FactSource::git("git status --short", &["status", "--short"], 4000),
                FactSource::git("git log --oneline -5", &["log", "--oneline", "-5"], 4000),
            ],
        }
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
    let profile = ProjectProfile::cozmio_default();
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
        .unwrap_or_else(ProjectProfile::cozmio_default);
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

fn clip(value: &str, max_chars: usize) -> String {
    let mut clipped = value.chars().take(max_chars).collect::<String>();
    if value.chars().count() > max_chars {
        clipped.push_str("\n...[truncated]");
    }
    clipped
}
