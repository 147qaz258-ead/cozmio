use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const FORBIDDEN_SEMANTIC_METADATA_KEYS: &[&str] = &[
    "intent",
    "task_stage",
    "stuck",
    "important",
    "relevant",
    "should_notify",
];

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SourceType {
    ScreenWindow,
    ScreenshotRef,
    AppLog,
    AgentTranscript,
    UserChat,
    Link,
    File,
    CommandOutput,
    Feedback,
    ExecutionResult,
}

impl SourceType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ScreenWindow => "screen_window",
            Self::ScreenshotRef => "screenshot_ref",
            Self::AppLog => "app_log",
            Self::AgentTranscript => "agent_transcript",
            Self::UserChat => "user_chat",
            Self::Link => "link",
            Self::File => "file",
            Self::CommandOutput => "command_output",
            Self::Feedback => "feedback",
            Self::ExecutionResult => "execution_result",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EvidenceEnvelope {
    pub id: String,
    pub captured_at: String,
    pub source_type: SourceType,
    pub source_ref: String,
    pub raw_excerpt: String,
    pub storage_path: String,
    pub content_hash: String,
    pub provenance: String,
    #[serde(default)]
    pub mechanical_metadata: BTreeMap<String, String>,
}

impl EvidenceEnvelope {
    pub fn new(
        id: impl Into<String>,
        source_type: SourceType,
        source_ref: impl Into<String>,
        raw_excerpt: impl Into<String>,
        storage_path: impl Into<String>,
        content_hash: impl Into<String>,
        provenance: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            captured_at: Utc::now().to_rfc3339(),
            source_type,
            source_ref: source_ref.into(),
            raw_excerpt: raw_excerpt.into(),
            storage_path: storage_path.into(),
            content_hash: content_hash.into(),
            provenance: provenance.into(),
            mechanical_metadata: BTreeMap::new(),
        }
    }

    pub fn with_captured_at(mut self, captured_at: impl Into<String>) -> Self {
        self.captured_at = captured_at.into();
        self
    }

    pub fn with_metadata(
        mut self,
        key: impl Into<String>,
        value: impl Into<String>,
    ) -> Result<Self, EvidenceValidationError> {
        self.insert_metadata(key, value)?;
        Ok(self)
    }

    pub fn insert_metadata(
        &mut self,
        key: impl Into<String>,
        value: impl Into<String>,
    ) -> Result<(), EvidenceValidationError> {
        let key = key.into();
        reject_forbidden_semantic_metadata_key(&key)?;
        self.mechanical_metadata.insert(key, value.into());
        Ok(())
    }

    pub fn validate(&self) -> Result<(), EvidenceValidationError> {
        if self.id.trim().is_empty() {
            return Err(EvidenceValidationError::EmptyField("id"));
        }
        if self.captured_at.trim().is_empty() {
            return Err(EvidenceValidationError::EmptyField("captured_at"));
        }
        if self.source_ref.trim().is_empty() {
            return Err(EvidenceValidationError::EmptyField("source_ref"));
        }
        if self.content_hash.trim().is_empty() {
            return Err(EvidenceValidationError::EmptyField("content_hash"));
        }
        if self.provenance.trim().is_empty() {
            return Err(EvidenceValidationError::EmptyField("provenance"));
        }

        for key in self.mechanical_metadata.keys() {
            reject_forbidden_semantic_metadata_key(key)?;
        }

        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvidenceValidationError {
    EmptyField(&'static str),
    ForbiddenSemanticMetadataKey(String),
}

impl std::fmt::Display for EvidenceValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyField(field) => write!(f, "evidence envelope field is empty: {field}"),
            Self::ForbiddenSemanticMetadataKey(key) => {
                write!(f, "metadata key is reserved for agent semantics: {key}")
            }
        }
    }
}

impl std::error::Error for EvidenceValidationError {}

pub fn reject_forbidden_semantic_metadata_key(key: &str) -> Result<(), EvidenceValidationError> {
    let normalized = key.trim().to_ascii_lowercase();
    if FORBIDDEN_SEMANTIC_METADATA_KEYS
        .iter()
        .any(|forbidden| normalized == *forbidden)
    {
        return Err(EvidenceValidationError::ForbiddenSemanticMetadataKey(
            key.to_string(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_envelope(source_type: SourceType) -> EvidenceEnvelope {
        EvidenceEnvelope::new(
            format!("evidence-{}", source_type.as_str()),
            source_type,
            "source://example",
            "raw factual excerpt",
            "memory/raw/example.json",
            "sha256:abc",
            "test fixture",
        )
        .with_captured_at("2026-05-19T23:00:00+08:00")
    }

    #[test]
    fn evidence_envelope_serializes_roundtrip() {
        let mut envelope = sample_envelope(SourceType::CommandOutput);
        envelope
            .insert_metadata("exit_code", "0")
            .expect("mechanical metadata should be accepted");

        let json = serde_json::to_string_pretty(&envelope).unwrap();
        assert!(json.contains("command_output"));
        let decoded: EvidenceEnvelope = serde_json::from_str(&json).unwrap();

        assert_eq!(decoded, envelope);
        decoded.validate().unwrap();
    }

    #[test]
    fn every_source_type_can_be_constructed_and_validated() {
        let source_types = [
            SourceType::ScreenWindow,
            SourceType::ScreenshotRef,
            SourceType::AppLog,
            SourceType::AgentTranscript,
            SourceType::UserChat,
            SourceType::Link,
            SourceType::File,
            SourceType::CommandOutput,
            SourceType::Feedback,
            SourceType::ExecutionResult,
        ];

        for source_type in source_types {
            let envelope = sample_envelope(source_type);
            envelope.validate().unwrap();
            assert_eq!(source_type.as_str(), envelope.source_type.as_str());
        }
    }

    #[test]
    fn forbidden_semantic_metadata_is_rejected() {
        for forbidden in FORBIDDEN_SEMANTIC_METADATA_KEYS {
            let mut envelope = sample_envelope(SourceType::ScreenWindow);
            let error = envelope
                .insert_metadata(*forbidden, "true")
                .expect_err("semantic metadata must be rejected");

            assert_eq!(
                error,
                EvidenceValidationError::ForbiddenSemanticMetadataKey((*forbidden).to_string())
            );
        }
    }

    #[test]
    fn validate_rejects_empty_required_fields() {
        let mut envelope = sample_envelope(SourceType::Link);
        envelope.source_ref.clear();

        assert_eq!(
            envelope.validate().unwrap_err(),
            EvidenceValidationError::EmptyField("source_ref")
        );
    }
}
