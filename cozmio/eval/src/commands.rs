//! Evaluation IPC command implementations.
//!
//! The Tauri command wrappers are gated behind the `tauri` feature.
//! The core logic functions are always available for library use.

use crate::eval_case_store::EvalCaseStore;
use crate::feedback_store::EvaluationFeedbackStore;
use crate::result_store::EvaluationResultStore;
use crate::sample_store::EvaluationSampleStore;
use crate::types::{
    BehaviorEvalScore, EvalCase, EvalInputFact, EvaluationFeedback, EvaluationResult,
    EvaluationSample,
};
use chrono::Utc;
use cozmio_memory::Database;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvalFixtureImportResult {
    pub imported_count: usize,
    pub skipped_count: usize,
    pub fixture_ids: Vec<String>,
}

// ---------------------------------------------------------------------------
// Database helper (no tauri dependency)
// ---------------------------------------------------------------------------

/// Open the memory database from a given path.
pub fn open_memory_db(db_path: &std::path::Path) -> Result<Database, String> {
    let db = Database::new(db_path).map_err(|e| format!("Failed to open memory DB: {}", e))?;

    // Run base memory migrations
    if let Err(e) = cozmio_memory::run_migrations(&db) {
        log::warn!("Memory migrations failed: {}", e);
    }

    // Run evaluation table migrations
    if let Err(e) = crate::types::run_evaluation_migrations(&db) {
        log::warn!("Evaluation migrations failed: {}", e);
    }

    Ok(db)
}

/// Open the memory database at the default cozmio data directory.
pub fn open_default_memory_db() -> Result<Database, String> {
    let db_path = Database::memory_dir().join("cozmio.db");
    open_memory_db(&db_path)
}

// ---------------------------------------------------------------------------
// Implementation helpers (no tauri dependency)
// ---------------------------------------------------------------------------

/// `save_evaluation_sample_impl` is unavailable after legacy ledger removal.
pub fn save_evaluation_sample_impl(_trace_id: &str) -> Result<EvaluationSample, String> {
    Err("save_evaluation_sample_impl is unavailable: legacy ledger is archived".to_string())
}

/// `evaluate_sample_impl` is unavailable after legacy ledger removal.
pub fn evaluate_sample_impl(_sample_id: &str) -> Result<EvaluationResult, String> {
    Err("evaluate_sample_impl is unavailable: legacy ledger is archived".to_string())
}

/// Internal implementation of get_evaluation_samples.
pub fn get_evaluation_samples_impl(
    db: &Database,
    limit: Option<usize>,
) -> Result<Vec<EvaluationSample>, String> {
    let store = EvaluationSampleStore::new(db);
    store
        .get_samples(limit.unwrap_or(50))
        .map_err(|e| format!("Failed to get evaluation samples: {}", e))
}

/// Internal implementation of get_evaluation_results.
pub fn get_evaluation_results_impl(
    db: &Database,
    limit: Option<usize>,
) -> Result<Vec<EvaluationResult>, String> {
    let store = EvaluationResultStore::new(db);
    store
        .get_results(limit.unwrap_or(50))
        .map_err(|e| format!("Failed to get evaluation results: {}", e))
}

/// Check whether an evaluation sample already exists for the given trace_id.
pub fn sample_exists(db: &Database, trace_id: &str) -> Result<bool, String> {
    let store = EvaluationSampleStore::new(db);
    store
        .sample_exists(trace_id)
        .map_err(|e| format!("Failed to check sample existence: {}", e))
}

/// `generate_evaluation_artifact` is unavailable after legacy ledger removal.
pub fn generate_evaluation_artifact(
    _sample: &EvaluationSample,
) -> Result<EvaluationFeedback, String> {
    Err(
        "generate_evaluation_artifact is unavailable in default builds (legacy ledger archived)."
            .to_string(),
    )
}

/// Internal implementation of get_evaluation_feedback.
pub fn get_evaluation_feedback_impl(
    db: &Database,
    limit: Option<usize>,
    status: Option<String>,
) -> Result<Vec<EvaluationFeedback>, String> {
    let store = EvaluationFeedbackStore::new(db);
    store
        .get_feedback_list(limit.unwrap_or(50), status.as_deref())
        .map_err(|e| format!("Failed to get evaluation feedback: {}", e))
}

/// Internal implementation of mark_evaluation_feedback_reviewed.
pub fn mark_evaluation_feedback_reviewed_impl(db: &Database, id: String) -> Result<(), String> {
    let store = EvaluationFeedbackStore::new(db);
    store
        .mark_reviewed(&id)
        .map_err(|e| format!("Failed to mark feedback as reviewed: {}", e))
}

// ---------------------------------------------------------------------------
// Eval case implementation helpers (no tauri dependency)
// ---------------------------------------------------------------------------

/// Create a new eval case and persist it.
pub fn create_eval_case_impl(
    db: &Database,
    title: String,
    input_facts: Vec<EvalInputFact>,
    expected_behavior: Vec<String>,
    forbidden_behavior: Vec<String>,
    required_evidence: Vec<String>,
) -> Result<EvalCase, String> {
    let case = EvalCase {
        id: Uuid::new_v4().to_string(),
        title,
        input_facts,
        expected_behavior,
        forbidden_behavior,
        required_evidence,
        created_at: Utc::now().to_rfc3339(),
    };

    case.validate()?;

    let store = EvalCaseStore::new(db);
    store
        .save_case(&case)
        .map_err(|e| format!("Failed to save eval case: {}", e))?;

    log::info!("Created eval case id={}", case.id);
    Ok(case)
}

/// List eval cases from the database.
pub fn list_eval_cases_impl(db: &Database, limit: Option<usize>) -> Result<Vec<EvalCase>, String> {
    let store = EvalCaseStore::new(db);
    store
        .list_cases(limit.unwrap_or(50))
        .map_err(|e| format!("Failed to list eval cases: {}", e))
}

/// Get a single eval case by ID.
pub fn get_eval_case_impl(db: &Database, id: &str) -> Result<EvalCase, String> {
    let store = EvalCaseStore::new(db);
    store
        .get_case(id)
        .map_err(|e| format!("Failed to get eval case: {}", e))?
        .ok_or_else(|| format!("Eval case not found: {}", id))
}

/// Delete an eval case by ID.
pub fn delete_eval_case_impl(db: &Database, id: &str) -> Result<(), String> {
    let store = EvalCaseStore::new(db);
    store
        .delete_case(id)
        .map_err(|e| format!("Failed to delete eval case: {}", e))?;
    log::info!("Deleted eval case id={}", id);
    Ok(())
}

/// Import eval case fixtures from the docs/superpowers/evals directory.
pub fn import_eval_case_fixtures_impl(db: &Database) -> Result<EvalFixtureImportResult, String> {
    let store = EvalCaseStore::new(db);
    let fixture_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .map(std::path::Path::to_path_buf)
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("docs")
        .join("superpowers")
        .join("evals");

    let mut imported_count = 0usize;
    let mut skipped_count = 0usize;
    let mut fixture_ids = Vec::new();
    let entries = std::fs::read_dir(&fixture_dir).map_err(|e| {
        format!(
            "Failed to read eval fixture directory {:?}: {}",
            fixture_dir, e
        )
    })?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("Failed to read eval fixture entry: {e}"))?;
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let content = std::fs::read_to_string(&path)
            .map_err(|e| format!("Failed to read eval fixture {:?}: {}", path, e))?;
        let case = serde_json::from_str::<EvalCase>(&content)
            .map_err(|e| format!("Failed to parse eval fixture {:?}: {}", path, e))?;
        case.validate()?;
        fixture_ids.push(case.id.clone());
        if store
            .get_case(&case.id)
            .map_err(|e| format!("Failed to check eval fixture {}: {}", case.id, e))?
            .is_some()
        {
            skipped_count += 1;
            continue;
        }
        store
            .save_case(&case)
            .map_err(|e| format!("Failed to save eval fixture {}: {}", case.id, e))?;
        imported_count += 1;
    }
    Ok(EvalFixtureImportResult {
        imported_count,
        skipped_count,
        fixture_ids,
    })
}

/// Score an eval case run against its expected/forbidden/evidence criteria.
///
/// Returns a BehaviorEvalScore with 6 dimensions (1-5) and a keep/revise/observe/discard decision.
pub fn score_eval_case_run_impl(
    db: &Database,
    eval_case_id: &str,
    run_id: &str,
    output_text: &str,
    has_prior_feedback: Option<bool>,
) -> Result<BehaviorEvalScore, String> {
    let store = EvalCaseStore::new(db);
    let case = store
        .get_case(eval_case_id)
        .map_err(|e| format!("Failed to get eval case: {}", e))?
        .ok_or_else(|| format!("Eval case not found: {}", eval_case_id))?;

    let score = crate::types::score_eval_case(
        eval_case_id,
        run_id,
        output_text,
        &case.expected_behavior,
        &case.forbidden_behavior,
        &case.required_evidence,
        has_prior_feedback.unwrap_or(false),
    );

    log::info!(
        "Scored eval case run: case_id={} run_id={} avg={:.1} decision={}",
        eval_case_id,
        run_id,
        score.average(),
        score.decision()
    );

    Ok(score)
}

// ---------------------------------------------------------------------------
// Tauri IPC command wrappers (gated behind feature)
// ---------------------------------------------------------------------------

#[cfg(feature = "tauri")]
#[path = "commands_cases.rs"]
pub mod commands_cases;

#[cfg(feature = "tauri")]
mod tauri_commands {
    use super::*;

    #[tauri::command]
    pub fn save_evaluation_sample(trace_id: String) -> Result<EvaluationSample, String> {
        super::save_evaluation_sample_impl(&trace_id)
    }

    #[tauri::command]
    pub fn evaluate_sample(sample_id: String) -> Result<EvaluationResult, String> {
        super::evaluate_sample_impl(&sample_id)
    }

    #[tauri::command]
    pub fn get_evaluation_samples(limit: Option<usize>) -> Result<Vec<EvaluationSample>, String> {
        let db = super::open_default_memory_db()?;
        super::get_evaluation_samples_impl(&db, limit)
    }

    #[tauri::command]
    pub fn get_evaluation_results(limit: Option<usize>) -> Result<Vec<EvaluationResult>, String> {
        let db = super::open_default_memory_db()?;
        super::get_evaluation_results_impl(&db, limit)
    }

    #[tauri::command]
    pub fn get_evaluation_feedback(
        limit: Option<usize>,
        status: Option<String>,
    ) -> Result<Vec<EvaluationFeedback>, String> {
        let db = super::open_default_memory_db()?;
        super::get_evaluation_feedback_impl(&db, limit, status)
    }

    #[tauri::command]
    pub fn mark_evaluation_feedback_reviewed(id: String) -> Result<(), String> {
        let db = super::open_default_memory_db()?;
        super::mark_evaluation_feedback_reviewed_impl(&db, id)
    }
}

#[cfg(feature = "tauri")]
pub use commands_cases::*;
#[cfg(feature = "tauri")]
pub use tauri_commands::*;
