use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use thiserror::Error;
use tracing::warn;

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

#[derive(Error, Debug)]
pub enum DecisionReaderError {
    #[error("IO error reading decisions: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON deserialization error: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, DecisionReaderError>;

// ---------------------------------------------------------------------------
// Decision types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum DecisionType {
    Null,
    Prepare,
    Surface,
}

// ---------------------------------------------------------------------------
// WakeDecisionRecord
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WakeDecisionRecord {
    pub id: String,
    pub kind: String,
    pub event_id: String,
    pub winner_anchor_id: String,
    pub decision_type: DecisionType,
    pub ranked_anchor_ids: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub reason_text: String,
    pub decided_at: String,
    pub schema_version: String,
}

impl WakeDecisionRecord {
    /// Returns true if this decision should trigger a Tauri event emission
    /// (i.e. the decision type is `Surface`).
    pub fn should_emit(&self) -> bool {
        self.decision_type == DecisionType::Surface
    }
}

// ---------------------------------------------------------------------------
// DecisionReader
// ---------------------------------------------------------------------------

pub struct DecisionReader {
    path: PathBuf,
    reader: Option<BufReader<File>>,
    line_number: u64,
}

impl DecisionReader {
    /// Create a new reader for `wake_decisions.jsonl` inside the given
    /// directory. The file is opened lazily on the first `read_next` call.
    pub fn new(dir: &Path) -> Self {
        Self {
            path: dir.join("wake_decisions.jsonl"),
            reader: None,
            line_number: 0,
        }
    }

    /// Read the next decision record from the JSONL file.
    ///
    /// Returns `Ok(None)` when the end of the file is reached.
    /// Returns `Ok(Some(record))` for each successfully parsed line.
    /// Malformed lines are skipped with a warning and do not cause an error.
    pub fn read_next(&mut self) -> Result<Option<WakeDecisionRecord>> {
        // Lazily open the file on first call.
        if self.reader.is_none() {
            if !self.path.exists() {
                return Ok(None);
            }
            let file = File::open(&self.path)?;
            self.reader = Some(BufReader::new(file));
        }

        let reader = self
            .reader
            .as_mut()
            .expect("reader must be initialized above");

        loop {
            let mut line = String::new();
            match reader.read_line(&mut line) {
                Ok(0) => return Ok(None), // EOF
                Ok(_) => {
                    self.line_number += 1;
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue; // skip blank lines
                    }
                    match serde_json::from_str::<WakeDecisionRecord>(trimmed) {
                        Ok(record) => return Ok(Some(record)),
                        Err(e) => {
                            warn!(
                                "Skipping malformed decision at line {}: {}",
                                self.line_number, e
                            );
                            continue; // skip malformed lines
                        }
                    }
                }
                Err(e) => return Err(DecisionReaderError::Io(e)),
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn read_single_decision() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("wake_decisions.jsonl");
        let mut f = File::create(&path).expect("create");

        let record = WakeDecisionRecord {
            id: "dec-001".to_string(),
            kind: "wake_decision".to_string(),
            event_id: "ev-001".to_string(),
            winner_anchor_id: "anchor-A".to_string(),
            decision_type: DecisionType::Surface,
            ranked_anchor_ids: vec!["anchor-A".to_string(), "anchor-B".to_string()],
            evidence_refs: vec!["ev-001".to_string()],
            reason_text: "User is actively reading email".to_string(),
            decided_at: "2026-07-05T12:00:01Z".to_string(),
            schema_version: "1".to_string(),
        };

        let json = serde_json::to_string(&record).expect("serialize");
        writeln!(f, "{}", json).expect("write");
        drop(f);

        let mut reader = DecisionReader::new(dir.path());
        let got = reader.read_next().expect("read").expect("some");
        assert_eq!(got, record);
        assert!(got.should_emit());
        assert!(reader.read_next().expect("read eof").is_none());
    }

    #[test]
    fn null_decision_should_not_emit() {
        let record = WakeDecisionRecord {
            id: "dec-002".to_string(),
            kind: "wake_decision".to_string(),
            event_id: "ev-002".to_string(),
            winner_anchor_id: "anchor-C".to_string(),
            decision_type: DecisionType::Null,
            ranked_anchor_ids: vec![],
            evidence_refs: vec![],
            reason_text: "No significant activity".to_string(),
            decided_at: "2026-07-05T12:00:02Z".to_string(),
            schema_version: "1".to_string(),
        };
        assert!(!record.should_emit());
    }

    #[test]
    fn prepare_decision_should_not_emit() {
        let record = WakeDecisionRecord {
            id: "dec-003".to_string(),
            kind: "wake_decision".to_string(),
            event_id: "ev-003".to_string(),
            winner_anchor_id: "anchor-D".to_string(),
            decision_type: DecisionType::Prepare,
            ranked_anchor_ids: vec!["anchor-D".to_string()],
            evidence_refs: vec!["ev-003".to_string()],
            reason_text: "Preloading context".to_string(),
            decided_at: "2026-07-05T12:00:03Z".to_string(),
            schema_version: "1".to_string(),
        };
        assert!(!record.should_emit());
    }

    #[test]
    fn malformed_lines_are_skipped() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("wake_decisions.jsonl");
        let mut f = File::create(&path).expect("create");

        writeln!(f, "not-json").expect("write bad");
        let good = WakeDecisionRecord {
            id: "dec-004".to_string(),
            kind: "wake_decision".to_string(),
            event_id: "ev-004".to_string(),
            winner_anchor_id: "anchor-E".to_string(),
            decision_type: DecisionType::Surface,
            ranked_anchor_ids: vec![],
            evidence_refs: vec![],
            reason_text: "test".to_string(),
            decided_at: "2026-07-05T12:00:04Z".to_string(),
            schema_version: "1".to_string(),
        };
        writeln!(f, "{}", serde_json::to_string(&good).expect("ser")).expect("write good");
        drop(f);

        let mut reader = DecisionReader::new(dir.path());
        let got = reader.read_next().expect("read").expect("some");
        assert_eq!(got.id, "dec-004");
    }

    #[test]
    fn missing_file_returns_none() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut reader = DecisionReader::new(dir.path());
        assert!(reader.read_next().expect("read").is_none());
    }
}
