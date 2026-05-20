use cozmio_memory::MemoryError;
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
pub(crate) fn score_ratio(hits: usize, total: usize) -> u8 {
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
pub fn run_evaluation_migrations(db: &cozmio_memory::Database) -> Result<(), MemoryError> {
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
