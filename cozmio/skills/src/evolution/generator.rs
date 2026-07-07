use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use super::source_refs::SkillSourceRefInput;
use super::types::SkillSourceRef;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillEvidencePacket {
    pub packet_id: String,
    pub title: String,
    pub summary_markdown: String,
    pub source_refs: Vec<SkillSourceRefInput>,
    pub artifact_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillGeneratorConstraints {
    pub target_slug: String,
    pub required_headings: Vec<String>,
    pub max_markdown_bytes: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillGeneratorInput {
    pub evidence_packet: SkillEvidencePacket,
    pub constraints: SkillGeneratorConstraints,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillGeneratorOutput {
    pub proposed_markdown: Option<String>,
    pub source_refs: Vec<SkillSourceRef>,
    pub generator_label: String,
    pub abstain_reason: Option<String>,
}

impl SkillGeneratorOutput {
    pub fn abstain(generator_label: impl Into<String>, reason: impl Into<String>) -> Self {
        Self {
            proposed_markdown: None,
            source_refs: Vec::new(),
            generator_label: generator_label.into(),
            abstain_reason: Some(reason.into()),
        }
    }
}

#[async_trait]
pub trait SkillGeneratorAdapter: Send + Sync {
    fn label(&self) -> &str;
    async fn generate_skill(
        &self,
        input: &SkillGeneratorInput,
    ) -> Result<SkillGeneratorOutput, String>;
}

#[derive(Debug, Clone)]
pub struct FixtureSkillGeneratorAdapter {
    label: String,
}

impl Default for FixtureSkillGeneratorAdapter {
    fn default() -> Self {
        Self {
            label: "fixture_skill_generator".to_string(),
        }
    }
}

#[async_trait]
impl SkillGeneratorAdapter for FixtureSkillGeneratorAdapter {
    fn label(&self) -> &str {
        &self.label
    }

    async fn generate_skill(
        &self,
        input: &SkillGeneratorInput,
    ) -> Result<SkillGeneratorOutput, String> {
        if input.evidence_packet.summary_markdown.trim().is_empty()
            || input.evidence_packet.source_refs.is_empty()
        {
            return Ok(SkillGeneratorOutput::abstain(
                self.label(),
                "insufficient evidence packet",
            ));
        }

        let headings = if input.constraints.required_headings.is_empty() {
            vec![
                "Trigger".to_string(),
                "Procedure".to_string(),
                "Evidence".to_string(),
                "Verification".to_string(),
            ]
        } else {
            input.constraints.required_headings.clone()
        };
        let mut markdown = format!(
            "# {}\n\nSource packet: `{}`.\n",
            input.evidence_packet.title.trim(),
            input.evidence_packet.packet_id
        );
        for heading in headings {
            markdown.push_str(&format!(
                "\n## {heading}\n\n{}.\n",
                input.evidence_packet.summary_markdown.trim()
            ));
        }
        if markdown.len() > input.constraints.max_markdown_bytes {
            return Ok(SkillGeneratorOutput::abstain(
                self.label(),
                "generated markdown exceeded byte limit",
            ));
        }

        let source_refs = input
            .evidence_packet
            .source_refs
            .iter()
            .map(|source_ref| SkillSourceRef {
                source_ref: source_ref.source_ref.clone(),
                source_kind: source_ref.source_kind.as_str().to_string(),
                display_path: source_ref.display_path.clone(),
                timestamp_range: source_ref.timestamp_range.clone(),
                content_hash: source_ref.content_hash.clone(),
                status: super::types::SkillSourceStatus::Available,
                redaction_ref: source_ref.redaction_ref.clone(),
            })
            .collect();

        Ok(SkillGeneratorOutput {
            proposed_markdown: Some(markdown),
            source_refs,
            generator_label: self.label().to_string(),
            abstain_reason: None,
        })
    }
}

pub struct ExistingSkillReviewGeneratorAdapter<G> {
    generator: G,
}

impl<G> ExistingSkillReviewGeneratorAdapter<G> {
    pub fn new(generator: G) -> Self {
        Self { generator }
    }
}

#[async_trait]
impl<G> SkillGeneratorAdapter for ExistingSkillReviewGeneratorAdapter<G>
where
    G: crate::review::generator::ReviewDraftGenerator + Send + Sync,
{
    fn label(&self) -> &str {
        self.generator.generator_label()
    }

    async fn generate_skill(
        &self,
        input: &SkillGeneratorInput,
    ) -> Result<SkillGeneratorOutput, String> {
        if input.evidence_packet.source_refs.is_empty() {
            return Ok(SkillGeneratorOutput::abstain(
                self.label(),
                "source refs are required",
            ));
        }
        let prompt = build_review_generator_prompt(input)?;
        let model_json = self.generator.generate_json(&prompt).await?;
        let fields = crate::review::generator::parse_model_fields(&model_json)?;
        let markdown = review_fields_to_skill_markdown(&fields);

        Ok(SkillGeneratorOutput {
            proposed_markdown: Some(markdown),
            source_refs: input
                .evidence_packet
                .source_refs
                .iter()
                .map(|source_ref| SkillSourceRef {
                    source_ref: source_ref.source_ref.clone(),
                    source_kind: source_ref.source_kind.as_str().to_string(),
                    display_path: source_ref.display_path.clone(),
                    timestamp_range: source_ref.timestamp_range.clone(),
                    content_hash: source_ref.content_hash.clone(),
                    status: super::types::SkillSourceStatus::Available,
                    redaction_ref: source_ref.redaction_ref.clone(),
                })
                .collect(),
            generator_label: self.label().to_string(),
            abstain_reason: None,
        })
    }
}

fn build_review_generator_prompt(input: &SkillGeneratorInput) -> Result<String, String> {
    serde_json::to_string_pretty(input)
        .map(|packet| {
            format!(
                "Create proposed SKILL.md content from this evidence packet. Return the existing review-draft JSON shape only; do not write files.\n\n{packet}"
            )
        })
        .map_err(|err| format!("serialize generator input: {err}"))
}

fn review_fields_to_skill_markdown(
    fields: &crate::review::types::ReviewDraftModelFields,
) -> String {
    fn list(values: &[String]) -> String {
        values
            .iter()
            .filter(|value| !value.trim().is_empty())
            .map(|value| format!("- {}", value.trim()))
            .collect::<Vec<_>>()
            .join("\n")
    }

    format!(
        "# {}\n\n## Trigger\n\n{}\n\n## Non-Triggers\n\n{}\n\n## Procedure\n\n{}\n\n## Evidence\n\n{}\n\n## Verification\n\n{}\n",
        fields.title.trim(),
        list(&fields.trigger_conditions),
        list(&fields.non_triggers),
        list(&fields.procedure),
        list(&fields.required_evidence),
        list(&fields.verification),
    )
}

#[cfg(test)]
mod tests {
    use super::super::source_refs::SkillSourceKind;
    use super::*;

    fn generator_input() -> SkillGeneratorInput {
        SkillGeneratorInput {
            evidence_packet: SkillEvidencePacket {
                packet_id: "packet-1".to_string(),
                title: "Compile Check".to_string(),
                summary_markdown: "Run the focused compiler check before handoff".to_string(),
                source_refs: vec![SkillSourceRefInput {
                    source_ref: "trace:run-1".to_string(),
                    source_kind: SkillSourceKind::Trace,
                    display_path: Some("traces/run-1.jsonl".to_string()),
                    timestamp_range: None,
                    content_hash: Some("sha256:abc".to_string()),
                    redaction_ref: None,
                }],
                artifact_refs: vec!["artifact:report".to_string()],
            },
            constraints: SkillGeneratorConstraints {
                target_slug: "compile-check".to_string(),
                required_headings: vec!["Trigger".to_string(), "Procedure".to_string()],
                max_markdown_bytes: 4096,
            },
        }
    }

    #[tokio::test]
    async fn fixture_generator_creates_deterministic_skill_content() {
        let adapter = FixtureSkillGeneratorAdapter::default();
        let output = adapter.generate_skill(&generator_input()).await.unwrap();
        let markdown = output.proposed_markdown.unwrap();

        assert!(markdown.contains("# Compile Check"));
        assert!(markdown.contains("## Trigger"));
        assert!(markdown.contains("## Procedure"));
        assert_eq!(output.source_refs.len(), 1);
        assert!(output.abstain_reason.is_none());
    }

    #[tokio::test]
    async fn fixture_generator_abstains_without_source_refs() {
        let adapter = FixtureSkillGeneratorAdapter::default();
        let mut input = generator_input();
        input.evidence_packet.source_refs.clear();

        let output = adapter.generate_skill(&input).await.unwrap();

        assert!(output.proposed_markdown.is_none());
        assert_eq!(
            output.abstain_reason,
            Some("insufficient evidence packet".to_string())
        );
    }
}
