use cozmio_memory::{Database, MemoryError};

use super::eval_case_store::EvalCaseStore;
use super::types::{EvalCase, EvalRunResult, Judgment};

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
    "src/context/model_client.rs",
    "src/main_loop.rs",
    "src/perception/capture/window_snapshot.rs",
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
pub fn contains_word(text: &str, word: &str) -> bool {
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
pub(crate) fn is_ident_char(b: u8) -> bool {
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
