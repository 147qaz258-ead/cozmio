use serde::{Deserialize, Serialize};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use thiserror::Error;

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

#[derive(Error, Debug)]
pub enum EvidenceWriterError {
    #[error("IO error writing evidence: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, EvidenceWriterError>;

// ---------------------------------------------------------------------------
// Evidence kinds
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceKind {
    OcrSpan,
    EmailMessage,
    FileChange,
    WindowEvent,
    UserInput,
    WebPage,
}

impl EvidenceKind {
    /// Default privacy level per kind, as specified in the design.
    pub fn default_privacy_level(&self) -> PrivacyLevel {
        match self {
            EvidenceKind::OcrSpan => PrivacyLevel::LocalOnly,
            EvidenceKind::EmailMessage => PrivacyLevel::CanEmbed,
            EvidenceKind::FileChange => PrivacyLevel::LocalOnly,
            EvidenceKind::WindowEvent => PrivacyLevel::LocalOnly,
            EvidenceKind::UserInput => PrivacyLevel::LocalOnly,
            EvidenceKind::WebPage => PrivacyLevel::CanEmbed,
        }
    }
}

// ---------------------------------------------------------------------------
// Privacy levels
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum PrivacyLevel {
    LocalOnly,
    CanEmbed,
    CanSendRemote,
}

// ---------------------------------------------------------------------------
// EvidenceLocation
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EvidenceLocation {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bbox: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_path: Option<String>,
}

// ---------------------------------------------------------------------------
// EvidenceEvent
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EvidenceEvent {
    pub id: String,
    pub kind: EvidenceKind,
    pub raw_text: String,
    pub source: String,
    pub captured_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<EvidenceLocation>,
    pub privacy_level: PrivacyLevel,
    #[serde(default = "default_schema_version")]
    pub schema_version: String,
}

fn default_schema_version() -> String {
    "1".to_string()
}

// ---------------------------------------------------------------------------
// EvidenceWriter
// ---------------------------------------------------------------------------

pub struct EvidenceWriter {
    path: PathBuf,
}

impl EvidenceWriter {
    /// Create a new writer that appends to `evidence_events.jsonl` inside the
    /// given directory. The file is created if it does not exist.
    pub fn new(dir: &Path) -> Self {
        Self {
            path: dir.join("evidence_events.jsonl"),
        }
    }

    /// Append one evidence event as a single JSON line.
    pub fn write(&mut self, event: &EvidenceEvent) -> Result<()> {
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        let mut line = serde_json::to_string(event)?;
        line.push('\n');
        file.write_all(line.as_bytes())?;
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn write_and_read_roundtrip() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut writer = EvidenceWriter::new(dir.path());

        let event = EvidenceEvent {
            id: "ev-001".to_string(),
            kind: EvidenceKind::OcrSpan,
            raw_text: "Hello world".to_string(),
            source: "screen_capture".to_string(),
            captured_at: "2026-07-05T12:00:00Z".to_string(),
            location: Some(EvidenceLocation {
                window_id: Some("win-1".to_string()),
                bbox: Some("0,0,100,50".to_string()),
                file_path: None,
            }),
            privacy_level: PrivacyLevel::LocalOnly,
            schema_version: "1".to_string(),
        };

        writer.write(&event).expect("write");

        let content = fs::read_to_string(dir.path().join("evidence_events.jsonl"))
            .expect("read file");
        let parsed: EvidenceEvent = serde_json::from_str(content.trim()).expect("parse");
        assert_eq!(parsed, event);
    }

    #[test]
    fn default_privacy_for_ocr_is_local_only() {
        assert_eq!(
            EvidenceKind::OcrSpan.default_privacy_level(),
            PrivacyLevel::LocalOnly
        );
    }

    #[test]
    fn default_privacy_for_email_is_can_embed() {
        assert_eq!(
            EvidenceKind::EmailMessage.default_privacy_level(),
            PrivacyLevel::CanEmbed
        );
    }

    #[test]
    fn schema_version_defaults_to_1() {
        let json = r#"{"id":"x","kind":"ocr_span","raw_text":"","source":"","captured_at":"","privacy_level":"local_only"}"#;
        let event: EvidenceEvent = serde_json::from_str(json).expect("parse");
        assert_eq!(event.schema_version, "1");
    }
}
