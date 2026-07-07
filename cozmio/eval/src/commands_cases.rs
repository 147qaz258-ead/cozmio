use super::*;

#[tauri::command]
pub fn create_eval_case(
    _app: tauri::AppHandle,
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

    let db = open_default_memory_db()?;
    let store = EvalCaseStore::new(&db);
    store
        .save_case(&case)
        .map_err(|e| format!("Failed to save eval case: {}", e))?;

    log::info!("Created eval case id={}", case.id);
    Ok(case)
}

#[tauri::command]
pub fn list_eval_cases(
    _app: tauri::AppHandle,
    limit: Option<usize>,
) -> Result<Vec<EvalCase>, String> {
    let db = open_default_memory_db()?;
    let store = EvalCaseStore::new(&db);
    store
        .list_cases(limit.unwrap_or(50))
        .map_err(|e| format!("Failed to list eval cases: {}", e))
}

#[tauri::command]
pub fn get_eval_case(_app: tauri::AppHandle, id: String) -> Result<EvalCase, String> {
    let db = open_default_memory_db()?;
    let store = EvalCaseStore::new(&db);
    store
        .get_case(&id)
        .map_err(|e| format!("Failed to get eval case: {}", e))?
        .ok_or_else(|| format!("Eval case not found: {}", id))
}

#[tauri::command]
pub fn delete_eval_case(_app: tauri::AppHandle, id: String) -> Result<(), String> {
    let db = open_default_memory_db()?;
    let store = EvalCaseStore::new(&db);
    store
        .delete_case(&id)
        .map_err(|e| format!("Failed to delete eval case: {}", e))?;
    log::info!("Deleted eval case id={}", id);
    Ok(())
}

#[tauri::command]
pub fn import_eval_case_fixtures(
    _app: tauri::AppHandle,
) -> Result<EvalFixtureImportResult, String> {
    let db = open_default_memory_db()?;
    let store = EvalCaseStore::new(&db);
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

// ---------------------------------------------------------------------------
// Behavior Eval Scoring
// ---------------------------------------------------------------------------

/// Score an eval case run against its expected/forbidden/evidence criteria.
///
/// Returns a BehaviorEvalScore with 6 dimensions (1-5) and a keep/revise/observe/discard decision.
#[tauri::command]
pub fn score_eval_case_run(
    _app: tauri::AppHandle,
    eval_case_id: String,
    run_id: String,
    output_text: String,
    has_prior_feedback: Option<bool>,
) -> Result<BehaviorEvalScore, String> {
    let db = open_default_memory_db()?;
    let store = EvalCaseStore::new(&db);
    let case = store
        .get_case(&eval_case_id)
        .map_err(|e| format!("Failed to get eval case: {}", e))?
        .ok_or_else(|| format!("Eval case not found: {}", eval_case_id))?;

    let score = crate::types::score_eval_case(
        &eval_case_id,
        &run_id,
        &output_text,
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
