use crate::archive::legacy_decision_layer::task_context_protocol::{
    self, TaskProposalRecord, TaskProposalStatus,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CreateTaskProposalInput {
    pub task_id: String,
    pub source_refs: Vec<String>,
    pub proposed_title: String,
    pub proposed_next_step: String,
    pub missing_questions: Vec<String>,
    pub risk_notes: Vec<String>,
    pub agent_rationale_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProposalDecisionResult {
    pub proposal: TaskProposalRecord,
    pub path: String,
    pub task_state_mutated: bool,
}

#[tauri::command]
pub fn create_task_proposal(
    input: CreateTaskProposalInput,
) -> Result<ProposalDecisionResult, String> {
    let record = create_task_proposal_record(input)?;
    let path = task_context_protocol::write_task_proposal(&record)?;
    Ok(ProposalDecisionResult {
        proposal: record,
        path: path.display().to_string(),
        task_state_mutated: false,
    })
}

#[tauri::command]
pub fn list_task_proposals(
    task_id: String,
    status: Option<String>,
) -> Result<Vec<TaskProposalRecord>, String> {
    list_task_proposals_impl(&task_id, status.as_deref())
}

#[tauri::command]
pub fn accept_task_proposal(
    task_id: String,
    proposal_id: String,
    confirmed_by: String,
) -> Result<ProposalDecisionResult, String> {
    validate_user_confirmation(&confirmed_by)?;
    decide_task_proposal(&task_id, &proposal_id, TaskProposalStatus::Accepted, None)
}

#[tauri::command]
pub fn edit_accept_task_proposal(
    task_id: String,
    proposal_id: String,
    user_edit: String,
    confirmed_by: String,
) -> Result<ProposalDecisionResult, String> {
    validate_user_confirmation(&confirmed_by)?;
    decide_task_proposal(
        &task_id,
        &proposal_id,
        TaskProposalStatus::EditedAccepted,
        Some(user_edit),
    )
}

#[tauri::command]
pub fn reject_task_proposal(
    task_id: String,
    proposal_id: String,
) -> Result<ProposalDecisionResult, String> {
    decide_task_proposal(&task_id, &proposal_id, TaskProposalStatus::Rejected, None)
}

#[tauri::command]
pub fn defer_task_proposal(
    task_id: String,
    proposal_id: String,
) -> Result<ProposalDecisionResult, String> {
    decide_task_proposal(&task_id, &proposal_id, TaskProposalStatus::Deferred, None)
}

fn create_task_proposal_record(
    input: CreateTaskProposalInput,
) -> Result<TaskProposalRecord, String> {
    validate_non_empty("task_id", &input.task_id)?;
    validate_non_empty("proposed_title", &input.proposed_title)?;
    validate_non_empty("proposed_next_step", &input.proposed_next_step)?;
    let now = Utc::now();
    let created_at = now.timestamp();
    let created_at_nanos = now
        .timestamp_nanos_opt()
        .unwrap_or_else(|| created_at.saturating_mul(1_000_000_000));
    Ok(TaskProposalRecord {
        proposal_id: format!(
            "proposal-{}-{}",
            created_at_nanos,
            sha256::digest(format!(
                "{}:{}:{}",
                input.task_id, input.proposed_title, input.proposed_next_step
            ))
            .chars()
            .take(12)
            .collect::<String>()
        ),
        task_id: input.task_id.trim().to_string(),
        created_at,
        source_refs: normalize_vec(input.source_refs),
        proposed_title: input.proposed_title.trim().to_string(),
        proposed_next_step: input.proposed_next_step.trim().to_string(),
        missing_questions: normalize_vec(input.missing_questions),
        risk_notes: normalize_vec(input.risk_notes),
        agent_rationale_text: input.agent_rationale_text.trim().to_string(),
        status: TaskProposalStatus::Pending,
        user_edit: None,
        decision_at: None,
    })
}

fn decide_task_proposal(
    task_id: &str,
    proposal_id: &str,
    status: TaskProposalStatus,
    user_edit: Option<String>,
) -> Result<ProposalDecisionResult, String> {
    let pending_path = proposal_path(task_id, TaskProposalStatus::Pending, proposal_id)?;
    let original_record = read_proposal(&pending_path)?;
    let mut record = original_record.clone();
    record.status = status;
    record.user_edit = user_edit
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    record.decision_at = Some(Utc::now().timestamp());
    let path = task_context_protocol::write_task_proposal(&record)?;
    if status != TaskProposalStatus::Pending {
        let _ = fs::remove_file(&pending_path);
    }
    let task_state_mutated = matches!(
        status,
        TaskProposalStatus::Accepted | TaskProposalStatus::EditedAccepted
    );
    if task_state_mutated {
        if let Err(error) = append_confirmed_task_decision(&record) {
            let _ = task_context_protocol::write_task_proposal(&original_record);
            let _ = fs::remove_file(&path);
            return Err(format!(
                "failed to append user-confirmed decision; proposal restored to pending: {error}"
            ));
        }
    }
    Ok(ProposalDecisionResult {
        proposal: record,
        path: path.display().to_string(),
        task_state_mutated,
    })
}

fn validate_user_confirmation(confirmed_by: &str) -> Result<(), String> {
    if confirmed_by.trim() == "user" {
        Ok(())
    } else {
        Err("accepting a task proposal requires confirmed_by=\"user\"".to_string())
    }
}

fn list_task_proposals_impl(
    task_id: &str,
    status: Option<&str>,
) -> Result<Vec<TaskProposalRecord>, String> {
    let requested_status = match status {
        Some("pending") => Some(TaskProposalStatus::Pending),
        Some("accepted") => Some(TaskProposalStatus::Accepted),
        Some("edited_accepted") => Some(TaskProposalStatus::EditedAccepted),
        Some("rejected") => Some(TaskProposalStatus::Rejected),
        Some("deferred") => Some(TaskProposalStatus::Deferred),
        Some(other) => return Err(format!("unknown proposal status: {other}")),
        None => None,
    };
    let physical_buckets = [
        TaskProposalStatus::Pending,
        TaskProposalStatus::Accepted,
        TaskProposalStatus::Rejected,
        TaskProposalStatus::Deferred,
    ];
    let mut records = Vec::new();
    for bucket in physical_buckets {
        let dir = proposal_dir(task_id, bucket)?;
        if !dir.exists() {
            continue;
        }
        for entry in fs::read_dir(&dir).map_err(|error| error.to_string())? {
            let entry = entry.map_err(|error| error.to_string())?;
            if entry.path().extension().and_then(|value| value.to_str()) != Some("json") {
                continue;
            }
            let record = read_proposal(&entry.path())?;
            if requested_status
                .map(|status| record.status == status)
                .unwrap_or(true)
            {
                records.push(record);
            }
        }
    }
    records.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(records)
}

fn append_confirmed_task_decision(record: &TaskProposalRecord) -> Result<(), String> {
    let paths = task_context_protocol::task_context_paths(&record.task_id)?;
    let final_text = record
        .user_edit
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(record.proposed_next_step.trim());
    let entry = format!(
        "\n## Proposal Decision {}\n\nproposal_id: {}\nstatus: {}\nsource_refs: {}\n\n{}\n",
        Utc::now().to_rfc3339(),
        record.proposal_id,
        record.status.as_str(),
        record.source_refs.join(", "),
        final_text
    );
    append_to_file(Path::new(&paths.decisions_path), &entry)
}

fn proposal_path(
    task_id: &str,
    status: TaskProposalStatus,
    proposal_id: &str,
) -> Result<PathBuf, String> {
    let dir = proposal_dir(task_id, status)?;
    Ok(dir.join(format!("{}.json", proposal_id.trim())))
}

fn proposal_dir(task_id: &str, status: TaskProposalStatus) -> Result<PathBuf, String> {
    let paths = task_context_protocol::task_context_paths(task_id)?;
    let dir = match status {
        TaskProposalStatus::Pending => paths.proposals_pending_path,
        TaskProposalStatus::Accepted | TaskProposalStatus::EditedAccepted => {
            paths.proposals_accepted_path
        }
        TaskProposalStatus::Rejected => paths.proposals_rejected_path,
        TaskProposalStatus::Deferred => paths.proposals_deferred_path,
    };
    Ok(PathBuf::from(dir))
}

fn read_proposal(path: &Path) -> Result<TaskProposalRecord, String> {
    let bytes = fs::read(path).map_err(|error| format!("failed to read proposal: {error}"))?;
    serde_json::from_slice(&bytes).map_err(|error| format!("failed to parse proposal: {error}"))
}

fn append_to_file(path: &Path, text: &str) -> Result<(), String> {
    use std::io::Write;
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|error| format!("failed to open {}: {error}", path.display()))?;
    file.write_all(text.as_bytes())
        .map_err(|error| format!("failed to append {}: {error}", path.display()))
}

fn validate_non_empty(field: &str, value: &str) -> Result<(), String> {
    if value.trim().is_empty() {
        Err(format!("{field} must be non-empty"))
    } else {
        Ok(())
    }
}

fn normalize_vec(values: Vec<String>) -> Vec<String> {
    let mut values = values
        .into_iter()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>();
    values.sort();
    values.dedup();
    values
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Mutex, OnceLock};

    fn test_lock() -> &'static Mutex<()> {
        static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        LOCK.get_or_init(|| Mutex::new(()))
    }

    fn test_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "cozmio_task_proposals_{}_{}_{}",
            name,
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    fn setup_task(root: &Path) -> String {
        std::env::set_var("COZMIO_TASK_CONTEXT_DATA_DIR", root);
        let task_id = "proposal-test-task".to_string();
        task_context_protocol::create_task_context(
            &task_context_protocol::TaskContextCreateRequest {
                task_id: task_id.clone(),
                brief: "# Brief\n\nTest proposals.".to_string(),
                materials: String::new(),
                open_questions: String::new(),
                source_refs: vec!["source://fixture".to_string()],
                created_by: "test".to_string(),
            },
        )
        .unwrap();
        task_id
    }

    fn sample_input(task_id: &str) -> CreateTaskProposalInput {
        CreateTaskProposalInput {
            task_id: task_id.to_string(),
            source_refs: vec!["source://fixture".to_string()],
            proposed_title: "Fix failing test".to_string(),
            proposed_next_step: "Run the targeted test and inspect output.".to_string(),
            missing_questions: vec!["Which model route?".to_string()],
            risk_notes: vec!["May need user confirmation.".to_string()],
            agent_rationale_text: "Observed command output fact.".to_string(),
        }
    }

    #[test]
    fn create_pending_proposal_does_not_mutate_decisions() {
        let _guard = test_lock().lock().unwrap();
        let root = test_root("create");
        let task_id = setup_task(&root);
        let before = task_context_protocol::task_context_paths(&task_id).unwrap();
        let before_decisions = fs::read_to_string(&before.decisions_path).unwrap();

        let result = create_task_proposal(sample_input(&task_id)).unwrap();

        assert_eq!(result.proposal.status, TaskProposalStatus::Pending);
        assert!(!result.task_state_mutated);
        let after_decisions = fs::read_to_string(&before.decisions_path).unwrap();
        assert_eq!(before_decisions, after_decisions);
    }

    #[test]
    fn accept_proposal_appends_user_confirmed_decision() {
        let _guard = test_lock().lock().unwrap();
        let root = test_root("accept");
        let task_id = setup_task(&root);
        let proposal = create_task_proposal(sample_input(&task_id))
            .unwrap()
            .proposal;

        let result =
            accept_task_proposal(task_id.clone(), proposal.proposal_id, "user".to_string())
                .unwrap();

        assert_eq!(result.proposal.status, TaskProposalStatus::Accepted);
        assert!(result.task_state_mutated);
        let paths = task_context_protocol::task_context_paths(&task_id).unwrap();
        let decisions = fs::read_to_string(paths.decisions_path).unwrap();
        assert!(decisions.contains("Run the targeted test and inspect output."));
    }

    #[test]
    fn edit_accept_uses_user_edit_as_decision_text() {
        let _guard = test_lock().lock().unwrap();
        let root = test_root("edit_accept");
        let task_id = setup_task(&root);
        let proposal = create_task_proposal(sample_input(&task_id))
            .unwrap()
            .proposal;

        let result = edit_accept_task_proposal(
            task_id.clone(),
            proposal.proposal_id,
            "Use the user's edited next step.".to_string(),
            "user".to_string(),
        )
        .unwrap();

        assert_eq!(result.proposal.status, TaskProposalStatus::EditedAccepted);
        let paths = task_context_protocol::task_context_paths(&task_id).unwrap();
        let decisions = fs::read_to_string(paths.decisions_path).unwrap();
        assert!(decisions.contains("Use the user's edited next step."));
    }

    #[test]
    fn reject_and_defer_do_not_mutate_decisions() {
        let _guard = test_lock().lock().unwrap();
        let root = test_root("reject_defer");
        let task_id = setup_task(&root);
        let paths = task_context_protocol::task_context_paths(&task_id).unwrap();
        let original_decisions = fs::read_to_string(&paths.decisions_path).unwrap();
        let rejected = create_task_proposal(sample_input(&task_id))
            .unwrap()
            .proposal;
        let deferred = create_task_proposal(CreateTaskProposalInput {
            proposed_title: "Later".to_string(),
            ..sample_input(&task_id)
        })
        .unwrap()
        .proposal;

        let reject_result = reject_task_proposal(task_id.clone(), rejected.proposal_id).unwrap();
        let defer_result = defer_task_proposal(task_id.clone(), deferred.proposal_id).unwrap();

        assert!(!reject_result.task_state_mutated);
        assert!(!defer_result.task_state_mutated);
        let after_decisions = fs::read_to_string(paths.decisions_path).unwrap();
        assert_eq!(original_decisions, after_decisions);
    }

    #[test]
    fn list_proposals_filters_shared_accepted_bucket_without_duplicates() {
        let _guard = test_lock().lock().unwrap();
        let root = test_root("list_filter");
        let task_id = setup_task(&root);
        let accepted = create_task_proposal(sample_input(&task_id))
            .unwrap()
            .proposal;
        let edited = create_task_proposal(CreateTaskProposalInput {
            proposed_title: "Edited".to_string(),
            ..sample_input(&task_id)
        })
        .unwrap()
        .proposal;

        accept_task_proposal(task_id.clone(), accepted.proposal_id, "user".to_string()).unwrap();
        edit_accept_task_proposal(
            task_id.clone(),
            edited.proposal_id,
            "Edited accepted text.".to_string(),
            "user".to_string(),
        )
        .unwrap();

        let all = list_task_proposals(task_id.clone(), None).unwrap();
        assert_eq!(all.len(), 2);

        let accepted_only =
            list_task_proposals(task_id.clone(), Some("accepted".to_string())).unwrap();
        assert_eq!(accepted_only.len(), 1);
        assert_eq!(accepted_only[0].status, TaskProposalStatus::Accepted);

        let edited_only =
            list_task_proposals(task_id, Some("edited_accepted".to_string())).unwrap();
        assert_eq!(edited_only.len(), 1);
        assert_eq!(edited_only[0].status, TaskProposalStatus::EditedAccepted);
    }

    #[test]
    fn accept_requires_user_confirmation_provenance() {
        let _guard = test_lock().lock().unwrap();
        let root = test_root("confirmation");
        let task_id = setup_task(&root);
        let proposal = create_task_proposal(sample_input(&task_id))
            .unwrap()
            .proposal;

        let result = accept_task_proposal(task_id, proposal.proposal_id, "agent".to_string());

        assert!(result.is_err());
        assert!(result
            .unwrap_err()
            .contains("requires confirmed_by=\"user\""));
    }
}
