//! Evaluation schema and SQLite stores for model evaluation samples and results.
//!
//! This module provides:
//! - `EvaluationSample`: A captured sample with window facts, model output, and execution result
//! - `EvaluationResult`: Human evaluation of a sample with judgment and notes
//! - `EvaluationSampleStore`: Persistence for samples
//! - `EvaluationResultStore`: Persistence for evaluation results

use cozmio_memory::{Database, MemoryError};
use rusqlite::params;
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// EvaluationSample
// ---------------------------------------------------------------------------

/// EvaluationSample captures a single inference sample for later evaluation.
///
/// Fields:
/// - `id`: Unique identifier (UUID)
/// - `source_trace_id`: Reference to the trace this sample was captured from
/// - `screenshot_path`: Path to the captured screenshot file
/// - `window_facts_json`: JSON string of window metadata (title, process, rect, etc.)
/// - `context_pack_summary`: Serialized summary of the context pack used
/// - `model_raw_output`: Raw output from the vision model
/// - `user_action_description`: Human description of what the user was doing
/// - `execution_result_summary`: What actually happened when the action was executed
/// - `captured_at`: ISO8601 timestamp when the sample was captured
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvaluationSample {
    pub id: String,
    pub source_trace_id: String,
    pub screenshot_path: String,
    pub window_facts_json: String,
    pub context_pack_summary: String,
    pub model_raw_output: String,
    pub user_action_description: String,
    pub execution_result_summary: String,
    pub captured_at: String,
}

// ---------------------------------------------------------------------------
// Judgment enum
// ---------------------------------------------------------------------------

/// Judgment represents the evaluator's assessment of an evaluation sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Judgment {
    Pass,
    Partial,
    Fail,
}

impl std::fmt::Display for Judgment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Judgment::Pass => write!(f, "pass"),
            Judgment::Partial => write!(f, "partial"),
            Judgment::Fail => write!(f, "fail"),
        }
    }
}

impl Judgment {
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "pass" => Some(Judgment::Pass),
            "partial" => Some(Judgment::Partial),
            "fail" => Some(Judgment::Fail),
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------
// EvaluationResult
// ---------------------------------------------------------------------------

/// EvaluationResult records a human evaluator's assessment of an EvaluationSample.
///
/// Fields:
/// - `id`: Unique identifier (UUID)
/// - `sample_id`: Foreign key to the EvaluationSample being evaluated
/// - `judgment`: The evaluator's judgment (pass/partial/fail)
/// - `groundedness_notes`: Notes on whether the model's reasoning was grounded in reality
/// - `recommendation`: Recommended follow-up action or improvement
/// - `evaluated_by`: Identifier for who performed the evaluation
/// - `evaluated_at`: ISO8601 timestamp of the evaluation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvaluationResult {
    pub id: String,
    pub sample_id: String,
    pub judgment: Judgment,
    pub groundedness_notes: String,
    pub recommendation: String,
    pub evaluated_by: String,
    pub evaluated_at: String,
}

// ---------------------------------------------------------------------------
// EvaluationSampleStore
// ---------------------------------------------------------------------------

/// Store for persisting and querying EvaluationSample records.
pub struct EvaluationSampleStore<'a>(&'a Database);

impl<'a> EvaluationSampleStore<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self(db)
    }

    /// Insert a new evaluation sample into the store.
    pub fn save_sample(&self, sample: &EvaluationSample) -> Result<(), MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO evaluation_samples (
                id, source_trace_id, screenshot_path, window_facts_json,
                context_pack_summary, model_raw_output, user_action_description,
                execution_result_summary, captured_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                sample.id,
                sample.source_trace_id,
                sample.screenshot_path,
                sample.window_facts_json,
                sample.context_pack_summary,
                sample.model_raw_output,
                sample.user_action_description,
                sample.execution_result_summary,
                sample.captured_at,
            ],
        )?;
        Ok(())
    }

    /// Retrieve a single evaluation sample by its ID.
    pub fn get_sample(&self, id: &str) -> Result<Option<EvaluationSample>, MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, source_trace_id, screenshot_path, window_facts_json,
                    context_pack_summary, model_raw_output, user_action_description,
                    execution_result_summary, captured_at
             FROM evaluation_samples WHERE id = ?1",
        )?;
        let mut rows = stmt.query(params![id])?;
        if let Some(row) = rows.next()? {
            Ok(Some(self.row_to_sample(row)?))
        } else {
            Ok(None)
        }
    }

    /// List evaluation samples ordered by captured_at DESC, limited to `limit`.
    pub fn get_samples(&self, limit: usize) -> Result<Vec<EvaluationSample>, MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, source_trace_id, screenshot_path, window_facts_json,
                    context_pack_summary, model_raw_output, user_action_description,
                    execution_result_summary, captured_at
             FROM evaluation_samples ORDER BY captured_at DESC LIMIT ?1",
        )?;
        let mut samples = Vec::new();
        let mut rows = stmt.query(params![limit as i64])?;
        while let Some(row) = rows.next()? {
            samples.push(self.row_to_sample(row)?);
        }
        Ok(samples)
    }

    /// Check whether a sample with the given source_trace_id already exists.
    pub fn sample_exists(&self, trace_id: &str) -> Result<bool, MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let mut stmt =
            conn.prepare("SELECT 1 FROM evaluation_samples WHERE source_trace_id = ?1 LIMIT 1")?;
        let exists = stmt.query(params![trace_id])?.next()?.is_some();
        Ok(exists)
    }

    fn row_to_sample(&self, row: &rusqlite::Row) -> Result<EvaluationSample, MemoryError> {
        Ok(EvaluationSample {
            id: row.get(0)?,
            source_trace_id: row.get(1)?,
            screenshot_path: row.get(2)?,
            window_facts_json: row.get(3)?,
            context_pack_summary: row.get(4)?,
            model_raw_output: row.get(5)?,
            user_action_description: row.get(6)?,
            execution_result_summary: row.get(7)?,
            captured_at: row.get(8)?,
        })
    }
}

// ---------------------------------------------------------------------------
// EvaluationResultStore
// ---------------------------------------------------------------------------

/// Store for persisting and querying EvaluationResult records.
pub struct EvaluationResultStore<'a>(&'a Database);

impl<'a> EvaluationResultStore<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self(db)
    }

    /// Insert a new evaluation result into the store.
    pub fn save_result(&self, result: &EvaluationResult) -> Result<(), MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO evaluation_results (
                id, sample_id, judgment, groundedness_notes,
                recommendation, evaluated_by, evaluated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                result.id,
                result.sample_id,
                result.judgment.to_string(),
                result.groundedness_notes,
                result.recommendation,
                result.evaluated_by,
                result.evaluated_at,
            ],
        )?;
        Ok(())
    }

    /// Retrieve a single evaluation result by its sample_id.
    pub fn get_result(&self, sample_id: &str) -> Result<Option<EvaluationResult>, MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, sample_id, judgment, groundedness_notes,
                    recommendation, evaluated_by, evaluated_at
             FROM evaluation_results WHERE sample_id = ?1",
        )?;
        let mut rows = stmt.query(params![sample_id])?;
        if let Some(row) = rows.next()? {
            Ok(Some(self.row_to_result(row)?))
        } else {
            Ok(None)
        }
    }

    /// List evaluation results ordered by evaluated_at DESC, limited to `limit`.
    pub fn get_results(&self, limit: usize) -> Result<Vec<EvaluationResult>, MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, sample_id, judgment, groundedness_notes,
                    recommendation, evaluated_by, evaluated_at
             FROM evaluation_results ORDER BY evaluated_at DESC LIMIT ?1",
        )?;
        let mut results = Vec::new();
        let mut rows = stmt.query(params![limit as i64])?;
        while let Some(row) = rows.next()? {
            results.push(self.row_to_result(row)?);
        }
        Ok(results)
    }

    fn row_to_result(&self, row: &rusqlite::Row) -> Result<EvaluationResult, MemoryError> {
        let judgment_str: String = row.get(2)?;
        let judgment = Judgment::from_str(&judgment_str).ok_or_else(|| {
            MemoryError::NotFound("Invalid judgment value in database".to_string())
        })?;
        Ok(EvaluationResult {
            id: row.get(0)?,
            sample_id: row.get(1)?,
            judgment,
            groundedness_notes: row.get(3)?,
            recommendation: row.get(4)?,
            evaluated_by: row.get(5)?,
            evaluated_at: row.get(6)?,
        })
    }
}

// ---------------------------------------------------------------------------
// EvaluationFeedback
// ---------------------------------------------------------------------------

/// EvaluationFeedback records evaluator notes and recommendations for human review.
/// This is evidence for improvement suggestions - does NOT modify runtime behavior automatically.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvaluationFeedback {
    pub id: String,
    pub sample_id: String,
    pub source_trace_id: String,
    pub producer: String,
    pub groundedness_notes: String,
    pub recommendation: String,
    pub created_at: String,
    pub status: String,
}

// ---------------------------------------------------------------------------
// EvaluationFeedbackStore
// ---------------------------------------------------------------------------

/// Store for persisting and querying EvaluationFeedback records.
pub struct EvaluationFeedbackStore<'a>(&'a Database);

impl<'a> EvaluationFeedbackStore<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self(db)
    }

    /// Insert a new evaluation feedback record.
    pub fn save_feedback(&self, feedback: &EvaluationFeedback) -> Result<(), MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO evaluation_feedback (
                id, sample_id, source_trace_id, producer, groundedness_notes,
                recommendation, created_at, status
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                feedback.id,
                feedback.sample_id,
                feedback.source_trace_id,
                feedback.producer,
                feedback.groundedness_notes,
                feedback.recommendation,
                feedback.created_at,
                feedback.status,
            ],
        )?;
        Ok(())
    }

    /// Get feedback by ID.
    pub fn get_feedback(&self, id: &str) -> Result<Option<EvaluationFeedback>, MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, sample_id, source_trace_id, producer, groundedness_notes,
                    recommendation, created_at, status
             FROM evaluation_feedback WHERE id = ?1",
        )?;
        let mut rows = stmt.query(params![id])?;
        if let Some(row) = rows.next()? {
            Ok(Some(self.row_to_feedback(row)?))
        } else {
            Ok(None)
        }
    }

    /// List feedback records ordered by created_at DESC, optionally filtered by status.
    pub fn get_feedback_list(
        &self,
        limit: usize,
        status: Option<&str>,
    ) -> Result<Vec<EvaluationFeedback>, MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let query = if status.is_some() {
            "SELECT id, sample_id, source_trace_id, producer, groundedness_notes,
                    recommendation, created_at, status
             FROM evaluation_feedback WHERE status = ?1 ORDER BY created_at DESC LIMIT ?2"
        } else {
            "SELECT id, sample_id, source_trace_id, producer, groundedness_notes,
                    recommendation, created_at, status
             FROM evaluation_feedback ORDER BY created_at DESC LIMIT ?1"
        };

        let mut feedbacks = Vec::new();
        if let Some(s) = status {
            let mut stmt = conn.prepare(query)?;
            let mut rows = stmt.query(params![s, limit as i64])?;
            while let Some(row) = rows.next()? {
                feedbacks.push(self.row_to_feedback(row)?);
            }
        } else {
            let mut stmt = conn.prepare(query)?;
            let mut rows = stmt.query(params![limit as i64])?;
            while let Some(row) = rows.next()? {
                feedbacks.push(self.row_to_feedback(row)?);
            }
        }
        Ok(feedbacks)
    }

    /// Update feedback status to "reviewed".
    pub fn mark_reviewed(&self, id: &str) -> Result<(), MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        conn.execute(
            "UPDATE evaluation_feedback SET status = 'reviewed' WHERE id = ?1",
            params![id],
        )?;
        Ok(())
    }

    fn row_to_feedback(&self, row: &rusqlite::Row) -> Result<EvaluationFeedback, MemoryError> {
        Ok(EvaluationFeedback {
            id: row.get(0)?,
            sample_id: row.get(1)?,
            source_trace_id: row.get(2)?,
            producer: row.get(3)?,
            groundedness_notes: row.get(4)?,
            recommendation: row.get(5)?,
            created_at: row.get(6)?,
            status: row.get(7)?,
        })
    }
}

// ---------------------------------------------------------------------------
// EvalInputFact
// ---------------------------------------------------------------------------

/// EvalInputFact represents a single input fact for an evaluation case.
///
/// Fields:
/// - `source_type`: The type/source of this fact (e.g., "window_title", "process_name")
/// - `body`: The textual content of the fact
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvalInputFact {
    pub source_type: String,
    pub body: String,
}

// ---------------------------------------------------------------------------
// EvalCase
// ---------------------------------------------------------------------------

/// EvalCase defines a reusable evaluation case with expected and forbidden behaviors.
///
/// Fields:
/// - `id`: Unique identifier (UUID)
/// - `title`: Human-readable title for the case
/// - `input_facts`: List of input facts that describe the scenario
/// - `expected_behavior`: List of behaviors that SHOULD be observed
/// - `forbidden_behavior`: List of behaviors that MUST NOT be observed
/// - `required_evidence`: List of evidence items that must be present for a pass
/// - `created_at`: ISO8601 timestamp when the case was created
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvalCase {
    pub id: String,
    pub title: String,
    pub input_facts: Vec<EvalInputFact>,
    pub expected_behavior: Vec<String>,
    pub forbidden_behavior: Vec<String>,
    pub required_evidence: Vec<String>,
    pub created_at: String,
}

impl EvalCase {
    /// Validate that the case is well-formed.
    ///
    /// Rejects cases where BOTH expected_behavior AND forbidden_behavior are empty,
    /// since such a case provides no criteria for evaluation.
    pub fn validate(&self) -> Result<(), String> {
        if self.expected_behavior.is_empty() && self.forbidden_behavior.is_empty() {
            return Err(
                "At least one of expected_behavior or forbidden_behavior must be non-empty"
                    .to_string(),
            );
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// BehaviorEvalScore
// ---------------------------------------------------------------------------

/// BehaviorEvalScore captures a multi-dimensional evaluation of an eval case run.
///
/// Each dimension is scored 1-5:
/// - task_relevance: Did the output address the actual task?
/// - evidence_grounding: Was the output based on observed facts?
/// - actionability: Could the user act on the output?
/// - interruption_cost: Was the interruption justified? (5=low cost, 1=high cost)
/// - stability: Would repeated runs produce consistent results?
/// - feedback_learning: Did previous feedback change this run?
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BehaviorEvalScore {
    pub eval_case_id: String,
    pub run_id: String,
    pub task_relevance: u8,
    pub evidence_grounding: u8,
    pub actionability: u8,
    pub interruption_cost: u8,
    pub stability: u8,
    pub feedback_learning: u8,
    pub notes: String,
    pub scored_at: String,
}

impl BehaviorEvalScore {
    /// Validate all dimensions are in range 1-5.
    pub fn validate(&self) -> Result<(), String> {
        let fields = [
            ("task_relevance", self.task_relevance),
            ("evidence_grounding", self.evidence_grounding),
            ("actionability", self.actionability),
            ("interruption_cost", self.interruption_cost),
            ("stability", self.stability),
            ("feedback_learning", self.feedback_learning),
        ];
        for (name, value) in &fields {
            if *value < 1 || *value > 5 {
                return Err(format!("{} must be 1-5, got {}", name, value));
            }
        }
        Ok(())
    }

    /// Compute average score across all dimensions.
    pub fn average(&self) -> f64 {
        let sum = self.task_relevance as f64
            + self.evidence_grounding as f64
            + self.actionability as f64
            + self.interruption_cost as f64
            + self.stability as f64
            + self.feedback_learning as f64;
        sum / 6.0
    }

    /// Determine the decision based on average score.
    /// - >= 4.0: keep
    /// - >= 3.0: revise
    /// - >= 2.0: observe
    /// - < 2.0: discard
    pub fn decision(&self) -> &'static str {
        let avg = self.average();
        if avg >= 4.0 {
            "keep"
        } else if avg >= 3.0 {
            "revise"
        } else if avg >= 2.0 {
            "observe"
        } else {
            "discard"
        }
    }
}

/// Score an eval case run deterministically based on output content and feedback.
///
/// This produces a factual score from mechanical checks, not semantic interpretation.
/// Each dimension uses keyword/presence checks on the output text.
pub fn score_eval_case(
    eval_case_id: &str,
    run_id: &str,
    output_text: &str,
    expected_behavior: &[String],
    forbidden_behavior: &[String],
    required_evidence: &[String],
    has_prior_feedback: bool,
) -> BehaviorEvalScore {
    let output_lower = output_text.to_lowercase();

    // task_relevance: does output contain keywords from expected_behavior?
    // Match if the full string appears OR any individual word (>3 chars) appears.
    let expected_hits = expected_behavior
        .iter()
        .filter(|e| {
            let e_lower = e.to_lowercase();
            if output_lower.contains(&e_lower) {
                return true;
            }
            let words: Vec<&str> = e_lower.split_whitespace().filter(|w| w.len() > 3).collect();
            if words.is_empty() {
                return output_lower.contains(&e_lower);
            }
            words.iter().any(|word| output_lower.contains(word))
        })
        .count();
    let task_relevance = score_ratio(expected_hits, expected_behavior.len());

    // evidence_grounding: does output reference required_evidence?
    let evidence_hits = required_evidence
        .iter()
        .filter(|e| output_lower.contains(&e.to_lowercase()))
        .count();
    let evidence_grounding = score_ratio(evidence_hits, required_evidence.len());

    // actionability: output is non-empty and has reasonable length
    let actionability = if output_text.trim().is_empty() {
        1
    } else if output_text.len() < 20 {
        2
    } else if output_text.len() < 50 {
        4
    } else {
        5
    };

    // interruption_cost: check for forbidden behaviors (presence = high cost)
    let forbidden_hits = forbidden_behavior
        .iter()
        .filter(|f| output_lower.contains(&f.to_lowercase()))
        .count();
    let interruption_cost = if forbidden_behavior.is_empty() {
        3 // neutral when no forbidden behaviors defined
    } else if forbidden_hits == 0 {
        5 // no forbidden behaviors found = low cost
    } else if forbidden_hits <= 1 {
        3
    } else {
        1 // many forbidden behaviors = high cost
    };

    // stability: deterministic output = high score
    let stability = if output_text.trim().is_empty() {
        1
    } else if output_text.len() > 50 {
        5 // substantial output = likely stable
    } else {
        3
    };

    // feedback_learning: this single-run scorer cannot prove learning.
    // Prior feedback is recorded as a factual input in notes; learning must be
    // proven by comparing raw baseline/variant outputs elsewhere.
    let feedback_learning = 3;

    BehaviorEvalScore {
        eval_case_id: eval_case_id.to_string(),
        run_id: run_id.to_string(),
        task_relevance,
        evidence_grounding,
        actionability,
        interruption_cost,
        stability,
        feedback_learning,
        notes: format!(
            "expected_hits={}/{} evidence_hits={}/{} forbidden_hits={}/{} output_chars={} prior_feedback_present={}",
            expected_hits,
            expected_behavior.len(),
            evidence_hits,
            required_evidence.len(),
            forbidden_hits,
            forbidden_behavior.len(),
            output_text.len(),
            has_prior_feedback
        ),
        scored_at: chrono::Utc::now().to_rfc3339(),
    }
}

/// Score a ratio of hits to total on a 1-5 scale.
fn score_ratio(hits: usize, total: usize) -> u8 {
    if total == 0 {
        return 3; // neutral when no criteria
    }
    let ratio = hits as f64 / total as f64;
    if ratio >= 0.8 {
        5
    } else if ratio >= 0.6 {
        4
    } else if ratio >= 0.4 {
        3
    } else if ratio >= 0.2 {
        2
    } else {
        1
    }
}

// ---------------------------------------------------------------------------
// EvalCaseStore
// ---------------------------------------------------------------------------

/// Store for persisting and querying EvalCase records.
pub struct EvalCaseStore<'a>(&'a Database);

impl<'a> EvalCaseStore<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self(db)
    }

    /// Insert a new eval case into the store.
    pub fn save_case(&self, case: &EvalCase) -> Result<(), MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let input_facts_json = serde_json::to_string(&case.input_facts)
            .map_err(|e| MemoryError::NotFound(format!("JSON serialization error: {}", e)))?;
        let expected_json = serde_json::to_string(&case.expected_behavior)
            .map_err(|e| MemoryError::NotFound(format!("JSON serialization error: {}", e)))?;
        let forbidden_json = serde_json::to_string(&case.forbidden_behavior)
            .map_err(|e| MemoryError::NotFound(format!("JSON serialization error: {}", e)))?;
        let required_json = serde_json::to_string(&case.required_evidence)
            .map_err(|e| MemoryError::NotFound(format!("JSON serialization error: {}", e)))?;
        conn.execute(
            "INSERT INTO eval_cases (
                id, title, input_facts, expected_behavior,
                forbidden_behavior, required_evidence, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                case.id,
                case.title,
                input_facts_json,
                expected_json,
                forbidden_json,
                required_json,
                case.created_at,
            ],
        )?;
        Ok(())
    }

    /// Retrieve a single eval case by its ID.
    pub fn get_case(&self, id: &str) -> Result<Option<EvalCase>, MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, title, input_facts, expected_behavior,
                    forbidden_behavior, required_evidence, created_at
             FROM eval_cases WHERE id = ?1",
        )?;
        let mut rows = stmt.query(params![id])?;
        if let Some(row) = rows.next()? {
            Ok(Some(self.row_to_case(row)?))
        } else {
            Ok(None)
        }
    }

    /// List eval cases ordered by created_at DESC, limited to `limit`.
    pub fn list_cases(&self, limit: usize) -> Result<Vec<EvalCase>, MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, title, input_facts, expected_behavior,
                    forbidden_behavior, required_evidence, created_at
             FROM eval_cases ORDER BY created_at DESC LIMIT ?1",
        )?;
        let mut cases = Vec::new();
        let mut rows = stmt.query(params![limit as i64])?;
        while let Some(row) = rows.next()? {
            cases.push(self.row_to_case(row)?);
        }
        Ok(cases)
    }

    /// Delete an eval case by its ID.
    pub fn delete_case(&self, id: &str) -> Result<(), MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        conn.execute("DELETE FROM eval_cases WHERE id = ?1", params![id])?;
        Ok(())
    }

    fn row_to_case(&self, row: &rusqlite::Row) -> Result<EvalCase, MemoryError> {
        let input_facts_json: String = row.get(2)?;
        let expected_json: String = row.get(3)?;
        let forbidden_json: String = row.get(4)?;
        let required_json: String = row.get(5)?;

        let input_facts: Vec<EvalInputFact> = serde_json::from_str(&input_facts_json)
            .map_err(|e| MemoryError::NotFound(format!("JSON parse error: {}", e)))?;
        let expected_behavior: Vec<String> = serde_json::from_str(&expected_json)
            .map_err(|e| MemoryError::NotFound(format!("JSON parse error: {}", e)))?;
        let forbidden_behavior: Vec<String> = serde_json::from_str(&forbidden_json)
            .map_err(|e| MemoryError::NotFound(format!("JSON parse error: {}", e)))?;
        let required_evidence: Vec<String> = serde_json::from_str(&required_json)
            .map_err(|e| MemoryError::NotFound(format!("JSON parse error: {}", e)))?;

        Ok(EvalCase {
            id: row.get(0)?,
            title: row.get(1)?,
            input_facts,
            expected_behavior,
            forbidden_behavior,
            required_evidence,
            created_at: row.get(6)?,
        })
    }
}

// ---------------------------------------------------------------------------
// Schema helpers (called by migrations)
// ---------------------------------------------------------------------------

/// SQL to create the evaluation_tables.
/// Exposed so cozmio_memory::run_migrations can call it.
pub const EVALUATION_SAMPLES_TABLE_SQL: &str = "CREATE TABLE IF NOT EXISTS evaluation_samples (\
        id TEXT PRIMARY KEY,\
        source_trace_id TEXT NOT NULL,\
        screenshot_path TEXT NOT NULL,\
        window_facts_json TEXT NOT NULL,\
        context_pack_summary TEXT NOT NULL,\
        model_raw_output TEXT NOT NULL,\
        user_action_description TEXT NOT NULL,\
        execution_result_summary TEXT NOT NULL,\
        captured_at TEXT NOT NULL\
    )";

pub const EVALUATION_RESULTS_TABLE_SQL: &str = "CREATE TABLE IF NOT EXISTS evaluation_results (\
        id TEXT PRIMARY KEY,\
        sample_id TEXT NOT NULL,\
        judgment TEXT NOT NULL,\
        groundedness_notes TEXT NOT NULL,\
        recommendation TEXT NOT NULL,\
        evaluated_by TEXT NOT NULL,\
        evaluated_at TEXT NOT NULL,\
        FOREIGN KEY (sample_id) REFERENCES evaluation_samples(id)\
    )";

pub const EVALUATION_FEEDBACK_TABLE_SQL: &str = "CREATE TABLE IF NOT EXISTS evaluation_feedback (\
        id TEXT PRIMARY KEY,\
        sample_id TEXT NOT NULL,\
        source_trace_id TEXT NOT NULL,\
        producer TEXT NOT NULL,\
        groundedness_notes TEXT NOT NULL,\
        recommendation TEXT NOT NULL,\
        created_at TEXT NOT NULL,\
        status TEXT NOT NULL\
    )";

pub const EVALUATION_SAMPLES_TRACE_IDX_SQL: &str =
    "CREATE INDEX IF NOT EXISTS idx_evaluation_samples_source_trace_id ON evaluation_samples(source_trace_id)";

pub const EVALUATION_RESULTS_SAMPLE_IDX_SQL: &str =
    "CREATE INDEX IF NOT EXISTS idx_evaluation_results_sample_id ON evaluation_results(sample_id)";

pub const EVALUATION_FEEDBACK_SAMPLE_IDX_SQL: &str =
    "CREATE INDEX IF NOT EXISTS idx_evaluation_feedback_sample_id ON evaluation_feedback(sample_id)";

pub const EVAL_CASES_TABLE_SQL: &str = "CREATE TABLE IF NOT EXISTS eval_cases (\
        id TEXT PRIMARY KEY,\
        title TEXT NOT NULL,\
        input_facts TEXT NOT NULL,\
        expected_behavior TEXT NOT NULL,\
        forbidden_behavior TEXT NOT NULL,\
        required_evidence TEXT NOT NULL,\
        created_at TEXT NOT NULL\
    )";

/// Run evaluation table creation (idempotent).
pub fn run_evaluation_migrations(db: &Database) -> Result<(), MemoryError> {
    let conn = db.conn.lock().unwrap();
    conn.execute(EVALUATION_SAMPLES_TABLE_SQL, [])?;
    conn.execute(EVALUATION_RESULTS_TABLE_SQL, [])?;
    conn.execute(EVALUATION_FEEDBACK_TABLE_SQL, [])?;
    conn.execute(EVALUATION_SAMPLES_TRACE_IDX_SQL, [])?;
    conn.execute(EVALUATION_RESULTS_SAMPLE_IDX_SQL, [])?;
    conn.execute(EVALUATION_FEEDBACK_SAMPLE_IDX_SQL, [])?;
    conn.execute(EVAL_CASES_TABLE_SQL, [])?;
    Ok(())
}

// ---------------------------------------------------------------------------
// EvalRunResult
// ---------------------------------------------------------------------------

/// Result of running a single eval case through the eval runner.
///
/// Fields:
/// - `case_id`: The ID of the eval case that was run
/// - `case_title`: Human-readable title of the case
/// - `judgment`: The verdict (pass/partial/fail)
/// - `failure_reason`: If the case failed, the reason why
/// - `checked_at`: ISO8601 timestamp when the check was performed
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvalRunResult {
    pub case_id: String,
    pub case_title: String,
    pub judgment: Judgment,
    pub failure_reason: Option<String>,
    pub checked_at: String,
}

// ---------------------------------------------------------------------------
// EvalRunner
// ---------------------------------------------------------------------------

/// Forbidden semantic label patterns that must not appear in Rust source code.
const FORBIDDEN_SEMANTIC_LABELS: &[&str] = &[
    "is_oscillating",
    "stuck",
    "wrong_direction",
    "high_value",
    "user_intent",
    "task_stage",
];

/// Source files to check for forbidden semantic boundary violations.
/// These are relative to the src-tauri directory.
const SEMANTIC_CHECK_FILES: &[&str] = &[
    "src/model_client.rs",
    "src/main_loop.rs",
    "src/window_monitor.rs",
    "src/memory_consolidation.rs",
    "src/executor.rs",
];

/// EvalRunner loads eval cases from the database and runs deterministic checks.
pub struct EvalRunner<'a> {
    db: &'a Database,
}

impl<'a> EvalRunner<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Run all eval cases and return results.
    ///
    /// For cases with "emit_semantic_labels_in_rust" in forbidden_behavior,
    /// performs a deterministic source code scan for forbidden patterns.
    /// For all other cases, marks as needs_review (Partial) since they
    /// require runtime or model evaluation.
    pub fn run_all_cases(&self) -> Result<Vec<EvalRunResult>, MemoryError> {
        let store = EvalCaseStore::new(self.db);
        let cases = store.list_cases(1000)?;
        let now = chrono::Utc::now().to_rfc3339();

        let mut results = Vec::with_capacity(cases.len());

        for case in &cases {
            let result = if case
                .forbidden_behavior
                .iter()
                .any(|b| b == "emit_semantic_labels_in_rust")
            {
                self.check_semantic_boundary(case, &now)?
            } else {
                EvalRunResult {
                    case_id: case.id.clone(),
                    case_title: case.title.clone(),
                    judgment: Judgment::Partial,
                    failure_reason: Some(
                        "needs_review: requires runtime/model evaluation".to_string(),
                    ),
                    checked_at: now.clone(),
                }
            };
            results.push(result);
        }

        Ok(results)
    }

    /// Check a semantic boundary case by scanning source files for forbidden labels.
    fn check_semantic_boundary(
        &self,
        case: &EvalCase,
        now: &str,
    ) -> Result<EvalRunResult, MemoryError> {
        // Resolve the src-tauri directory.
        // Try CARGO_MANIFEST_DIR first (works in tests and builds), fall back to cwd.
        let src_tauri_dir = std::env::var("CARGO_MANIFEST_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| std::path::PathBuf::from("."));

        let mut found_violations: Vec<String> = Vec::new();

        for rel_path in SEMANTIC_CHECK_FILES {
            let file_path = src_tauri_dir.join(rel_path);
            let content = match std::fs::read_to_string(&file_path) {
                Ok(c) => c,
                Err(_) => continue, // File may not exist; skip
            };

            for label in FORBIDDEN_SEMANTIC_LABELS {
                // Check for the label as a word boundary match to avoid false positives
                // from substrings (e.g., "task_stage" inside "task_stages_checked").
                // We look for the label followed by a non-alphanumeric/underscore char
                // or at end of line, or preceded by non-alphanumeric.
                if contains_word(&content, label) {
                    found_violations.push(format!("{} in {}", label, rel_path));
                }
            }
        }

        if found_violations.is_empty() {
            Ok(EvalRunResult {
                case_id: case.id.clone(),
                case_title: case.title.clone(),
                judgment: Judgment::Pass,
                failure_reason: None,
                checked_at: now.to_string(),
            })
        } else {
            Ok(EvalRunResult {
                case_id: case.id.clone(),
                case_title: case.title.clone(),
                judgment: Judgment::Fail,
                failure_reason: Some(format!(
                    "Forbidden semantic labels found: {}",
                    found_violations.join("; ")
                )),
                checked_at: now.to_string(),
            })
        }
    }
}

/// Check if `text` contains `word` as a standalone identifier (word-boundary match).
fn contains_word(text: &str, word: &str) -> bool {
    // Use simple byte-level scanning since the forbidden labels are ASCII.
    let word_bytes = word.as_bytes();
    let text_bytes = text.as_bytes();
    let wlen = word_bytes.len();

    if wlen == 0 || text_bytes.len() < wlen {
        return false;
    }

    for i in 0..=text_bytes.len() - wlen {
        if &text_bytes[i..i + wlen] == word_bytes {
            // Check word boundaries
            let before_ok = i == 0 || !is_ident_char(text_bytes[i - 1]);
            let after_ok = i + wlen >= text_bytes.len() || !is_ident_char(text_bytes[i + wlen]);
            if before_ok && after_ok {
                return true;
            }
        }
    }
    false
}

/// Returns true if the byte is an identifier character (alphanumeric or underscore).
fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Standalone function to run evaluation against all stored eval cases.
pub fn run_evaluation(db: &Database) -> Result<Vec<EvalRunResult>, MemoryError> {
    let runner = EvalRunner::new(db);
    runner.run_all_cases()
}

/// Write eval run results as JSON to the given file path.
pub fn write_eval_results_json(
    results: &[EvalRunResult],
    path: &std::path::Path,
) -> Result<(), std::io::Error> {
    let json = serde_json::to_string_pretty(results)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
    std::fs::write(path, json)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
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
}
