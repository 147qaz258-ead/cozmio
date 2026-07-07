//! World digestion pipeline — packet buffer to Gold chunk.
//!
//! When a packet buffer reaches 3000 estimated tokens, triggers
//! model-written compression into a Gold chunk with provenance footer.
//!
//! Anchor: `docs/superpowers/plans/2026-06-01-stage1-11-world-digestion-pipeline-plan.md` RP-5
//!
//! DEPRECATED (RP-4): This digestion module is deprecated.
//! Silver-layer packet buffering is being replaced by direct Bronze reads.
//! Gold chunk writes remain via gold_writer.rs; digestion.rs will be removed.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::budget::{
    estimate_tokens, GOLD_CHUNK_HARD_REJECT_TOKENS, GOLD_CHUNK_TARGET_TOKENS, PACKET_TRIGGER_TOKENS,
};
use super::gold_writer::{validate_gold_output, GoldWriteInput, GoldWriteKind, GoldWriteOutput};

/// Digestion run record.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DigestionRunRecord {
    pub run_id: String,
    pub run_at: String,
    pub trigger_reason: String,
    pub source_kind: String,
    pub buffer_tokens_before: u32,
    pub chunk_id: Option<String>,
    pub chunk_tokens: Option<u32>,
    pub branch_updated: Option<String>,
    pub branch_tokens: Option<u32>,
    pub spine_refreshed: bool,
    pub spine_tokens: Option<u32>,
    pub vector_rows_added: usize,
    pub no_write_reason: Option<String>,
    pub error: Option<String>,
}

/// Result of a digestion cycle.
#[derive(Debug, Clone)]
pub struct DigestionResult {
    pub chunk_written: bool,
    pub branch_updated: bool,
    pub spine_refreshed: bool,
    pub run_record: DigestionRunRecord,
}

/// Check if a buffer has reached the digestion trigger threshold.
pub fn buffer_needs_digestion(buffer_content: &str) -> bool {
    estimate_tokens(buffer_content) >= PACKET_TRIGGER_TOKENS
}

/// Build the GoldWriteInput for packet-to-chunk compression.
pub fn build_chunk_input(
    buffer_content: &str,
    _source_kind: &str,
    source_refs: Vec<String>,
) -> GoldWriteInput {
    GoldWriteInput {
        kind: GoldWriteKind::PacketToChunk,
        previous_summary: None,
        evidence_markdown: buffer_content.to_string(),
        source_refs,
        target_tokens: GOLD_CHUNK_TARGET_TOKENS,
        hard_reject_tokens: GOLD_CHUNK_HARD_REJECT_TOKENS,
    }
}

/// Write a Gold chunk with provenance footer.
///
/// The footer is mechanical provenance, not model-written.
pub fn write_chunk_with_footer(
    chunk_dir: &Path,
    chunk_id: &str,
    body: &str,
    source_paths: &[String],
    packet_ids: &[String],
) -> Result<(), String> {
    let footer = format!(
        "\n---\nsources:\n{}\npackets:\n{}\ngenerated_at: {}\n---\n",
        source_paths
            .iter()
            .map(|p| format!("- {p}"))
            .collect::<Vec<_>>()
            .join("\n"),
        packet_ids
            .iter()
            .map(|p| format!("- {p}"))
            .collect::<Vec<_>>()
            .join("\n"),
        chrono::Utc::now().to_rfc3339(),
    );

    let full_content = format!("{body}{footer}");
    super::chunk::write_chunk(chunk_dir, chunk_id, &full_content)
}

/// Archive consumed buffer text under the digestion run directory.
pub fn archive_buffer(
    runs_dir: &Path,
    run_id: &str,
    date_str: &str,
    _source_kind: &str,
    buffer_content: &str,
) -> Result<(), String> {
    let archive_dir = runs_dir.join(date_str);
    std::fs::create_dir_all(&archive_dir).map_err(|e| format!("create archive dir failed: {e}"))?;

    let archive_path = archive_dir.join(format!("{run_id}.buffer.md"));
    std::fs::write(&archive_path, buffer_content)
        .map_err(|e| format!("write archive failed: {e}"))?;

    Ok(())
}

/// Write a digestion run record.
pub fn write_run_record(
    runs_dir: &Path,
    date_str: &str,
    record: &DigestionRunRecord,
) -> Result<(), String> {
    let run_dir = runs_dir.join(date_str);
    std::fs::create_dir_all(&run_dir).map_err(|e| format!("create run dir failed: {e}"))?;

    let run_path = run_dir.join(format!("{}.json", record.run_id));
    let json = serde_json::to_string_pretty(record)
        .map_err(|e| format!("serialize run record failed: {e}"))?;
    let tmp_path = run_path.with_extension("json.tmp");
    std::fs::write(&tmp_path, &json).map_err(|e| format!("write run record tmp failed: {e}"))?;
    std::fs::rename(&tmp_path, &run_path).map_err(|e| format!("rename run record failed: {e}"))?;

    Ok(())
}

/// Validate and write a model-produced chunk body.
///
/// Returns Ok(GoldWriteOutput) if valid, Err if rejected.
pub fn validate_chunk_output(
    body: &str,
    source_refs: &[String],
) -> Result<GoldWriteOutput, String> {
    validate_gold_output(
        body,
        GoldWriteKind::PacketToChunk,
        GOLD_CHUNK_HARD_REJECT_TOKENS,
        source_refs,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buffer_needs_digestion_at_threshold() {
        // 3000 tokens * 3.5 chars/token = 10500 chars
        let content = "x".repeat(10_500);
        assert!(buffer_needs_digestion(&content));
    }

    #[test]
    fn buffer_no_digestion_below_threshold() {
        let content = "small content";
        assert!(!buffer_needs_digestion(content));
    }

    #[test]
    fn build_chunk_input_has_correct_kind() {
        let input = build_chunk_input("evidence", "world-session", vec![]);
        assert_eq!(input.kind, GoldWriteKind::PacketToChunk);
        assert_eq!(input.target_tokens, GOLD_CHUNK_TARGET_TOKENS);
    }

    #[test]
    fn write_chunk_with_footer_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let chunk_dir = dir.path().join("chunks");
        write_chunk_with_footer(
            &chunk_dir,
            "test-chunk",
            "# Summary\nContent here.\n",
            &["test.md".to_string()],
            &["packet-001".to_string()],
        )
        .unwrap();

        let content = super::super::chunk::read_chunk(&chunk_dir, "test-chunk").unwrap();
        assert!(content.contains("# Summary"));
        assert!(content.contains("sources:"));
        assert!(content.contains("test.md"));
        assert!(content.contains("packet-001"));
        assert!(content.contains("generated_at:"));
    }

    #[test]
    fn archive_buffer_creates_file() {
        let dir = tempfile::tempdir().unwrap();
        archive_buffer(
            dir.path(),
            "run-001",
            "2026-06-01",
            "world-session",
            "buffer content",
        )
        .unwrap();

        let archive_path = dir.path().join("2026-06-01").join("run-001.buffer.md");
        assert!(archive_path.exists());
        let content = std::fs::read_to_string(archive_path).unwrap();
        assert_eq!(content, "buffer content");
    }

    #[test]
    fn write_run_record_creates_file() {
        let dir = tempfile::tempdir().unwrap();
        let record = DigestionRunRecord {
            run_id: "run-001".to_string(),
            run_at: "2026-06-01T00:00:00Z".to_string(),
            trigger_reason: "packet_buffer_over_3000_tokens".to_string(),
            source_kind: "world-session".to_string(),
            buffer_tokens_before: 3500,
            chunk_id: Some("chunk-001".to_string()),
            chunk_tokens: Some(1100),
            branch_updated: None,
            branch_tokens: None,
            spine_refreshed: false,
            spine_tokens: None,
            vector_rows_added: 1,
            no_write_reason: None,
            error: None,
        };
        write_run_record(dir.path(), "2026-06-01", &record).unwrap();

        let run_path = dir.path().join("2026-06-01").join("run-001.json");
        assert!(run_path.exists());
    }

    #[test]
    fn validate_chunk_output_accepts_valid() {
        let body = "# Summary\nWorking on Rust.\n";
        let result = validate_chunk_output(body, &["[frame_id:ABC12345]".to_string()]);
        assert!(result.is_ok());
    }

    #[test]
    fn validate_chunk_output_rejects_empty() {
        let result = validate_chunk_output("", &[]);
        assert!(result.is_err());
    }

    #[test]
    fn validate_chunk_output_accepts_no_source_refs_in_body() {
        let body = "Some content without machine ids.";
        let result = validate_chunk_output(body, &["[frame_id:ABC12345]".to_string()]);
        assert!(result.is_ok());
    }
}
