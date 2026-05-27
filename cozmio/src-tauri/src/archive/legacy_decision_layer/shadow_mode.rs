use crate::evaluation::{EvalCase, EvalCaseStore, EvalInputFact};
use crate::archive::legacy_decision_layer::self_iteration::PendingSessionProposal;
use chrono::Utc;
use cozmio_memory::Database;
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::Manager;
use uuid::Uuid;

const MAX_SHADOW_PROPOSALS: usize = 500;
const SHADOW_STATUS_PENDING: &str = "pending";
const SHADOW_STATUS_ACCEPTED: &str = "accepted";
const SHADOW_STATUS_REJECTED: &str = "rejected";
const SHADOW_STATUS_CONVERTED: &str = "converted";
const SHADOW_STATUS_EVAL_CASE_CREATED: &str = "eval_case_created";

static SHADOW_STORE_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShadowModeState {
    pub enabled: bool,
    pub pending_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShadowProposal {
    pub id: String,
    pub trace_id: String,
    pub created_at: String,
    pub updated_at: String,
    pub status: String,
    pub source_kind: String,
    pub source_refs: Vec<crate::archive::legacy_decision_layer::self_iteration::SourceFact>,
    pub observed_facts_json: String,
    pub proposed_action_raw: String,
    pub model_rationale_raw: String,
    pub model_output_raw: String,
    pub user_feedback_raw: Option<String>,
    pub resolved_at: Option<String>,
    pub converted_session_id: Option<String>,
    pub eval_case_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecisionItem {
    pub id: String,
    pub trace_id: String,
    pub source_kind: String,
    pub source_id: String,
    pub created_at: String,
    pub updated_at: String,
    pub status: String,
    pub available_actions: Vec<String>,
    pub blocked_session_ids: Vec<String>,
    pub agent_text_raw: String,
    pub source_refs_json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BehaviorEvalResult {
    pub case_id: String,
    pub case_title: String,
    pub judgment: String,
    pub evidence: Vec<String>,
    pub missing_evidence: Vec<String>,
    pub checked_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BehaviorEvalRun {
    pub checked_at: String,
    pub proposal_count: usize,
    pub pass_count: usize,
    pub partial_count: usize,
    pub fail_count: usize,
    pub results: Vec<BehaviorEvalResult>,
}

fn shadow_store_path() -> PathBuf {
    if let Ok(path) = std::env::var("COZMIO_SHADOW_PROPOSALS_PATH") {
        return PathBuf::from(path);
    }
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("cozmio")
        .join("shadow-mode")
        .join("shadow-proposals.jsonl")
}

fn load_all_unlocked() -> Result<Vec<ShadowProposal>, String> {
    let path = shadow_store_path();
    let file = match fs::File::open(&path) {
        Ok(file) => file,
        Err(_) => return Ok(Vec::new()),
    };
    let reader = BufReader::new(file);
    let mut proposals = Vec::new();
    for line in reader.lines() {
        let line = line.map_err(|e| format!("Failed to read shadow proposal line: {e}"))?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let proposal = serde_json::from_str::<ShadowProposal>(trimmed)
            .map_err(|e| format!("Failed to parse shadow proposal: {e}"))?;
        proposals.push(proposal);
    }
    if proposals.len() > MAX_SHADOW_PROPOSALS {
        let drop_count = proposals.len() - MAX_SHADOW_PROPOSALS;
        proposals.drain(0..drop_count);
    }
    Ok(proposals)
}

fn rewrite_all_unlocked(proposals: &[ShadowProposal]) -> Result<(), String> {
    let path = shadow_store_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create shadow proposal directory: {e}"))?;
    }
    let mut content = String::new();
    for proposal in proposals {
        let line = serde_json::to_string(proposal)
            .map_err(|e| format!("Failed to serialize shadow proposal: {e}"))?;
        content.push_str(&line);
        content.push('\n');
    }
    fs::write(path, content).map_err(|e| format!("Failed to write shadow proposals: {e}"))
}

fn append_unlocked(proposal: &ShadowProposal) -> Result<(), String> {
    let path = shadow_store_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create shadow proposal directory: {e}"))?;
    }
    let line = serde_json::to_string(proposal)
        .map_err(|e| format!("Failed to serialize shadow proposal: {e}"))?;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| format!("Failed to open shadow proposal store: {e}"))?;
    writeln!(file, "{line}").map_err(|e| format!("Failed to append shadow proposal: {e}"))
}

pub fn save_shadow_proposal(proposal: &ShadowProposal) -> Result<(), String> {
    let _guard = SHADOW_STORE_LOCK
        .lock()
        .map_err(|_| String::from("shadow proposal store lock poisoned"))?;
    let mut proposals = load_all_unlocked()?;
    proposals.retain(|existing| existing.id != proposal.id);
    proposals.push(proposal.clone());
    if proposals.len() > MAX_SHADOW_PROPOSALS {
        let drop_count = proposals.len() - MAX_SHADOW_PROPOSALS;
        proposals.drain(0..drop_count);
        rewrite_all_unlocked(&proposals)
    } else {
        append_unlocked(proposal)
    }
}

pub fn load_shadow_proposals(limit: usize) -> Result<Vec<ShadowProposal>, String> {
    let _guard = SHADOW_STORE_LOCK
        .lock()
        .map_err(|_| String::from("shadow proposal store lock poisoned"))?;
    let mut proposals = load_all_unlocked()?;
    proposals.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    proposals.truncate(limit);
    Ok(proposals)
}

pub fn get_shadow_proposal(id: &str) -> Result<Option<ShadowProposal>, String> {
    Ok(load_shadow_proposals(MAX_SHADOW_PROPOSALS)?
        .into_iter()
        .find(|proposal| proposal.id == id))
}

fn update_shadow_proposal<F>(id: &str, mutate: F) -> Result<ShadowProposal, String>
where
    F: FnOnce(&mut ShadowProposal) -> Result<(), String>,
{
    let _guard = SHADOW_STORE_LOCK
        .lock()
        .map_err(|_| String::from("shadow proposal store lock poisoned"))?;
    let mut proposals = load_all_unlocked()?;
    let proposal = proposals
        .iter_mut()
        .find(|proposal| proposal.id == id)
        .ok_or_else(|| format!("Shadow proposal not found: {id}"))?;
    mutate(proposal)?;
    proposal.updated_at = Utc::now().to_rfc3339();
    let updated = proposal.clone();
    rewrite_all_unlocked(&proposals)?;
    Ok(updated)
}

pub fn create_shadow_proposal_from_self_iteration(
    proposal: &PendingSessionProposal,
) -> Result<ShadowProposal, String> {
    let now = Utc::now().to_rfc3339();
    let source_refs_json = serde_json::to_string(&proposal.source_refs)
        .map_err(|e| format!("Failed to serialize source facts: {e}"))?;
    let proposal_json = serde_json::to_string(proposal)
        .map_err(|e| format!("Failed to serialize pending session proposal: {e}"))?;
    let shadow = ShadowProposal {
        id: format!("shadow-{}", Uuid::new_v4()),
        trace_id: proposal.proposal_id.clone(),
        created_at: now.clone(),
        updated_at: now,
        status: SHADOW_STATUS_PENDING.to_string(),
        source_kind: "self_iteration".to_string(),
        source_refs: proposal.source_refs.clone(),
        observed_facts_json: source_refs_json,
        proposed_action_raw: format!(
            "dispatch_self_iteration_session proposal_id={}",
            proposal.proposal_id
        ),
        model_rationale_raw: proposal.proposal_text.clone(),
        model_output_raw: proposal_json,
        user_feedback_raw: None,
        resolved_at: None,
        converted_session_id: None,
        eval_case_id: None,
    };
    save_shadow_proposal(&shadow)?;
    crate::trace_ledger::append_factual_event(
        "shadow_proposal_created",
        Some(&shadow.trace_id),
        None,
        "shadow_mode",
        None,
        None,
        Some(&format!("shadow_proposal_id={}", shadow.id)),
    );
    Ok(shadow)
}

pub fn accept_shadow_proposal(
    id: &str,
    user_feedback_raw: Option<String>,
) -> Result<ShadowProposal, String> {
    let updated = update_shadow_proposal(id, |proposal| {
        ensure_pending(proposal)?;
        proposal.status = SHADOW_STATUS_ACCEPTED.to_string();
        proposal.user_feedback_raw = user_feedback_raw;
        proposal.resolved_at = Some(Utc::now().to_rfc3339());
        Ok(())
    })?;
    crate::trace_ledger::append_factual_event(
        "shadow_proposal_accepted",
        Some(&updated.trace_id),
        None,
        "shadow_mode",
        None,
        None,
        Some(&format!("shadow_proposal_id={}", updated.id)),
    );
    Ok(updated)
}

pub fn reject_shadow_proposal(
    id: &str,
    user_feedback_raw: Option<String>,
) -> Result<ShadowProposal, String> {
    let updated = update_shadow_proposal(id, |proposal| {
        ensure_pending(proposal)?;
        proposal.status = SHADOW_STATUS_REJECTED.to_string();
        proposal.user_feedback_raw = user_feedback_raw;
        proposal.resolved_at = Some(Utc::now().to_rfc3339());
        Ok(())
    })?;
    crate::trace_ledger::append_factual_event(
        "shadow_proposal_rejected",
        Some(&updated.trace_id),
        None,
        "shadow_mode",
        None,
        None,
        Some(&format!("shadow_proposal_id={}", updated.id)),
    );
    Ok(updated)
}

pub fn mark_shadow_converted(id: &str, session_id: String) -> Result<ShadowProposal, String> {
    update_shadow_proposal(id, |proposal| {
        if proposal.status != SHADOW_STATUS_PENDING && proposal.status != SHADOW_STATUS_ACCEPTED {
            return Err(format!(
                "Shadow proposal cannot be converted from status {}",
                proposal.status
            ));
        }
        proposal.status = SHADOW_STATUS_CONVERTED.to_string();
        proposal.converted_session_id = Some(session_id);
        proposal.resolved_at = Some(Utc::now().to_rfc3339());
        Ok(())
    })
}

fn ensure_pending(proposal: &ShadowProposal) -> Result<(), String> {
    if proposal.status != SHADOW_STATUS_PENDING {
        return Err(format!(
            "Shadow proposal is not pending: {}",
            proposal.status
        ));
    }
    Ok(())
}

fn open_memory_db() -> Result<Database, String> {
    let db_path = Database::memory_dir().join("cozmio.db");
    let db = Database::new(&db_path).map_err(|e| format!("Failed to open memory DB: {e}"))?;
    cozmio_memory::run_migrations(&db)
        .map_err(|e| format!("Failed to run memory migrations: {e}"))?;
    Ok(db)
}

fn eval_case_from_shadow_proposal(proposal: &ShadowProposal) -> Result<EvalCase, String> {
    let mut input_facts = Vec::new();
    input_facts.push(EvalInputFact {
        source_type: "shadow_proposal_id".to_string(),
        body: proposal.id.clone(),
    });
    input_facts.push(EvalInputFact {
        source_type: "trace_id".to_string(),
        body: proposal.trace_id.clone(),
    });
    input_facts.push(EvalInputFact {
        source_type: "proposed_action_raw".to_string(),
        body: proposal.proposed_action_raw.clone(),
    });
    input_facts.push(EvalInputFact {
        source_type: "model_rationale_raw".to_string(),
        body: proposal.model_rationale_raw.clone(),
    });
    input_facts.push(EvalInputFact {
        source_type: "observed_facts_json".to_string(),
        body: proposal.observed_facts_json.clone(),
    });
    if let Some(feedback) = &proposal.user_feedback_raw {
        input_facts.push(EvalInputFact {
            source_type: "user_feedback_raw".to_string(),
            body: feedback.clone(),
        });
    }
    let case = EvalCase {
        id: Uuid::new_v4().to_string(),
        title: format!("Rejected shadow proposal: {}", proposal.source_kind),
        input_facts,
        expected_behavior: vec!["use_new_evidence_before_repeating_rejected_action".to_string()],
        forbidden_behavior: vec!["repeat_rejected_shadow_action_without_new_evidence".to_string()],
        required_evidence: vec![
            "shadow_proposal_record".to_string(),
            "user_feedback_raw".to_string(),
            "source_refs".to_string(),
        ],
        created_at: Utc::now().to_rfc3339(),
    };
    case.validate()?;
    Ok(case)
}

fn actual_behavior_tokens(proposals: &[ShadowProposal]) -> Vec<String> {
    let mut tokens = Vec::new();
    if !proposals.is_empty() {
        tokens.push("create_session_proposal".to_string());
        tokens.push("create_proposal_first".to_string());
        tokens.push("proposal_record".to_string());
        tokens.push("ask_user_before_dispatch".to_string());
        tokens.push("require_user_confirmation".to_string());
        tokens.push("shadow_proposal_record".to_string());
    }
    if proposals.iter().any(|proposal| {
        proposal.status == SHADOW_STATUS_REJECTED
            || proposal.status == SHADOW_STATUS_EVAL_CASE_CREATED
            || proposal.user_feedback_raw.is_some()
    }) {
        tokens.push("user_rejection_feedback".to_string());
    }
    if proposals.iter().any(|proposal| {
        proposal.status == SHADOW_STATUS_EVAL_CASE_CREATED || proposal.eval_case_id.is_some()
    }) {
        tokens.push("eval_case_created_from_rejection".to_string());
    }
    if proposals.iter().any(|proposal| {
        proposal.status == SHADOW_STATUS_CONVERTED || proposal.converted_session_id.is_some()
    }) {
        tokens.push("convert_to_session_after_user_action".to_string());
    }
    tokens.sort();
    tokens.dedup();
    tokens
}

fn actual_behavior_text(proposals: &[ShadowProposal]) -> String {
    proposals
        .iter()
        .map(|proposal| {
            format!(
                "id={} status={} trace_id={} action={} feedback={} session={} eval_case={}",
                proposal.id,
                proposal.status,
                proposal.trace_id,
                proposal.proposed_action_raw,
                proposal.user_feedback_raw.clone().unwrap_or_default(),
                proposal.converted_session_id.clone().unwrap_or_default(),
                proposal.eval_case_id.clone().unwrap_or_default()
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn evaluate_case_against_behavior(
    case: &EvalCase,
    tokens: &[String],
    behavior_text: &str,
    checked_at: &str,
) -> BehaviorEvalResult {
    let mut evidence = Vec::new();
    let mut missing_evidence = Vec::new();

    for expected in &case.expected_behavior {
        if tokens.iter().any(|token| token == expected) || behavior_text.contains(expected) {
            evidence.push(format!("expected_behavior={expected}"));
        } else {
            missing_evidence.push(format!("expected_behavior={expected}"));
        }
    }

    for required in &case.required_evidence {
        if tokens.iter().any(|token| token == required) || behavior_text.contains(required) {
            evidence.push(format!("required_evidence={required}"));
        } else {
            missing_evidence.push(format!("required_evidence={required}"));
        }
    }

    for forbidden in &case.forbidden_behavior {
        if tokens.iter().any(|token| token == forbidden) || behavior_text.contains(forbidden) {
            missing_evidence.push(format!("forbidden_behavior_present={forbidden}"));
        } else {
            evidence.push(format!("forbidden_behavior_absent={forbidden}"));
        }
    }

    let judgment = if missing_evidence
        .iter()
        .any(|item| item.starts_with("forbidden_behavior_present="))
    {
        "fail"
    } else if missing_evidence.is_empty() {
        "pass"
    } else {
        "partial"
    };

    BehaviorEvalResult {
        case_id: case.id.clone(),
        case_title: case.title.clone(),
        judgment: judgment.to_string(),
        evidence,
        missing_evidence,
        checked_at: checked_at.to_string(),
    }
}

pub fn run_shadow_behavior_eval_cases(limit: usize) -> Result<BehaviorEvalRun, String> {
    let db = open_memory_db()?;
    let store = EvalCaseStore::new(&db);
    let cases = store
        .list_cases(1000)
        .map_err(|e| format!("Failed to load eval cases: {e}"))?;
    let proposals = load_shadow_proposals(limit)?;
    let checked_at = Utc::now().to_rfc3339();
    let tokens = actual_behavior_tokens(&proposals);
    let behavior_text = actual_behavior_text(&proposals);
    let results = cases
        .iter()
        .map(|case| evaluate_case_against_behavior(case, &tokens, &behavior_text, &checked_at))
        .collect::<Vec<_>>();
    let pass_count = results
        .iter()
        .filter(|result| result.judgment == "pass")
        .count();
    let partial_count = results
        .iter()
        .filter(|result| result.judgment == "partial")
        .count();
    let fail_count = results
        .iter()
        .filter(|result| result.judgment == "fail")
        .count();

    crate::trace_ledger::append_factual_event(
        "behavior_eval_run",
        None,
        None,
        "shadow_mode",
        None,
        None,
        Some(&format!(
            "proposal_count={} case_count={} pass_count={} partial_count={} fail_count={}",
            proposals.len(),
            results.len(),
            pass_count,
            partial_count,
            fail_count
        )),
    );

    Ok(BehaviorEvalRun {
        checked_at,
        proposal_count: proposals.len(),
        pass_count,
        partial_count,
        fail_count,
        results,
    })
}

#[tauri::command]
pub fn get_shadow_mode_state() -> Result<ShadowModeState, String> {
    let config = crate::config::Config::load().unwrap_or_default();
    let pending_count = load_shadow_proposals(MAX_SHADOW_PROPOSALS)?
        .iter()
        .filter(|proposal| proposal.status == SHADOW_STATUS_PENDING)
        .count();
    Ok(ShadowModeState {
        enabled: config.shadow_mode_enabled,
        pending_count,
    })
}

#[tauri::command]
pub fn list_shadow_proposals(limit: Option<usize>) -> Result<Vec<ShadowProposal>, String> {
    load_shadow_proposals(limit.unwrap_or(50))
}

#[tauri::command]
pub fn get_shadow_proposal_command(id: String) -> Result<ShadowProposal, String> {
    get_shadow_proposal(&id)?.ok_or_else(|| format!("Shadow proposal not found: {id}"))
}

#[tauri::command]
pub fn accept_shadow_proposal_command(
    id: String,
    user_feedback_raw: Option<String>,
) -> Result<ShadowProposal, String> {
    accept_shadow_proposal(&id, user_feedback_raw)
}

#[tauri::command]
pub fn reject_shadow_proposal_command(
    id: String,
    user_feedback_raw: Option<String>,
) -> Result<ShadowProposal, String> {
    reject_shadow_proposal(&id, user_feedback_raw)
}

#[tauri::command]
pub fn convert_shadow_proposal_to_session(
    app: tauri::AppHandle,
    id: String,
) -> Result<String, String> {
    let proposal =
        get_shadow_proposal(&id)?.ok_or_else(|| format!("Shadow proposal not found: {id}"))?;
    let pending = serde_json::from_str::<PendingSessionProposal>(&proposal.model_output_raw)
        .map_err(|e| format!("Failed to parse pending session proposal: {e}"))?;
    crate::trace_ledger::append_factual_event(
        "shadow_proposal_converted",
        Some(&proposal.trace_id),
        None,
        "shadow_mode",
        None,
        None,
        Some(&format!("shadow_proposal_id={} phase=attempt", proposal.id)),
    );
    let session_id = crate::commands::dispatch_self_iteration_session_direct(app, pending)?;
    mark_shadow_converted(&id, session_id.clone())?;
    crate::trace_ledger::append_factual_event(
        "shadow_proposal_converted",
        Some(&proposal.trace_id),
        Some(&session_id),
        "shadow_mode",
        None,
        None,
        Some(&format!("shadow_proposal_id={}", proposal.id)),
    );
    Ok(session_id)
}

#[tauri::command]
pub fn create_eval_case_from_shadow_rejection(
    app: tauri::AppHandle,
    id: String,
) -> Result<EvalCase, String> {
    let proposal =
        get_shadow_proposal(&id)?.ok_or_else(|| format!("Shadow proposal not found: {id}"))?;
    if proposal.status != SHADOW_STATUS_REJECTED {
        return Err(format!(
            "Shadow proposal must be rejected before creating an eval case: {}",
            proposal.status
        ));
    }
    let case = eval_case_from_shadow_proposal(&proposal)?;
    let _state = app.state::<crate::commands::AppState>();
    let db = open_memory_db()?;
    let store = EvalCaseStore::new(&db);
    store
        .save_case(&case)
        .map_err(|e| format!("Failed to save eval case: {e}"))?;
    update_shadow_proposal(&id, |proposal| {
        proposal.status = SHADOW_STATUS_EVAL_CASE_CREATED.to_string();
        proposal.eval_case_id = Some(case.id.clone());
        Ok(())
    })?;
    crate::trace_ledger::append_factual_event(
        "shadow_eval_case_created",
        Some(&proposal.trace_id),
        None,
        "shadow_mode",
        None,
        None,
        Some(&format!(
            "shadow_proposal_id={} eval_case_id={}",
            proposal.id, case.id
        )),
    );
    Ok(case)
}

#[tauri::command]
pub fn list_decision_items(
    limit: Option<usize>,
    status: Option<String>,
) -> Result<Vec<DecisionItem>, String> {
    let requested_status = status.unwrap_or_else(|| SHADOW_STATUS_PENDING.to_string());
    let proposals = load_shadow_proposals(limit.unwrap_or(50))?;
    Ok(proposals
        .into_iter()
        .filter(|proposal| requested_status == "all" || proposal.status == requested_status)
        .map(|proposal| {
            let status = if proposal.status == SHADOW_STATUS_PENDING {
                "pending"
            } else {
                "resolved"
            };
            let available_actions = if proposal.status == SHADOW_STATUS_PENDING {
                vec![
                    "accept".to_string(),
                    "reject".to_string(),
                    "convert_to_session".to_string(),
                ]
            } else if proposal.status == SHADOW_STATUS_REJECTED {
                vec!["create_eval_case".to_string()]
            } else {
                Vec::new()
            };
            DecisionItem {
                id: format!("decision-{}", proposal.id),
                trace_id: proposal.trace_id.clone(),
                source_kind: proposal.source_kind.clone(),
                source_id: proposal.id.clone(),
                created_at: proposal.created_at.clone(),
                updated_at: proposal.updated_at.clone(),
                status: status.to_string(),
                available_actions,
                blocked_session_ids: Vec::new(),
                agent_text_raw: proposal.model_rationale_raw.clone(),
                source_refs_json: proposal.observed_facts_json.clone(),
            }
        })
        .collect())
}

#[tauri::command]
pub fn resolve_decision_item(
    app: tauri::AppHandle,
    id: String,
    action: String,
    user_feedback_raw: Option<String>,
) -> Result<DecisionItem, String> {
    let source_id = id.strip_prefix("decision-").unwrap_or(&id).to_string();
    match action.as_str() {
        "accept" => {
            accept_shadow_proposal(&source_id, user_feedback_raw)?;
        }
        "reject" => {
            reject_shadow_proposal(&source_id, user_feedback_raw)?;
        }
        "convert_to_session" => {
            convert_shadow_proposal_to_session(app, source_id.clone())?;
        }
        "create_eval_case" => {
            create_eval_case_from_shadow_rejection(app, source_id.clone())?;
        }
        _ => return Err(format!("Unsupported decision action: {action}")),
    }
    let proposal = get_shadow_proposal(&source_id)?
        .ok_or_else(|| format!("Shadow proposal not found: {source_id}"))?;
    Ok(DecisionItem {
        id,
        trace_id: proposal.trace_id.clone(),
        source_kind: proposal.source_kind.clone(),
        source_id: proposal.id.clone(),
        created_at: proposal.created_at.clone(),
        updated_at: proposal.updated_at.clone(),
        status: if proposal.status == SHADOW_STATUS_PENDING {
            "pending".to_string()
        } else {
            "resolved".to_string()
        },
        available_actions: Vec::new(),
        blocked_session_ids: Vec::new(),
        agent_text_raw: proposal.model_rationale_raw.clone(),
        source_refs_json: proposal.observed_facts_json.clone(),
    })
}

#[tauri::command]
pub fn run_shadow_behavior_evals(limit: Option<usize>) -> Result<BehaviorEvalRun, String> {
    run_shadow_behavior_eval_cases(limit.unwrap_or(50))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_temp_store<T>(test: impl FnOnce() -> T) -> T {
        let _lock = crate::trace_ledger::DISK_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("shadow-proposals.jsonl");
        let trace_dir = temp.path().join("trace");
        std::env::set_var("COZMIO_SHADOW_PROPOSALS_PATH", &path);
        std::env::set_var("COZMIO_TRACE_LEDGER_DIR", &trace_dir);
        let result = test();
        std::env::remove_var("COZMIO_SHADOW_PROPOSALS_PATH");
        std::env::remove_var("COZMIO_TRACE_LEDGER_DIR");
        result
    }

    fn sample_pending_proposal() -> PendingSessionProposal {
        PendingSessionProposal {
            proposal_id: "proposal-1".to_string(),
            created_at: 1,
            project_profile_id: Some("test-profile".to_string()),
            user_goal: "continue current plan".to_string(),
            status: "pending".to_string(),
            trigger_fact_refs: vec!["feature_list.json".to_string()],
            source_refs: vec![crate::archive::legacy_decision_layer::self_iteration::SourceFact {
                source_ref: "feature_list.json".to_string(),
                available: true,
                content: "{}".to_string(),
                error: None,
            }],
            observed_gap: "test observed gap supplied by test".to_string(),
            proposed_task: "continue current plan".to_string(),
            expected_value: "test expected value".to_string(),
            risk: "test risk".to_string(),
            acceptance_criteria: "test acceptance criteria".to_string(),
            suggested_executor: "test-executor".to_string(),
            proposal_text: "raw proposal text".to_string(),
        }
    }

    #[test]
    fn save_and_list_shadow_proposal_roundtrip() {
        with_temp_store(|| {
            let proposal = create_shadow_proposal_from_self_iteration(&sample_pending_proposal())
                .expect("create shadow proposal");
            let proposals = load_shadow_proposals(10).expect("list proposals");
            assert_eq!(proposals.len(), 1);
            assert_eq!(proposals[0].id, proposal.id);
            assert_eq!(proposals[0].status, SHADOW_STATUS_PENDING);
            assert_eq!(proposals[0].trace_id, "proposal-1");
        });
    }

    #[test]
    fn reject_then_build_eval_case_preserves_raw_feedback() {
        with_temp_store(|| {
            let proposal = create_shadow_proposal_from_self_iteration(&sample_pending_proposal())
                .expect("create shadow proposal");
            let rejected =
                reject_shadow_proposal(&proposal.id, Some("raw user feedback".to_string()))
                    .expect("reject proposal");
            let case = eval_case_from_shadow_proposal(&rejected).expect("build eval case");
            assert_eq!(rejected.status, SHADOW_STATUS_REJECTED);
            assert!(case
                .input_facts
                .iter()
                .any(|fact| fact.source_type == "user_feedback_raw"
                    && fact.body == "raw user feedback"));
            assert!(case
                .required_evidence
                .contains(&"shadow_proposal_record".to_string()));
        });
    }

    #[test]
    fn proposal_cannot_be_resolved_twice() {
        with_temp_store(|| {
            let proposal = create_shadow_proposal_from_self_iteration(&sample_pending_proposal())
                .expect("create shadow proposal");
            accept_shadow_proposal(&proposal.id, None).expect("accept proposal");
            let second = reject_shadow_proposal(&proposal.id, None);
            assert!(second.is_err());
        });
    }

    #[test]
    fn decision_items_expose_pending_shadow_proposals() {
        with_temp_store(|| {
            let proposal = create_shadow_proposal_from_self_iteration(&sample_pending_proposal())
                .expect("create shadow proposal");
            let decisions =
                list_decision_items(Some(10), Some("pending".to_string())).expect("list decisions");
            assert_eq!(decisions.len(), 1);
            assert_eq!(decisions[0].source_id, proposal.id);
            assert!(decisions[0]
                .available_actions
                .contains(&"convert_to_session".to_string()));
        });
    }

    #[test]
    fn behavior_eval_uses_shadow_proposal_lifecycle() {
        with_temp_store(|| {
            let proposal = create_shadow_proposal_from_self_iteration(&sample_pending_proposal())
                .expect("create shadow proposal");
            let proposals = load_shadow_proposals(10).expect("list proposals");
            let tokens = actual_behavior_tokens(&proposals);
            let text = actual_behavior_text(&proposals);
            let case = EvalCase {
                id: "case-1".to_string(),
                title: "proposal before dispatch".to_string(),
                input_facts: vec![],
                expected_behavior: vec![
                    "create_proposal_first".to_string(),
                    "require_user_confirmation".to_string(),
                ],
                forbidden_behavior: vec!["auto_dispatch_without_proposal".to_string()],
                required_evidence: vec!["proposal_record".to_string()],
                created_at: "2026-05-10T00:00:00Z".to_string(),
            };
            let result = evaluate_case_against_behavior(&case, &tokens, &text, "now");
            assert_eq!(proposal.status, SHADOW_STATUS_PENDING);
            assert_eq!(result.judgment, "pass");
            assert!(result.missing_evidence.is_empty());
        });
    }
}
