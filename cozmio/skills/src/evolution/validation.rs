use std::collections::BTreeSet;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::generator::{SkillGeneratorAdapter, SkillGeneratorInput, SkillGeneratorOutput};
use super::index::{CompactSkillIndex, SkillIndex};
use super::ledger::SkillUsageLedger;
use super::source_refs::aggregate_source_status;
use super::store::{SkillStore, SkillWriteRequest};
use super::types::{
    SkillMechanicalDetails, SkillSourceRef, SkillSourceStatus, SkillUsageEvent, SkillUsageEventKind,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillValidationConfig {
    pub required_headings: Vec<String>,
    pub allowed_source_refs: Vec<String>,
    pub max_markdown_bytes: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillValidationReport {
    pub valid: bool,
    pub errors: Vec<String>,
    pub source_status: SkillSourceStatus,
    pub source_refs: Vec<SkillSourceRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectCreateResult {
    pub slug: String,
    pub skill_path: Option<PathBuf>,
    pub metadata_path: Option<PathBuf>,
    pub index: Option<CompactSkillIndex>,
    pub validation: SkillValidationReport,
    pub ledger_event_id: Option<String>,
    pub generator_label: String,
    pub abstain_reason: Option<String>,
}

pub fn validate_generated_skill(
    output: &SkillGeneratorOutput,
    config: &SkillValidationConfig,
) -> SkillValidationReport {
    let mut errors = Vec::new();
    let Some(markdown) = output.proposed_markdown.as_deref() else {
        errors.push("generator abstained or returned no markdown".to_string());
        return SkillValidationReport {
            valid: false,
            errors,
            source_status: aggregate_source_status(&output.source_refs),
            source_refs: output.source_refs.clone(),
        };
    };

    if markdown.trim().is_empty() {
        errors.push("skill markdown must not be empty".to_string());
    }
    if markdown.len() > config.max_markdown_bytes {
        errors.push(format!(
            "skill markdown exceeds {} bytes",
            config.max_markdown_bytes
        ));
    }
    for heading in &config.required_headings {
        let marker = format!("## {heading}");
        if !markdown.lines().any(|line| line.trim() == marker) {
            errors.push(format!("required heading missing: {heading}"));
        }
    }
    for forbidden in super::schemas::FORBIDDEN_SCHEMA_KEYS {
        let metadata_marker = format!("{forbidden}:");
        if markdown.contains(&metadata_marker) {
            errors.push(format!("forbidden metadata key present: {forbidden}"));
        }
    }

    let allowed = config
        .allowed_source_refs
        .iter()
        .cloned()
        .collect::<BTreeSet<_>>();
    for source_ref in &output.source_refs {
        if !allowed.is_empty() && !allowed.contains(&source_ref.source_ref) {
            errors.push(format!(
                "generator returned source ref not present in input packet: {}",
                source_ref.source_ref
            ));
        }
    }
    if output.source_refs.is_empty() {
        errors.push("at least one source ref is required".to_string());
    }

    SkillValidationReport {
        valid: errors.is_empty(),
        errors,
        source_status: aggregate_source_status(&output.source_refs),
        source_refs: output.source_refs.clone(),
    }
}

pub async fn direct_create_skill(
    data_dir: impl Into<PathBuf>,
    input: SkillGeneratorInput,
    generator: &dyn SkillGeneratorAdapter,
) -> Result<DirectCreateResult, String> {
    let data_dir = data_dir.into();
    let output = generator.generate_skill(&input).await?;
    let validation_config = SkillValidationConfig {
        required_headings: input.constraints.required_headings.clone(),
        allowed_source_refs: input
            .evidence_packet
            .source_refs
            .iter()
            .map(|source_ref| source_ref.source_ref.clone())
            .collect(),
        max_markdown_bytes: input.constraints.max_markdown_bytes,
    };
    let validation = validate_generated_skill(&output, &validation_config);
    if !validation.valid {
        return Ok(DirectCreateResult {
            slug: input.constraints.target_slug,
            skill_path: None,
            metadata_path: None,
            index: None,
            validation,
            ledger_event_id: None,
            generator_label: output.generator_label,
            abstain_reason: output.abstain_reason,
        });
    }

    let markdown = output
        .proposed_markdown
        .clone()
        .ok_or_else(|| "validated output was missing markdown".to_string())?;
    let store = SkillStore::new(&data_dir);
    let stored = store
        .write_skill(SkillWriteRequest {
            slug: input.constraints.target_slug.clone(),
            body: markdown,
            source_refs: output.source_refs.clone(),
        })
        .map_err(|err| err.to_string())?;

    let index = SkillIndex::new(&data_dir)
        .write_compact_index()
        .map_err(|err| err.to_string())?;
    let ledger = SkillUsageLedger::new(store.runtime_root().join("usage.jsonl"));
    let mut event = SkillUsageEvent::new(&stored.slug, SkillUsageEventKind::Matched);
    event.note = Some("skill_evolution_sidecar".to_string());
    event.source_refs = input
        .evidence_packet
        .artifact_refs
        .iter()
        .map(|artifact_ref| super::ledger::string_source_ref("artifact", artifact_ref.clone()))
        .collect();
    event.mechanical_details = SkillMechanicalDetails {
        artifact_refs: input.evidence_packet.artifact_refs,
        ..SkillMechanicalDetails::default()
    };
    let ledger_event_id = event.event_id.clone();
    ledger.append(&event)?;

    Ok(DirectCreateResult {
        slug: stored.slug,
        skill_path: Some(stored.skill_path),
        metadata_path: Some(stored.metadata_path),
        index: Some(index),
        validation,
        ledger_event_id: Some(ledger_event_id),
        generator_label: output.generator_label,
        abstain_reason: None,
    })
}

fn status_name(status: SkillSourceStatus) -> &'static str {
    match status {
        SkillSourceStatus::Available => "available",
        SkillSourceStatus::Missing => "missing",
        SkillSourceStatus::Redacted => "redacted",
        SkillSourceStatus::Mixed => "mixed",
    }
}

#[cfg(test)]
mod tests {
    use super::super::generator::{
        FixtureSkillGeneratorAdapter, SkillEvidencePacket, SkillGeneratorConstraints,
        SkillGeneratorInput,
    };
    use super::super::source_refs::{SkillSourceKind, SkillSourceRefInput};
    use super::*;

    fn input() -> SkillGeneratorInput {
        SkillGeneratorInput {
            evidence_packet: SkillEvidencePacket {
                packet_id: "packet-1".to_string(),
                title: "Compile Check".to_string(),
                summary_markdown: "Run cargo check and preserve the output ref".to_string(),
                source_refs: vec![SkillSourceRefInput {
                    source_ref: "trace:run-1".to_string(),
                    source_kind: SkillSourceKind::Trace,
                    display_path: None,
                    timestamp_range: None,
                    content_hash: None,
                    redaction_ref: None,
                }],
                artifact_refs: vec!["artifact:check".to_string()],
            },
            constraints: SkillGeneratorConstraints {
                target_slug: "compile-check".to_string(),
                required_headings: vec!["Trigger".to_string(), "Procedure".to_string()],
                max_markdown_bytes: 4096,
            },
        }
    }

    #[tokio::test]
    async fn valid_fixture_creates_file_metadata_index_and_ledger() {
        let temp = tempfile::tempdir().unwrap();
        let result = direct_create_skill(
            temp.path(),
            input(),
            &FixtureSkillGeneratorAdapter::default(),
        )
        .await
        .unwrap();

        assert!(result.validation.valid);
        assert!(result.skill_path.unwrap().exists());
        assert!(result.metadata_path.unwrap().exists());
        assert!(result
            .index
            .unwrap()
            .entries
            .iter()
            .any(|entry| entry.skill_id.as_str() == "compile-check"));
        assert!(result.ledger_event_id.is_some());
    }

    #[tokio::test]
    async fn invalid_fixture_writes_no_active_skill() {
        let temp = tempfile::tempdir().unwrap();
        let mut input = input();
        input.evidence_packet.source_refs.clear();
        let result =
            direct_create_skill(temp.path(), input, &FixtureSkillGeneratorAdapter::default())
                .await
                .unwrap();

        assert!(!result.validation.valid);
        assert!(result.skill_path.is_none());
        assert!(!temp
            .path()
            .join("memory")
            .join("skills")
            .join("compile-check")
            .join("SKILL.md")
            .exists());
    }

    #[test]
    fn source_ref_mismatch_is_rejected() {
        let output = SkillGeneratorOutput {
            proposed_markdown: Some("# A\n\n## Trigger\n\nx\n\n## Procedure\n\ny\n".to_string()),
            source_refs: vec![SkillSourceRef {
                source_ref: "trace:invented".to_string(),
                source_kind: "trace".to_string(),
                display_path: None,
                timestamp_range: None,
                content_hash: None,
                status: SkillSourceStatus::Available,
                redaction_ref: None,
            }],
            generator_label: "fixture".to_string(),
            abstain_reason: None,
        };

        let report = validate_generated_skill(
            &output,
            &SkillValidationConfig {
                required_headings: vec!["Trigger".to_string(), "Procedure".to_string()],
                allowed_source_refs: vec!["trace:real".to_string()],
                max_markdown_bytes: 1024,
            },
        );

        assert!(!report.valid);
        assert!(report.errors.iter().any(|err| err.contains("not present")));
    }
}
