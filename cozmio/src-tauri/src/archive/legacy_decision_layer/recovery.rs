//! Recovery Loop Module
//!
//! Classifies session failures and recommends recovery actions.
//! Provides JSONL persistence for recovery records and IPC commands
//! for integration with the desktop workstation UI.

use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::sync::Mutex;
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const MAX_RECOVERY_RECORDS: usize = 1000;

static RECOVERY_STORE_LOCK: Mutex<()> = Mutex::new(());

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum FailureType {
    ContextInsufficient,
    UserGoalUnclear,
    PermissionBlocked,
    ExecutorUnavailable,
    ExecutorFailed,
    TestsFailed,
    VerificationMissing,
    MemoryConflict,
    ModelOverreach,
    ProjectStateChanged,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum RecoveryAction {
    AskUser,
    GatherContext,
    RetrySameExecutor,
    SwitchExecutor,
    RunVerification,
    CreateEvalCase,
    MarkMemorySuspect,
    StopAndHandOff,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecoveryRecord {
    pub id: String,
    pub session_id: String,
    pub failure_type: FailureType,
    pub failure_detail: String,
    pub recovery_action: RecoveryAction,
    pub recovery_detail: String,
    pub created_at: String,
    /// "pending" | "attempted" | "succeeded" | "failed"
    pub status: String,
}

// ---------------------------------------------------------------------------
// Failure classification
// ---------------------------------------------------------------------------

/// Classify a session failure from its error message and status.
///
/// Pattern-matches on lowercase error keywords to determine the most likely
/// `FailureType`. Falls back to `ExecutorFailed` when no pattern matches.
pub fn classify_failure(error_message: &str, session_status: &str) -> FailureType {
    // Only match on the error message, not the session status.
    // Session status "failed" contains "fail" which would false-match TestsFailed.
    let msg = error_message.to_lowercase();

    if msg.contains("permission") || msg.contains("denied") || msg.contains("forbidden") {
        return FailureType::PermissionBlocked;
    }
    if msg.contains("timeout") || msg.contains("unavailable") || msg.contains("connection") {
        return FailureType::ExecutorUnavailable;
    }
    if msg.contains("test failure") || msg.contains("test failed") || msg.contains("assertion") {
        return FailureType::TestsFailed;
    }
    if msg.contains("verification") || msg.contains("verify") {
        return FailureType::VerificationMissing;
    }
    if msg.contains("context") || msg.contains("insufficient") || msg.contains("truncated") {
        return FailureType::ContextInsufficient;
    }
    if msg.contains("memory") || msg.contains("conflict") || msg.contains("overwrite") {
        return FailureType::MemoryConflict;
    }
    if msg.contains("overreach") || msg.contains("unauthorized") || msg.contains("unexpected") {
        return FailureType::ModelOverreach;
    }

    FailureType::ExecutorFailed
}

/// Recommend a recovery action for a given failure type.
///
/// Returns `(action, explanation)` where the explanation describes why this
/// action was chosen and what the caller should do next.
pub fn recommend_recovery(failure_type: &FailureType) -> (RecoveryAction, String) {
    match failure_type {
        FailureType::ContextInsufficient => (
            RecoveryAction::GatherContext,
            "The executor lacked enough context to complete the task. Gather additional context (window facts, memory, user intent) and retry.".to_string(),
        ),
        FailureType::UserGoalUnclear => (
            RecoveryAction::AskUser,
            "The user goal was ambiguous or underspecified. Ask the user to clarify what they want before proceeding.".to_string(),
        ),
        FailureType::PermissionBlocked => (
            RecoveryAction::StopAndHandOff,
            "A permission or access error was encountered. The executor cannot proceed automatically; hand off to the user.".to_string(),
        ),
        FailureType::ExecutorUnavailable => (
            RecoveryAction::RetrySameExecutor,
            "The executor was temporarily unavailable (timeout, connection issue). Retry with the same executor after a brief wait.".to_string(),
        ),
        FailureType::ExecutorFailed => (
            RecoveryAction::SwitchExecutor,
            "The executor failed for an unknown reason. Consider switching to a different executor or retrying after investigation.".to_string(),
        ),
        FailureType::TestsFailed => (
            RecoveryAction::RunVerification,
            "Tests or assertions failed. Re-run verification to confirm the failure and gather evidence for debugging.".to_string(),
        ),
        FailureType::VerificationMissing => (
            RecoveryAction::RunVerification,
            "Verification was not completed. Run the verification step before declaring the task done.".to_string(),
        ),
        FailureType::MemoryConflict => (
            RecoveryAction::MarkMemorySuspect,
            "A memory conflict was detected. Mark the conflicting memory entries as suspect and review before proceeding.".to_string(),
        ),
        FailureType::ModelOverreach => (
            RecoveryAction::CreateEvalCase,
            "The model attempted an action outside its expected bounds. Create an eval case to prevent recurrence.".to_string(),
        ),
        FailureType::ProjectStateChanged => (
            RecoveryAction::GatherContext,
            "The project state changed since the task started. Re-gather context and reassess before retrying.".to_string(),
        ),
    }
}

// ---------------------------------------------------------------------------
// JSONL store
// ---------------------------------------------------------------------------

fn recovery_store_path() -> PathBuf {
    if let Ok(path) = std::env::var("COZMIO_RECOVERY_STORE_PATH") {
        return PathBuf::from(path);
    }
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("cozmio")
        .join("recovery")
        .join("recovery-records.jsonl")
}

fn load_all_unlocked() -> Result<Vec<RecoveryRecord>, String> {
    let path = recovery_store_path();
    let file = match fs::File::open(&path) {
        Ok(file) => file,
        Err(_) => return Ok(Vec::new()),
    };
    let reader = BufReader::new(file);
    let mut records = Vec::new();
    for line in reader.lines() {
        let line = line.map_err(|e| format!("Failed to read recovery record line: {e}"))?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let record = serde_json::from_str::<RecoveryRecord>(trimmed)
            .map_err(|e| format!("Failed to parse recovery record: {e}"))?;
        records.push(record);
    }
    if records.len() > MAX_RECOVERY_RECORDS {
        let drop_count = records.len() - MAX_RECOVERY_RECORDS;
        records.drain(0..drop_count);
    }
    Ok(records)
}

fn rewrite_all_unlocked(records: &[RecoveryRecord]) -> Result<(), String> {
    let path = recovery_store_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create recovery store directory: {e}"))?;
    }
    let mut content = String::new();
    for record in records {
        let line = serde_json::to_string(record)
            .map_err(|e| format!("Failed to serialize recovery record: {e}"))?;
        content.push_str(&line);
        content.push('\n');
    }
    fs::write(path, content).map_err(|e| format!("Failed to write recovery records: {e}"))
}

fn append_unlocked(record: &RecoveryRecord) -> Result<(), String> {
    let path = recovery_store_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create recovery store directory: {e}"))?;
    }
    let line = serde_json::to_string(record)
        .map_err(|e| format!("Failed to serialize recovery record: {e}"))?;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| format!("Failed to open recovery store: {e}"))?;
    writeln!(file, "{line}").map_err(|e| format!("Failed to append recovery record: {e}"))
}

/// Save a recovery record to the store.
fn save_record(record: &RecoveryRecord) -> Result<(), String> {
    let _guard = RECOVERY_STORE_LOCK
        .lock()
        .map_err(|_| String::from("recovery store lock poisoned"))?;
    let mut records = load_all_unlocked()?;
    records.retain(|existing| existing.id != record.id);
    records.push(record.clone());
    if records.len() > MAX_RECOVERY_RECORDS {
        let drop_count = records.len() - MAX_RECOVERY_RECORDS;
        records.drain(0..drop_count);
        rewrite_all_unlocked(&records)
    } else {
        append_unlocked(record)
    }
}

/// Create and persist a recovery record from the given failure classification.
///
/// This is the non-IPC entry point for internal callers (e.g. main_loop).
pub fn record_recovery(
    trace_id: &str,
    failure_type: &FailureType,
    recovery_action: &RecoveryAction,
    recovery_detail: &str,
) -> Result<RecoveryRecord, String> {
    let record = RecoveryRecord {
        id: trace_id.to_string(),
        session_id: String::new(), // main_loop doesn't have session context
        failure_type: failure_type.clone(),
        failure_detail: format!("{:?}", failure_type),
        recovery_action: recovery_action.clone(),
        recovery_detail: recovery_detail.to_string(),
        created_at: Utc::now().to_rfc3339(),
        status: "pending".to_string(),
    };
    save_record(&record)?;

    // Mechanical trigger: count recovery events for self-iteration proposal
    crate::archive::legacy_decision_layer::self_iteration::self_iteration_trigger().record_recovery();

    Ok(record)
}

/// Create a decision item from a recovery record and persist it to the decision queue.
///
/// This bridges the recovery loop into the decision queue: after a failure is
/// classified and a recovery action recommended, this function creates a visible
/// decision item so the user can choose how to proceed.
///
/// Returns the created DecisionItem.
pub fn create_recovery_decision(
    record: &RecoveryRecord,
) -> Result<crate::archive::legacy_decision_layer::decision_queue::DecisionItem, String> {
    let title = format!("Recovery needed: {:?}", record.failure_type);
    let reason = format!(
        "failure_type={:?} failure_detail=\"{}\" recovery_action={:?}",
        record.failure_type,
        clip_factual(&record.failure_detail, 200),
        record.recovery_action
    );
    let recommended = format!("{:?}", record.recovery_action);
    let decision = crate::archive::legacy_decision_layer::decision_queue::create_decision(
        &record.id,
        "recovery_needed",
        &record.id,
        &title,
        &reason,
        &recommended,
        vec![
            "retry".to_string(),
            "skip".to_string(),
            "ask_user".to_string(),
        ],
        vec![],
        "medium",
    );
    crate::archive::legacy_decision_layer::decision_queue::append_decision(&decision)?;
    Ok(decision)
}

/// Record the outcome of a recovery attempt.
///
/// Updates the recovery record status and appends a factual trace event.
pub fn record_recovery_outcome(
    recovery_id: &str,
    outcome: &str,
    detail: Option<&str>,
) -> Result<(), String> {
    let valid_outcomes = ["attempted", "succeeded", "failed"];
    if !valid_outcomes.contains(&outcome) {
        return Err(format!(
            "Invalid outcome '{}'. Must be one of: {:?}",
            outcome, valid_outcomes
        ));
    }
    update_status(recovery_id, outcome)?;

    crate::trace_ledger::append_factual_event(
        "recovery_outcome_recorded",
        None,
        None,
        "recovery",
        None,
        None,
        Some(&format!(
            "recovery_id={} outcome={} detail={}",
            recovery_id,
            outcome,
            detail.unwrap_or("-")
        )),
    );

    log::info!(
        "Recorded recovery outcome: id={} outcome={} detail={}",
        recovery_id,
        outcome,
        detail.unwrap_or("-")
    );
    Ok(())
}

fn clip_factual(value: &str, max_chars: usize) -> String {
    let text = value.trim().replace(['\r', '\n'], " ");
    let clipped: String = text.chars().take(max_chars).collect();
    if text.chars().count() > max_chars {
        format!("{clipped}...")
    } else {
        clipped
    }
}

/// Load all recovery records, sorted by created_at descending.
pub fn load_all() -> Result<Vec<RecoveryRecord>, String> {
    let _guard = RECOVERY_STORE_LOCK
        .lock()
        .map_err(|_| String::from("recovery store lock poisoned"))?;
    let mut records = load_all_unlocked()?;
    records.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(records)
}

/// Load only records with status "pending".
pub fn list_pending() -> Result<Vec<RecoveryRecord>, String> {
    let records = load_all()?;
    Ok(records
        .into_iter()
        .filter(|r| r.status == "pending")
        .collect())
}

/// Update the status of a recovery record by id.
fn update_status(id: &str, new_status: &str) -> Result<(), String> {
    let valid_statuses = ["pending", "attempted", "succeeded", "failed"];
    if !valid_statuses.contains(&new_status) {
        return Err(format!(
            "Invalid status '{}'. Must be one of: {:?}",
            new_status, valid_statuses
        ));
    }
    let _guard = RECOVERY_STORE_LOCK
        .lock()
        .map_err(|_| String::from("recovery store lock poisoned"))?;
    let mut records = load_all_unlocked()?;
    let record = records
        .iter_mut()
        .find(|r| r.id == id)
        .ok_or_else(|| format!("Recovery record not found: {id}"))?;
    record.status = new_status.to_string();
    rewrite_all_unlocked(&records)
}

// ---------------------------------------------------------------------------
// IPC commands
// ---------------------------------------------------------------------------

/// Analyze a session failure: classify it, recommend a recovery action,
/// persist the record, and return it.
#[tauri::command]
pub fn analyze_session_failure(
    session_id: String,
    error_message: String,
    session_status: String,
) -> Result<RecoveryRecord, String> {
    let failure_type = classify_failure(&error_message, &session_status);
    let (recovery_action, recovery_detail) = recommend_recovery(&failure_type);
    let now = Utc::now().to_rfc3339();
    let record = RecoveryRecord {
        id: format!("recovery-{}", Uuid::new_v4()),
        session_id,
        failure_type,
        failure_detail: error_message,
        recovery_action,
        recovery_detail,
        created_at: now,
        status: "pending".to_string(),
    };
    save_record(&record)?;

    crate::trace_ledger::append_factual_event(
        "recovery_record_created",
        Some(&record.session_id),
        None,
        "recovery",
        None,
        None,
        Some(&format!(
            "recovery_record_id={} failure_type={:?} action={:?}",
            record.id, record.failure_type, record.recovery_action
        )),
    );

    log::info!(
        "Created recovery record id={} session_id={} failure_type={:?} action={:?}",
        record.id,
        record.session_id,
        record.failure_type,
        record.recovery_action
    );

    Ok(record)
}

/// List recovery records, optionally filtered by status.
#[tauri::command]
pub fn list_recovery_records(status: Option<String>) -> Result<Vec<RecoveryRecord>, String> {
    let records = load_all()?;
    match status {
        Some(filter) => Ok(records.into_iter().filter(|r| r.status == filter).collect()),
        None => Ok(records),
    }
}

/// Update the status of a recovery record.
#[tauri::command]
pub fn update_recovery_status(id: String, status: String) -> Result<(), String> {
    let valid_statuses = ["pending", "attempted", "succeeded", "failed"];
    if !valid_statuses.contains(&status.as_str()) {
        return Err(format!(
            "Invalid status '{}'. Must be one of: {:?}",
            status, valid_statuses
        ));
    }
    update_status(&id, &status)?;

    crate::trace_ledger::append_factual_event(
        "recovery_status_updated",
        None,
        None,
        "recovery",
        None,
        None,
        Some(&format!("recovery_record_id={} new_status={}", id, status)),
    );

    log::info!("Updated recovery record id={} status={}", id, status);
    Ok(())
}

/// Record the outcome of a recovery attempt (IPC command).
#[tauri::command]
pub fn record_recovery_outcome_command(
    recovery_id: String,
    outcome: String,
    detail: Option<String>,
) -> Result<(), String> {
    record_recovery_outcome(&recovery_id, &outcome, detail.as_deref())
}

/// Analyze a failure, create a recovery record, AND create a decision item
/// in one call. This is the full recovery-to-decision bridge for main_loop.
///
/// Returns (RecoveryRecord, DecisionItem).
pub fn create_recovery_decision_from_failure(
    trace_id: &str,
    error_message: &str,
    session_status: &str,
) -> Result<
    (
        RecoveryRecord,
        crate::archive::legacy_decision_layer::decision_queue::DecisionItem,
    ),
    String,
> {
    let failure_type = classify_failure(error_message, session_status);
    let (recovery_action, explanation) = recommend_recovery(&failure_type);
    let record = record_recovery(trace_id, &failure_type, &recovery_action, &explanation)?;
    let decision = create_recovery_decision(&record)?;
    Ok((record, decision))
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn with_temp_store<T>(test: impl FnOnce() -> T) -> T {
        let _lock = crate::trace_ledger::DISK_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("recovery-records.jsonl");
        let trace_dir = temp.path().join("trace");
        let decisions_path = temp.path().join("decisions.jsonl");
        std::env::set_var("COZMIO_RECOVERY_STORE_PATH", &path);
        std::env::set_var("COZMIO_TRACE_LEDGER_DIR", &trace_dir);
        std::env::set_var("COZMIO_DECISIONS_PATH", &decisions_path);
        let result = test();
        std::env::remove_var("COZMIO_RECOVERY_STORE_PATH");
        std::env::remove_var("COZMIO_TRACE_LEDGER_DIR");
        std::env::remove_var("COZMIO_DECISIONS_PATH");
        result
    }

    #[test]
    fn classify_permission_denied() {
        assert_eq!(
            classify_failure("Permission denied to access file", "failed"),
            FailureType::PermissionBlocked
        );
        assert_eq!(
            classify_failure("operation forbidden", "failed"),
            FailureType::PermissionBlocked
        );
    }

    #[test]
    fn classify_timeout_unavailable() {
        assert_eq!(
            classify_failure("connection timeout", "failed"),
            FailureType::ExecutorUnavailable
        );
        assert_eq!(
            classify_failure("service unavailable", "failed"),
            FailureType::ExecutorUnavailable
        );
    }

    #[test]
    fn classify_tests_failed() {
        assert_eq!(
            classify_failure("3 test failures in suite", "failed"),
            FailureType::TestsFailed
        );
        assert_eq!(
            classify_failure("assertion error at line 42", "failed"),
            FailureType::TestsFailed
        );
    }

    #[test]
    fn classify_verification_missing() {
        assert_eq!(
            classify_failure("verification step was skipped", "completed"),
            FailureType::VerificationMissing
        );
    }

    #[test]
    fn classify_context_insufficient() {
        assert_eq!(
            classify_failure("context window truncated", "failed"),
            FailureType::ContextInsufficient
        );
        assert_eq!(
            classify_failure("insufficient information to proceed", "failed"),
            FailureType::ContextInsufficient
        );
    }

    #[test]
    fn classify_memory_conflict() {
        assert_eq!(
            classify_failure("memory conflict detected", "failed"),
            FailureType::MemoryConflict
        );
    }

    #[test]
    fn classify_model_overreach() {
        assert_eq!(
            classify_failure("unexpected action outside scope", "failed"),
            FailureType::ModelOverreach
        );
    }

    #[test]
    fn classify_default_executor_failed() {
        assert_eq!(
            classify_failure("something went wrong", "failed"),
            FailureType::ExecutorFailed
        );
    }

    #[test]
    fn recommend_recovery_returns_correct_action() {
        let (action, detail) = recommend_recovery(&FailureType::PermissionBlocked);
        assert_eq!(action, RecoveryAction::StopAndHandOff);
        assert!(!detail.is_empty());

        let (action, _) = recommend_recovery(&FailureType::ContextInsufficient);
        assert_eq!(action, RecoveryAction::GatherContext);

        let (action, _) = recommend_recovery(&FailureType::UserGoalUnclear);
        assert_eq!(action, RecoveryAction::AskUser);

        let (action, _) = recommend_recovery(&FailureType::TestsFailed);
        assert_eq!(action, RecoveryAction::RunVerification);

        let (action, _) = recommend_recovery(&FailureType::ModelOverreach);
        assert_eq!(action, RecoveryAction::CreateEvalCase);
    }

    #[test]
    fn save_and_load_recovery_record_roundtrip() {
        with_temp_store(|| {
            let record = RecoveryRecord {
                id: "recovery-test-1".to_string(),
                session_id: "session-1".to_string(),
                failure_type: FailureType::ExecutorFailed,
                failure_detail: "test error".to_string(),
                recovery_action: RecoveryAction::SwitchExecutor,
                recovery_detail: "switch executor explanation".to_string(),
                created_at: "2026-05-10T00:00:00Z".to_string(),
                status: "pending".to_string(),
            };
            save_record(&record).expect("save record");
            let records = load_all().expect("load all");
            assert_eq!(records.len(), 1);
            assert_eq!(records[0].id, "recovery-test-1");
            assert_eq!(records[0].session_id, "session-1");
            assert_eq!(records[0].failure_type, FailureType::ExecutorFailed);
            assert_eq!(records[0].status, "pending");
        });
    }

    #[test]
    fn list_pending_filters_correctly() {
        with_temp_store(|| {
            let record1 = RecoveryRecord {
                id: "recovery-pending-1".to_string(),
                session_id: "session-1".to_string(),
                failure_type: FailureType::ExecutorFailed,
                failure_detail: "error 1".to_string(),
                recovery_action: RecoveryAction::SwitchExecutor,
                recovery_detail: "detail 1".to_string(),
                created_at: "2026-05-10T00:00:00Z".to_string(),
                status: "pending".to_string(),
            };
            let record2 = RecoveryRecord {
                id: "recovery-succeeded-1".to_string(),
                session_id: "session-2".to_string(),
                failure_type: FailureType::TestsFailed,
                failure_detail: "error 2".to_string(),
                recovery_action: RecoveryAction::RunVerification,
                recovery_detail: "detail 2".to_string(),
                created_at: "2026-05-10T01:00:00Z".to_string(),
                status: "succeeded".to_string(),
            };
            save_record(&record1).expect("save record1");
            save_record(&record2).expect("save record2");

            let pending = list_pending().expect("list pending");
            assert_eq!(pending.len(), 1);
            assert_eq!(pending[0].id, "recovery-pending-1");
        });
    }

    #[test]
    fn update_status_works() {
        with_temp_store(|| {
            let record = RecoveryRecord {
                id: "recovery-update-1".to_string(),
                session_id: "session-1".to_string(),
                failure_type: FailureType::ExecutorFailed,
                failure_detail: "error".to_string(),
                recovery_action: RecoveryAction::SwitchExecutor,
                recovery_detail: "detail".to_string(),
                created_at: "2026-05-10T00:00:00Z".to_string(),
                status: "pending".to_string(),
            };
            save_record(&record).expect("save record");
            update_status("recovery-update-1", "attempted").expect("update status");

            let records = load_all().expect("load all");
            assert_eq!(records.len(), 1);
            assert_eq!(records[0].status, "attempted");
        });
    }

    #[test]
    fn update_status_rejects_invalid() {
        with_temp_store(|| {
            let record = RecoveryRecord {
                id: "recovery-invalid-1".to_string(),
                session_id: "session-1".to_string(),
                failure_type: FailureType::ExecutorFailed,
                failure_detail: "error".to_string(),
                recovery_action: RecoveryAction::SwitchExecutor,
                recovery_detail: "detail".to_string(),
                created_at: "2026-05-10T00:00:00Z".to_string(),
                status: "pending".to_string(),
            };
            save_record(&record).expect("save record");
            let result = update_status("recovery-invalid-1", "bogus");
            assert!(result.is_err());
        });
    }

    #[test]
    fn create_recovery_decision_from_record() {
        with_temp_store(|| {
            let record = RecoveryRecord {
                id: "recovery-bridge-1".to_string(),
                session_id: "session-1".to_string(),
                failure_type: FailureType::ExecutorFailed,
                failure_detail: "executor crashed".to_string(),
                recovery_action: RecoveryAction::SwitchExecutor,
                recovery_detail: "switch to another executor".to_string(),
                created_at: "2026-05-10T00:00:00Z".to_string(),
                status: "pending".to_string(),
            };
            save_record(&record).expect("save record");

            let decision = create_recovery_decision(&record).expect("create decision");
            assert!(decision.id.starts_with("decision-"));
            assert_eq!(decision.source_kind, "recovery_needed");
            assert_eq!(decision.source_id, "recovery-bridge-1");
            assert!(decision.title.contains("ExecutorFailed"));
            assert_eq!(decision.status, "pending");

            // Verify decision was persisted
            let decisions = crate::archive::legacy_decision_layer::decision_queue::load_all()
                .expect("load decisions");
            assert_eq!(decisions.len(), 1);
            assert_eq!(decisions[0].id, decision.id);
        });
    }

    #[test]
    fn record_recovery_outcome_updates_status() {
        with_temp_store(|| {
            let record = RecoveryRecord {
                id: "recovery-outcome-1".to_string(),
                session_id: "session-1".to_string(),
                failure_type: FailureType::ExecutorFailed,
                failure_detail: "error".to_string(),
                recovery_action: RecoveryAction::SwitchExecutor,
                recovery_detail: "detail".to_string(),
                created_at: "2026-05-10T00:00:00Z".to_string(),
                status: "pending".to_string(),
            };
            save_record(&record).expect("save record");

            record_recovery_outcome("recovery-outcome-1", "succeeded", Some("switched executor"))
                .expect("record outcome");

            let records = load_all().expect("load all");
            assert_eq!(records.len(), 1);
            assert_eq!(records[0].status, "succeeded");
        });
    }

    #[test]
    fn record_recovery_outcome_rejects_invalid() {
        with_temp_store(|| {
            let result = record_recovery_outcome("nonexistent", "bogus", None);
            assert!(result.is_err());
        });
    }

    #[test]
    fn create_recovery_decision_from_failure_full_chain() {
        with_temp_store(|| {
            let (record, decision) = create_recovery_decision_from_failure(
                "trace-full-chain",
                "connection timeout to executor",
                "failed",
            )
            .expect("full chain");

            // Recovery record created
            assert_eq!(record.id, "trace-full-chain");
            assert_eq!(record.failure_type, FailureType::ExecutorUnavailable);
            assert_eq!(record.recovery_action, RecoveryAction::RetrySameExecutor);
            assert_eq!(record.status, "pending");

            // Decision item created
            assert!(decision.id.starts_with("decision-"));
            assert_eq!(decision.source_kind, "recovery_needed");
            assert_eq!(decision.source_id, "trace-full-chain");
            assert_eq!(decision.status, "pending");

            // Both persisted
            let records = load_all().expect("load records");
            assert_eq!(records.len(), 1);
            let decisions = crate::archive::legacy_decision_layer::decision_queue::load_all()
                .expect("load decisions");
            assert_eq!(decisions.len(), 1);
        });
    }
}
