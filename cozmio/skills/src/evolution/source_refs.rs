use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::types::{SkillSourceRef, SkillSourceStatus};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillSourceKind {
    Trace,
    ModelRun,
    ScreenSegment,
    UserCorrection,
    ExecutorOutput,
    FileArtifact,
    Other,
}

impl SkillSourceKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Trace => "trace",
            Self::ModelRun => "model_run",
            Self::ScreenSegment => "screen_segment",
            Self::UserCorrection => "user_correction",
            Self::ExecutorOutput => "executor_output",
            Self::FileArtifact => "file_artifact",
            Self::Other => "other",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillSourceRefInput {
    pub source_ref: String,
    pub source_kind: SkillSourceKind,
    pub display_path: Option<String>,
    pub timestamp_range: Option<String>,
    pub content_hash: Option<String>,
    pub redaction_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillSourceSummary {
    pub status: SkillSourceStatus,
    pub total_count: usize,
    pub available_count: usize,
    pub missing_count: usize,
    pub redacted_count: usize,
    pub source_kinds: Vec<String>,
    pub refs: Vec<SkillSourceRef>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceProbeResult {
    pub status: SkillSourceStatus,
    pub content_hash: Option<String>,
}

pub trait SkillSourceProbe {
    fn probe_source(&self, input: &SkillSourceRefInput) -> SourceProbeResult;
}

#[derive(Debug, Clone)]
pub struct FileArtifactSourceProbe {
    root: PathBuf,
}

impl FileArtifactSourceProbe {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }
}

impl SkillSourceProbe for FileArtifactSourceProbe {
    fn probe_source(&self, input: &SkillSourceRefInput) -> SourceProbeResult {
        if input.redaction_ref.is_some() {
            return SourceProbeResult {
                status: SkillSourceStatus::Redacted,
                content_hash: input.content_hash.clone(),
            };
        }

        let Some(path) = source_file_path(&self.root, input) else {
            return SourceProbeResult {
                status: SkillSourceStatus::Missing,
                content_hash: input.content_hash.clone(),
            };
        };

        if !path.exists() || !path.is_file() {
            return SourceProbeResult {
                status: SkillSourceStatus::Missing,
                content_hash: input.content_hash.clone(),
            };
        }

        let content_hash = match fs::read(&path) {
            Ok(bytes) => Some(format!("sha256:{}", sha256::digest(bytes))),
            Err(_) => input.content_hash.clone(),
        };
        SourceProbeResult {
            status: SkillSourceStatus::Available,
            content_hash,
        }
    }
}

pub fn normalize_source_refs(
    inputs: &[SkillSourceRefInput],
    probe: &dyn SkillSourceProbe,
) -> Vec<SkillSourceRef> {
    let mut refs = inputs
        .iter()
        .map(|input| {
            let probe_result = probe.probe_source(input);
            SkillSourceRef {
                source_ref: input.source_ref.trim().to_string(),
                source_kind: input.source_kind.as_str().to_string(),
                display_path: input.display_path.clone(),
                timestamp_range: input.timestamp_range.clone(),
                content_hash: probe_result
                    .content_hash
                    .or_else(|| input.content_hash.clone()),
                status: probe_result.status,
                redaction_ref: input.redaction_ref.clone(),
            }
        })
        .collect::<Vec<_>>();

    refs.sort_by(|left, right| {
        left.source_kind
            .cmp(&right.source_kind)
            .then_with(|| left.source_ref.cmp(&right.source_ref))
    });
    refs.dedup_by(|left, right| {
        left.source_ref == right.source_ref && left.source_kind == right.source_kind
    });
    refs
}

pub fn summarize_source_refs(refs: Vec<SkillSourceRef>) -> SkillSourceSummary {
    let mut source_kinds = BTreeSet::new();
    let mut available_count = 0;
    let mut missing_count = 0;
    let mut redacted_count = 0;

    for source_ref in &refs {
        source_kinds.insert(source_ref.source_kind.clone());
        match source_ref.status {
            SkillSourceStatus::Available => available_count += 1,
            SkillSourceStatus::Missing => missing_count += 1,
            SkillSourceStatus::Redacted => redacted_count += 1,
            SkillSourceStatus::Mixed => {}
        }
    }

    let status = aggregate_source_status(&refs);
    SkillSourceSummary {
        status,
        total_count: refs.len(),
        available_count,
        missing_count,
        redacted_count,
        source_kinds: source_kinds.into_iter().collect(),
        refs,
    }
}

pub fn aggregate_source_status(refs: &[SkillSourceRef]) -> SkillSourceStatus {
    if refs.is_empty() {
        return SkillSourceStatus::Missing;
    }

    let first = refs[0].status;
    if refs.iter().any(|source_ref| {
        source_ref.status == SkillSourceStatus::Mixed || source_ref.status != first
    }) {
        return SkillSourceStatus::Mixed;
    }

    first
}

pub fn timestamp_range(start: DateTime<Utc>, end: DateTime<Utc>) -> String {
    format!("{}/{}", start.to_rfc3339(), end.to_rfc3339())
}

fn source_file_path(root: &Path, input: &SkillSourceRefInput) -> Option<PathBuf> {
    let candidate = match input.display_path.as_deref() {
        Some(path) => path,
        None => input.source_ref.strip_prefix("file:")?,
    };
    let path = Path::new(candidate);
    if path.is_absolute() {
        return Some(path.to_path_buf());
    }
    Some(root.join(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(reference: &str, path: Option<String>) -> SkillSourceRefInput {
        SkillSourceRefInput {
            source_ref: reference.to_string(),
            source_kind: SkillSourceKind::Trace,
            display_path: path,
            timestamp_range: None,
            content_hash: None,
            redaction_ref: None,
        }
    }

    #[test]
    fn source_status_covers_available_missing_redacted_and_mixed() {
        let temp = tempfile::tempdir().unwrap();
        fs::write(temp.path().join("trace.jsonl"), "{\"event\":1}\n").unwrap();
        let probe = FileArtifactSourceProbe::new(temp.path());

        let mut available = input("trace:1", Some("trace.jsonl".to_string()));
        let mut missing = input("trace:2", Some("missing.jsonl".to_string()));
        let mut redacted = input("trace:3", Some("trace.jsonl".to_string()));
        redacted.redaction_ref = Some("redaction:1".to_string());

        let refs = normalize_source_refs(&[available.clone()], &probe);
        assert_eq!(
            summarize_source_refs(refs).status,
            SkillSourceStatus::Available
        );

        let refs = normalize_source_refs(&[missing.clone()], &probe);
        assert_eq!(
            summarize_source_refs(refs).status,
            SkillSourceStatus::Missing
        );

        let refs = normalize_source_refs(&[redacted.clone()], &probe);
        assert_eq!(
            summarize_source_refs(refs).status,
            SkillSourceStatus::Redacted
        );

        available.source_ref = "trace:available".to_string();
        missing.source_ref = "trace:missing".to_string();
        let refs = normalize_source_refs(&[available, missing, redacted], &probe);
        let summary = summarize_source_refs(refs);
        assert_eq!(summary.status, SkillSourceStatus::Mixed);
        assert_eq!(summary.available_count, 1);
        assert_eq!(summary.missing_count, 1);
        assert_eq!(summary.redacted_count, 1);
    }

    #[test]
    fn missing_source_does_not_remove_refs() {
        let temp = tempfile::tempdir().unwrap();
        let probe = FileArtifactSourceProbe::new(temp.path());
        let refs = normalize_source_refs(
            &[input("trace:gone", Some("gone.jsonl".to_string()))],
            &probe,
        );
        let summary = summarize_source_refs(refs);

        assert_eq!(summary.total_count, 1);
        assert_eq!(summary.refs[0].source_ref, "trace:gone");
        assert_eq!(summary.status, SkillSourceStatus::Missing);
    }
}
