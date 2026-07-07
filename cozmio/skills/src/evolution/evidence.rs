use serde::{Deserialize, Serialize};

use super::generator::SkillEvidencePacket;
use super::source_refs::{SkillSourceKind, SkillSourceRefInput};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceSlice {
    pub ref_id: String,
    pub source_kind: SkillSourceKind,
    pub display_path: Option<String>,
    pub timestamp_range: Option<String>,
    pub content_hash: Option<String>,
    pub excerpt_markdown: String,
    pub artifact_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidencePacketRequest {
    pub packet_id: String,
    pub title: String,
    pub slices: Vec<EvidenceSlice>,
}

pub trait EvidenceSourceAdapter {
    fn collect_packet(
        &self,
        request: &EvidencePacketRequest,
    ) -> Result<SkillEvidencePacket, String>;
}

#[derive(Debug, Clone, Default)]
pub struct FixtureEvidenceSourceAdapter;

impl EvidenceSourceAdapter for FixtureEvidenceSourceAdapter {
    fn collect_packet(
        &self,
        request: &EvidencePacketRequest,
    ) -> Result<SkillEvidencePacket, String> {
        build_packet_from_slices(request)
    }
}

pub fn build_packet_from_slices(
    request: &EvidencePacketRequest,
) -> Result<SkillEvidencePacket, String> {
    if request.packet_id.trim().is_empty() {
        return Err("packet id is required".to_string());
    }
    if request.title.trim().is_empty() {
        return Err("packet title is required".to_string());
    }
    if request.slices.is_empty() {
        return Err("at least one evidence slice is required".to_string());
    }

    let mut source_refs = Vec::new();
    let mut artifact_refs = Vec::new();
    let mut summary = Vec::new();
    for slice in &request.slices {
        if slice.ref_id.trim().is_empty() {
            return Err("evidence slice ref id is required".to_string());
        }
        source_refs.push(SkillSourceRefInput {
            source_ref: slice.ref_id.clone(),
            source_kind: slice.source_kind.clone(),
            display_path: slice.display_path.clone(),
            timestamp_range: slice.timestamp_range.clone(),
            content_hash: slice.content_hash.clone(),
            redaction_ref: None,
        });
        artifact_refs.extend(slice.artifact_refs.clone());
        if !slice.excerpt_markdown.trim().is_empty() {
            summary.push(format!(
                "### {}\n\n{}",
                slice.ref_id.trim(),
                slice.excerpt_markdown.trim()
            ));
        }
    }

    if summary.is_empty() {
        return Err("evidence packet summary must not be empty".to_string());
    }
    artifact_refs.sort();
    artifact_refs.dedup();

    Ok(SkillEvidencePacket {
        packet_id: request.packet_id.trim().to_string(),
        title: request.title.trim().to_string(),
        summary_markdown: summary.join("\n\n"),
        source_refs,
        artifact_refs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_adapter_builds_packet_without_semantic_labels() {
        let adapter = FixtureEvidenceSourceAdapter;
        let packet = adapter
            .collect_packet(&EvidencePacketRequest {
                packet_id: "packet-1".to_string(),
                title: "Build Failure Recovery".to_string(),
                slices: vec![EvidenceSlice {
                    ref_id: "trace:run-1#turn-3".to_string(),
                    source_kind: SkillSourceKind::Trace,
                    display_path: Some("traces/run-1.jsonl".to_string()),
                    timestamp_range: None,
                    content_hash: Some("sha256:abc".to_string()),
                    excerpt_markdown: "The run recovered after a focused compiler check."
                        .to_string(),
                    artifact_refs: vec!["artifact:compiler-output".to_string()],
                }],
            })
            .unwrap();

        let encoded = serde_json::to_string(&packet).unwrap();
        assert!(encoded.contains("trace:run-1#turn-3"));
        assert!(!encoded.contains("hidden_semantic_marker"));
    }

    #[test]
    fn empty_slices_are_rejected() {
        let err = build_packet_from_slices(&EvidencePacketRequest {
            packet_id: "packet-1".to_string(),
            title: "No Evidence".to_string(),
            slices: Vec::new(),
        })
        .unwrap_err();

        assert!(err.contains("at least one"));
    }
}
