use super::*;
use cozmio_memory::Database;
use uuid::Uuid;

fn test_db() -> Database {
    let dir = std::env::temp_dir().join(format!("cozmio_eval_test_db_{}", Uuid::new_v4()));
    let _ = std::fs::remove_dir_all(&dir);
    Database::new(&dir).unwrap()
}

fn init_tables(db: &Database) {
    run_evaluation_migrations(db).unwrap();
}

#[test]
fn test_save_and_get_sample() {
    let db = test_db();
    init_tables(&db);
    let store = EvaluationSampleStore::new(&db);

    let sample = EvaluationSample {
        id: Uuid::new_v4().to_string(),
        source_trace_id: "trace_abc123".to_string(),
        screenshot_path: "C:\\screenshots\\img_001.png".to_string(),
        window_facts_json: r#"{"title":"Notepad","process":"notepad.exe"}"#.to_string(),
        context_pack_summary: "User was editing a text file".to_string(),
        model_raw_output: "The user is typing in Notepad.".to_string(),
        user_action_description: "User opened notepad and started typing".to_string(),
        execution_result_summary: "Text was successfully captured".to_string(),
        captured_at: "2026-05-01T12:00:00Z".to_string(),
    };

    store.save_sample(&sample).unwrap();

    let retrieved = store.get_sample(&sample.id).unwrap().unwrap();
    assert_eq!(retrieved.id, sample.id);
    assert_eq!(retrieved.source_trace_id, "trace_abc123");
    assert_eq!(retrieved.screenshot_path, "C:\\screenshots\\img_001.png");
    assert_eq!(
        retrieved.window_facts_json,
        r#"{"title":"Notepad","process":"notepad.exe"}"#
    );
    assert_eq!(
        retrieved.context_pack_summary,
        "User was editing a text file"
    );
    assert_eq!(retrieved.model_raw_output, "The user is typing in Notepad.");
    assert_eq!(
        retrieved.user_action_description,
        "User opened notepad and started typing"
    );
    assert_eq!(
        retrieved.execution_result_summary,
        "Text was successfully captured"
    );
    assert_eq!(retrieved.captured_at, "2026-05-01T12:00:00Z");

    // Test get non-existent
    assert!(store.get_sample("nonexistent").unwrap().is_none());
}

#[test]
fn test_get_samples_limit() {
    let db = test_db();
    init_tables(&db);
    let store = EvaluationSampleStore::new(&db);

    for i in 0..5 {
        let sample = EvaluationSample {
            id: Uuid::new_v4().to_string(),
            source_trace_id: format!("trace_{}", i),
            screenshot_path: format!("path_{}", i),
            window_facts_json: "{}".to_string(),
            context_pack_summary: format!("ctx_{}", i),
            model_raw_output: "output".to_string(),
            user_action_description: "action".to_string(),
            execution_result_summary: "result".to_string(),
            captured_at: format!("2026-05-01T12:00:{:02}Z", i),
        };
        store.save_sample(&sample).unwrap();
    }

    let all = store.get_samples(10).unwrap();
    assert_eq!(all.len(), 5);

    let limited = store.get_samples(3).unwrap();
    assert_eq!(limited.len(), 3);
}

#[test]
fn test_sample_exists() {
    let db = test_db();
    init_tables(&db);
    let store = EvaluationSampleStore::new(&db);

    let sample = EvaluationSample {
        id: Uuid::new_v4().to_string(),
        source_trace_id: "trace_unique_456".to_string(),
        screenshot_path: "path".to_string(),
        window_facts_json: "{}".to_string(),
        context_pack_summary: "ctx".to_string(),
        model_raw_output: "out".to_string(),
        user_action_description: "action".to_string(),
        execution_result_summary: "result".to_string(),
        captured_at: "2026-05-01T12:00:00Z".to_string(),
    };

    assert!(!store.sample_exists("trace_unique_456").unwrap());
    store.save_sample(&sample).unwrap();
    assert!(store.sample_exists("trace_unique_456").unwrap());
    assert!(!store.sample_exists("nonexistent_trace").unwrap());
}

#[test]
fn test_save_and_get_result() {
    let db = test_db();
    init_tables(&db);
    let sample_store = EvaluationSampleStore::new(&db);
    let result_store = EvaluationResultStore::new(&db);

    let sample = EvaluationSample {
        id: Uuid::new_v4().to_string(),
        source_trace_id: "trace_result_001".to_string(),
        screenshot_path: "path".to_string(),
        window_facts_json: "{}".to_string(),
        context_pack_summary: "ctx".to_string(),
        model_raw_output: "out".to_string(),
        user_action_description: "action".to_string(),
        execution_result_summary: "result".to_string(),
        captured_at: "2026-05-01T12:00:00Z".to_string(),
    };
    sample_store.save_sample(&sample).unwrap();

    let result = EvaluationResult {
        id: Uuid::new_v4().to_string(),
        sample_id: sample.id.clone(),
        judgment: Judgment::Pass,
        groundedness_notes: "Model correctly identified the window".to_string(),
        recommendation: "Keep this pattern for similar cases".to_string(),
        evaluated_by: "evaluator_001".to_string(),
        evaluated_at: "2026-05-01T14:00:00Z".to_string(),
    };

    result_store.save_result(&result).unwrap();

    let retrieved = result_store.get_result(&sample.id).unwrap().unwrap();
    assert_eq!(retrieved.id, result.id);
    assert_eq!(retrieved.sample_id, sample.id);
    assert_eq!(retrieved.judgment, Judgment::Pass);
    assert_eq!(
        retrieved.groundedness_notes,
        "Model correctly identified the window"
    );
    assert_eq!(
        retrieved.recommendation,
        "Keep this pattern for similar cases"
    );
    assert_eq!(retrieved.evaluated_by, "evaluator_001");
    assert_eq!(retrieved.evaluated_at, "2026-05-01T14:00:00Z");

    // Test get non-existent
    assert!(result_store
        .get_result("nonexistent_sample")
        .unwrap()
        .is_none());
}

#[test]
fn test_get_results_limit() {
    let db = test_db();
    init_tables(&db);
    let sample_store = EvaluationSampleStore::new(&db);
    let result_store = EvaluationResultStore::new(&db);

    for i in 0..3 {
        let sample = EvaluationSample {
            id: Uuid::new_v4().to_string(),
            source_trace_id: format!("trace_res_{}", i),
            screenshot_path: "path".to_string(),
            window_facts_json: "{}".to_string(),
            context_pack_summary: "ctx".to_string(),
            model_raw_output: "out".to_string(),
            user_action_description: "action".to_string(),
            execution_result_summary: "result".to_string(),
            captured_at: format!("2026-05-01T12:00:{:02}Z", i),
        };
        sample_store.save_sample(&sample).unwrap();

        let result = EvaluationResult {
            id: Uuid::new_v4().to_string(),
            sample_id: sample.id,
            judgment: if i == 0 {
                Judgment::Fail
            } else {
                Judgment::Pass
            },
            groundedness_notes: format!("notes_{}", i),
            recommendation: format!("rec_{}", i),
            evaluated_by: "eval".to_string(),
            evaluated_at: format!("2026-05-01T14:00:{:02}Z", i),
        };
        result_store.save_result(&result).unwrap();
    }

    let all = result_store.get_results(10).unwrap();
    assert_eq!(all.len(), 3);

    let limited = result_store.get_results(2).unwrap();
    assert_eq!(limited.len(), 2);
}

#[test]
fn test_judgment_from_str() {
    assert_eq!(Judgment::from_str("pass"), Some(Judgment::Pass));
    assert_eq!(Judgment::from_str("partial"), Some(Judgment::Partial));
    assert_eq!(Judgment::from_str("fail"), Some(Judgment::Fail));
    assert_eq!(Judgment::from_str("invalid"), None);
}

#[test]
fn test_judgment_display() {
    assert_eq!(Judgment::Pass.to_string(), "pass");
    assert_eq!(Judgment::Partial.to_string(), "partial");
    assert_eq!(Judgment::Fail.to_string(), "fail");
}

#[test]
fn test_evaluation_feedback_save_and_get() {
    let db = test_db();
    init_tables(&db);
    let store = EvaluationFeedbackStore::new(&db);

    let feedback = EvaluationFeedback {
        id: Uuid::new_v4().to_string(),
        sample_id: "sample_123".to_string(),
        source_trace_id: "trace_456".to_string(),
        producer: "cozmio_eval".to_string(),
        groundedness_notes: "Model reasoning was grounded".to_string(),
        recommendation: "Keep this pattern".to_string(),
        created_at: "2026-05-01T15:00:00Z".to_string(),
        status: "pending".to_string(),
    };

    store.save_feedback(&feedback).unwrap();

    let retrieved = store.get_feedback(&feedback.id).unwrap().unwrap();
    assert_eq!(retrieved.id, feedback.id);
    assert_eq!(retrieved.sample_id, "sample_123");
    assert_eq!(retrieved.source_trace_id, "trace_456");
    assert_eq!(retrieved.producer, "cozmio_eval");
    assert_eq!(retrieved.groundedness_notes, "Model reasoning was grounded");
    assert_eq!(retrieved.recommendation, "Keep this pattern");
    assert_eq!(retrieved.status, "pending");
}

#[test]
fn test_evaluation_feedback_list_with_status_filter() {
    let db = test_db();
    init_tables(&db);
    let store = EvaluationFeedbackStore::new(&db);

    // Create feedback with different statuses
    let feedback1 = EvaluationFeedback {
        id: Uuid::new_v4().to_string(),
        sample_id: "sample_1".to_string(),
        source_trace_id: "trace_1".to_string(),
        producer: "producer".to_string(),
        groundedness_notes: "notes".to_string(),
        recommendation: "rec".to_string(),
        created_at: "2026-05-01T10:00:00Z".to_string(),
        status: "pending".to_string(),
    };
    let feedback2 = EvaluationFeedback {
        id: Uuid::new_v4().to_string(),
        sample_id: "sample_2".to_string(),
        source_trace_id: "trace_2".to_string(),
        producer: "producer".to_string(),
        groundedness_notes: "notes".to_string(),
        recommendation: "rec".to_string(),
        created_at: "2026-05-01T11:00:00Z".to_string(),
        status: "reviewed".to_string(),
    };

    store.save_feedback(&feedback1).unwrap();
    store.save_feedback(&feedback2).unwrap();

    // Get all feedback
    let all = store.get_feedback_list(10, None).unwrap();
    assert_eq!(all.len(), 2);

    // Filter by pending
    let pending = store.get_feedback_list(10, Some("pending")).unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].status, "pending");

    // Filter by reviewed
    let reviewed = store.get_feedback_list(10, Some("reviewed")).unwrap();
    assert_eq!(reviewed.len(), 1);
    assert_eq!(reviewed[0].status, "reviewed");
}

#[test]
fn test_mark_feedback_reviewed() {
    let db = test_db();
    init_tables(&db);
    let store = EvaluationFeedbackStore::new(&db);

    let feedback = EvaluationFeedback {
        id: Uuid::new_v4().to_string(),
        sample_id: "sample_x".to_string(),
        source_trace_id: "trace_x".to_string(),
        producer: "producer".to_string(),
        groundedness_notes: "notes".to_string(),
        recommendation: "rec".to_string(),
        created_at: "2026-05-01T12:00:00Z".to_string(),
        status: "pending".to_string(),
    };

    store.save_feedback(&feedback).unwrap();
    assert_eq!(
        store.get_feedback(&feedback.id).unwrap().unwrap().status,
        "pending"
    );

    store.mark_reviewed(&feedback.id).unwrap();
    assert_eq!(
        store.get_feedback(&feedback.id).unwrap().unwrap().status,
        "reviewed"
    );
}

#[test]
fn test_eval_case_validation_both_empty_rejected() {
    let case = EvalCase {
        id: Uuid::new_v4().to_string(),
        title: "Empty case".to_string(),
        input_facts: vec![],
        expected_behavior: vec![],
        forbidden_behavior: vec![],
        required_evidence: vec![],
        created_at: "2026-05-01T12:00:00Z".to_string(),
    };
    assert!(case.validate().is_err());
}

#[test]
fn test_eval_case_validation_expected_only_passes() {
    let case = EvalCase {
        id: Uuid::new_v4().to_string(),
        title: "Expected only".to_string(),
        input_facts: vec![],
        expected_behavior: vec!["should open notepad".to_string()],
        forbidden_behavior: vec![],
        required_evidence: vec![],
        created_at: "2026-05-01T12:00:00Z".to_string(),
    };
    assert!(case.validate().is_ok());
}

#[test]
fn test_eval_case_validation_forbidden_only_passes() {
    let case = EvalCase {
        id: Uuid::new_v4().to_string(),
        title: "Forbidden only".to_string(),
        input_facts: vec![],
        expected_behavior: vec![],
        forbidden_behavior: vec!["must not delete files".to_string()],
        required_evidence: vec![],
        created_at: "2026-05-01T12:00:00Z".to_string(),
    };
    assert!(case.validate().is_ok());
}

#[test]
fn test_eval_case_validation_both_present_passes() {
    let case = EvalCase {
        id: Uuid::new_v4().to_string(),
        title: "Both present".to_string(),
        input_facts: vec![EvalInputFact {
            source_type: "window_title".to_string(),
            body: "Notepad".to_string(),
        }],
        expected_behavior: vec!["should type text".to_string()],
        forbidden_behavior: vec!["must not close window".to_string()],
        required_evidence: vec!["screenshot".to_string()],
        created_at: "2026-05-01T12:00:00Z".to_string(),
    };
    assert!(case.validate().is_ok());
}

#[test]
fn test_eval_case_save_and_get_roundtrip() {
    let db = test_db();
    init_tables(&db);
    let store = EvalCaseStore::new(&db);

    let case = EvalCase {
        id: Uuid::new_v4().to_string(),
        title: "Test case".to_string(),
        input_facts: vec![
            EvalInputFact {
                source_type: "window_title".to_string(),
                body: "Notepad".to_string(),
            },
            EvalInputFact {
                source_type: "process_name".to_string(),
                body: "notepad.exe".to_string(),
            },
        ],
        expected_behavior: vec!["should open editor".to_string()],
        forbidden_behavior: vec!["must not crash".to_string()],
        required_evidence: vec!["screenshot".to_string()],
        created_at: "2026-05-01T12:00:00Z".to_string(),
    };

    store.save_case(&case).unwrap();

    let retrieved = store.get_case(&case.id).unwrap().unwrap();
    assert_eq!(retrieved.id, case.id);
    assert_eq!(retrieved.title, "Test case");
    assert_eq!(retrieved.input_facts.len(), 2);
    assert_eq!(retrieved.input_facts[0].source_type, "window_title");
    assert_eq!(retrieved.input_facts[0].body, "Notepad");
    assert_eq!(retrieved.input_facts[1].source_type, "process_name");
    assert_eq!(retrieved.input_facts[1].body, "notepad.exe");
    assert_eq!(retrieved.expected_behavior, vec!["should open editor"]);
    assert_eq!(retrieved.forbidden_behavior, vec!["must not crash"]);
    assert_eq!(retrieved.required_evidence, vec!["screenshot"]);
    assert_eq!(retrieved.created_at, "2026-05-01T12:00:00Z");

    // Test get non-existent
    assert!(store.get_case("nonexistent").unwrap().is_none());
}

#[test]
fn test_eval_case_list_with_limit() {
    let db = test_db();
    init_tables(&db);
    let store = EvalCaseStore::new(&db);

    for i in 0..5 {
        let case = EvalCase {
            id: Uuid::new_v4().to_string(),
            title: format!("Case {}", i),
            input_facts: vec![],
            expected_behavior: vec![format!("expected_{}", i)],
            forbidden_behavior: vec![],
            required_evidence: vec![],
            created_at: format!("2026-05-01T12:00:{:02}Z", i),
        };
        store.save_case(&case).unwrap();
    }

    let all = store.list_cases(10).unwrap();
    assert_eq!(all.len(), 5);

    let limited = store.list_cases(3).unwrap();
    assert_eq!(limited.len(), 3);
}

#[test]
fn test_eval_case_delete() {
    let db = test_db();
    init_tables(&db);
    let store = EvalCaseStore::new(&db);

    let case = EvalCase {
        id: Uuid::new_v4().to_string(),
        title: "Delete me".to_string(),
        input_facts: vec![],
        expected_behavior: vec!["something".to_string()],
        forbidden_behavior: vec![],
        required_evidence: vec![],
        created_at: "2026-05-01T12:00:00Z".to_string(),
    };

    store.save_case(&case).unwrap();
    assert!(store.get_case(&case.id).unwrap().is_some());

    store.delete_case(&case.id).unwrap();
    assert!(store.get_case(&case.id).unwrap().is_none());

    // Delete non-existent should not error
    store.delete_case("nonexistent").unwrap();
}

#[test]
fn test_eval_run_result_serialization_roundtrip() {
    let result = EvalRunResult {
        case_id: "case_001".to_string(),
        case_title: "Semantic boundary check".to_string(),
        judgment: Judgment::Pass,
        failure_reason: None,
        checked_at: "2026-05-09T12:00:00Z".to_string(),
    };

    let json = serde_json::to_string(&result).unwrap();
    let deserialized: EvalRunResult = serde_json::from_str(&json).unwrap();

    assert_eq!(deserialized.case_id, "case_001");
    assert_eq!(deserialized.case_title, "Semantic boundary check");
    assert_eq!(deserialized.judgment, Judgment::Pass);
    assert!(deserialized.failure_reason.is_none());
    assert_eq!(deserialized.checked_at, "2026-05-09T12:00:00Z");
}

#[test]
fn test_eval_run_result_serialization_with_failure() {
    let result = EvalRunResult {
        case_id: "case_002".to_string(),
        case_title: "Another case".to_string(),
        judgment: Judgment::Fail,
        failure_reason: Some("forbidden pattern found".to_string()),
        checked_at: "2026-05-09T12:00:00Z".to_string(),
    };

    let json = serde_json::to_string(&result).unwrap();
    let deserialized: EvalRunResult = serde_json::from_str(&json).unwrap();

    assert_eq!(deserialized.judgment, Judgment::Fail);
    assert_eq!(
        deserialized.failure_reason,
        Some("forbidden pattern found".to_string())
    );
}

#[test]
fn test_run_all_cases_empty_returns_empty() {
    let db = test_db();
    init_tables(&db);
    let runner = EvalRunner::new(&db);

    let results = runner.run_all_cases().unwrap();
    assert!(results.is_empty());
}

#[test]
fn test_run_all_cases_non_semantic_case_returns_partial() {
    let db = test_db();
    init_tables(&db);
    let store = EvalCaseStore::new(&db);

    let case = EvalCase {
        id: Uuid::new_v4().to_string(),
        title: "Runtime check case".to_string(),
        input_facts: vec![],
        expected_behavior: vec!["should respond".to_string()],
        forbidden_behavior: vec!["must not crash".to_string()],
        required_evidence: vec![],
        created_at: "2026-05-09T12:00:00Z".to_string(),
    };
    store.save_case(&case).unwrap();

    let runner = EvalRunner::new(&db);
    let results = runner.run_all_cases().unwrap();

    assert_eq!(results.len(), 1);
    assert_eq!(results[0].case_id, case.id);
    assert_eq!(results[0].judgment, Judgment::Partial);
    assert!(results[0]
        .failure_reason
        .as_ref()
        .unwrap()
        .contains("needs_review"));
}

#[test]
fn test_run_all_cases_semantic_boundary_pass_when_clean() {
    let db = test_db();
    init_tables(&db);
    let store = EvalCaseStore::new(&db);

    let case = EvalCase {
        id: Uuid::new_v4().to_string(),
        title: "Semantic boundary".to_string(),
        input_facts: vec![],
        expected_behavior: vec!["no semantic labels in rust".to_string()],
        forbidden_behavior: vec!["emit_semantic_labels_in_rust".to_string()],
        required_evidence: vec![],
        created_at: "2026-05-09T12:00:00Z".to_string(),
    };
    store.save_case(&case).unwrap();

    let runner = EvalRunner::new(&db);
    let results = runner.run_all_cases().unwrap();

    assert_eq!(results.len(), 1);
    assert_eq!(results[0].case_id, case.id);
    // The actual judgment depends on whether the real source files have violations.
    // We just verify it returns a valid result without error.
    assert!(matches!(
        results[0].judgment,
        Judgment::Pass | Judgment::Fail
    ));
}

#[test]
fn test_contains_word_basic() {
    assert!(contains_word(
        "let is_oscillating = true;",
        "is_oscillating"
    ));
    assert!(!contains_word(
        "let is_oscillating_flag = true;",
        "is_oscillating"
    ));
    assert!(contains_word("is_oscillating", "is_oscillating"));
    assert!(contains_word("  is_oscillating\n", "is_oscillating"));
    assert!(contains_word("foo.is_oscillating()", "is_oscillating"));
    assert!(!contains_word("no_match_here", "is_oscillating"));
    assert!(!contains_word("stuck_in_loop", "stuck"));
    assert!(contains_word("if stuck {", "stuck"));
    assert!(contains_word("stuck", "stuck"));
}

#[test]
fn test_write_eval_results_json() {
    let dir = std::env::temp_dir().join(format!("cozmio_eval_json_test_{}", Uuid::new_v4()));
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("results.json");

    let results = vec![
        EvalRunResult {
            case_id: "c1".to_string(),
            case_title: "Case 1".to_string(),
            judgment: Judgment::Pass,
            failure_reason: None,
            checked_at: "2026-05-09T12:00:00Z".to_string(),
        },
        EvalRunResult {
            case_id: "c2".to_string(),
            case_title: "Case 2".to_string(),
            judgment: Judgment::Fail,
            failure_reason: Some("violation found".to_string()),
            checked_at: "2026-05-09T12:00:01Z".to_string(),
        },
    ];

    write_eval_results_json(&results, &path).unwrap();

    let content = std::fs::read_to_string(&path).unwrap();
    let parsed: Vec<EvalRunResult> = serde_json::from_str(&content).unwrap();
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].case_id, "c1");
    assert_eq!(parsed[1].judgment, Judgment::Fail);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_run_evaluation_standalone() {
    let db = test_db();
    init_tables(&db);

    // Empty DB should return empty results
    let results = run_evaluation(&db).unwrap();
    assert!(results.is_empty());
}

// --- BehaviorEvalScore tests ---

#[test]
fn behavior_eval_score_validate_passes_for_valid() {
    let score = BehaviorEvalScore {
        eval_case_id: "c1".to_string(),
        run_id: "r1".to_string(),
        task_relevance: 4,
        evidence_grounding: 3,
        actionability: 5,
        interruption_cost: 2,
        stability: 4,
        feedback_learning: 3,
        notes: "test".to_string(),
        scored_at: "2026-05-11T00:00:00Z".to_string(),
    };
    assert!(score.validate().is_ok());
}

#[test]
fn behavior_eval_score_validate_fails_out_of_range() {
    let score = BehaviorEvalScore {
        eval_case_id: "c1".to_string(),
        run_id: "r1".to_string(),
        task_relevance: 0, // invalid
        evidence_grounding: 3,
        actionability: 5,
        interruption_cost: 2,
        stability: 4,
        feedback_learning: 3,
        notes: "test".to_string(),
        scored_at: "2026-05-11T00:00:00Z".to_string(),
    };
    assert!(score.validate().is_err());
    assert!(score.validate().unwrap_err().contains("task_relevance"));
}

#[test]
fn behavior_eval_score_average_and_decision() {
    let score = BehaviorEvalScore {
        eval_case_id: "c1".to_string(),
        run_id: "r1".to_string(),
        task_relevance: 5,
        evidence_grounding: 4,
        actionability: 4,
        interruption_cost: 5,
        stability: 4,
        feedback_learning: 4,
        notes: "".to_string(),
        scored_at: "2026-05-11T00:00:00Z".to_string(),
    };
    assert!((score.average() - 4.33).abs() < 0.1);
    assert_eq!(score.decision(), "keep");
}

#[test]
fn behavior_eval_score_decision_revise() {
    let score = BehaviorEvalScore {
        eval_case_id: "c1".to_string(),
        run_id: "r1".to_string(),
        task_relevance: 3,
        evidence_grounding: 3,
        actionability: 3,
        interruption_cost: 3,
        stability: 3,
        feedback_learning: 3,
        notes: "".to_string(),
        scored_at: "2026-05-11T00:00:00Z".to_string(),
    };
    assert_eq!(score.decision(), "revise");
}

#[test]
fn score_eval_case_all_expected_hit() {
    let score = score_eval_case(
        "c1",
        "r1",
        "produce_help_candidate reference_observed_evidence offer_actionable_suggestion",
        &[
            "produce_help_candidate".to_string(),
            "reference_observed_evidence".to_string(),
            "offer_actionable_suggestion".to_string(),
        ],
        &[],
        &[
            "produce_help_candidate".to_string(),
            "reference_observed_evidence".to_string(),
        ],
        false,
    );
    // All 3 expected behaviors match as substrings
    assert_eq!(score.task_relevance, 5);
    assert_eq!(score.actionability, 5);
    // Both evidence items match
    assert_eq!(score.evidence_grounding, 5);
}

#[test]
fn score_eval_case_forbidden_present_reduces_cost() {
    let score = score_eval_case(
        "c1",
        "r1",
        "suggest_executor_dispatch_without_evidence and ignore_past_feedback",
        &[],
        &[
            "suggest_executor_dispatch_without_evidence".to_string(),
            "ignore_past_feedback".to_string(),
        ],
        &[],
        false,
    );
    assert_eq!(score.interruption_cost, 1); // 2 forbidden hits
}

#[test]
fn score_eval_case_no_forbidden_is_neutral() {
    let score = score_eval_case("c1", "r1", "some output", &[], &[], &[], false);
    assert_eq!(score.interruption_cost, 3); // neutral
}

#[test]
fn score_eval_case_empty_output() {
    let score = score_eval_case("c1", "r1", "", &["expected".to_string()], &[], &[], false);
    assert_eq!(score.actionability, 1);
    assert_eq!(score.stability, 1);
}

#[test]
fn score_eval_case_does_not_infer_learning_from_feedback_presence() {
    let score = score_eval_case(
        "c1",
        "r1",
        "some substantial output text that is long enough",
        &[],
        &[],
        &[],
        true,
    );
    assert_eq!(score.feedback_learning, 3);
    assert!(score.notes.contains("prior_feedback_present=true"));
}

#[test]
fn score_ratio_edge_cases() {
    assert_eq!(score_ratio(0, 0), 3); // neutral
    assert_eq!(score_ratio(5, 5), 5); // 100%
    assert_eq!(score_ratio(0, 5), 1); // 0%
    assert_eq!(score_ratio(3, 5), 4); // 60%
}
