use cozmio_memory::Database;
use std::io::Read;
use std::process::Command;

use crate::config::Config;

use super::types::*;

// ---------------------------------------------------------------------------
// Backend adapter
// ---------------------------------------------------------------------------

/// Call the distillation backend with the given material.
///
/// Reads `distill_command` from config. If empty or missing, returns an error.
/// Sends material as JSON to stdin, reads JSON from stdout, validates the
/// response, and returns a DistillationResult.
pub fn call_distillation_backend(
    material: &DistillationMaterial,
    config: &Config,
) -> Result<DistillationResult, String> {
    // Check if backend command is configured
    let command = config.distill_command.trim();
    if command.is_empty() {
        return Ok(DistillationResult::Error {
            message: "distill_command not configured".to_string(),
        });
    }

    // Serialize material to JSON
    let input_json = serde_json::to_string(material)
        .map_err(|e| format!("Failed to serialize distillation material: {}", e))?;

    // Spawn the backend process
    let mut child = Command::new("sh")
        .args(["-c", command])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to spawn distillation backend: {}", e))?;

    // Write input to stdin
    if let Some(mut stdin) = child.stdin.take() {
        std::io::Write::write_all(&mut stdin, input_json.as_bytes())
            .map_err(|e| format!("Failed to write to distillation backend stdin: {}", e))?;
    }

    // Read stdout
    let mut output = child
        .stdout
        .take()
        .ok_or_else(|| "Failed to capture distillation backend stdout".to_string())?;

    // Wait for process to complete and collect output
    let mut output_bytes = Vec::new();
    output
        .read_to_end(&mut output_bytes)
        .map_err(|e| format!("Failed to read distillation backend output: {}", e))?;

    let status = child
        .wait()
        .map_err(|e| format!("Failed to wait for distillation backend: {}", e))?;

    if !status.success() {
        // Try to read stderr for error details
        let stderr = child
            .stderr
            .take()
            .map(|mut s| {
                let mut v = Vec::new();
                let _ = s.read_to_end(&mut v);
                v
            })
            .unwrap_or_default();

        let stderr_str = String::from_utf8_lossy(&stderr);
        return Ok(DistillationResult::Error {
            message: format!(
                "Distillation backend exited with status {}: {}",
                status,
                stderr_str.trim()
            ),
        });
    }

    // Parse JSON output
    let raw: RawBackendResponse = match serde_json::from_slice(&output_bytes) {
        Ok(r) => r,
        Err(e) => {
            return Ok(DistillationResult::Error {
                message: format!(
                    "Failed to parse distillation backend JSON: {}\nRaw output: {}",
                    e,
                    String::from_utf8_lossy(&output_bytes)
                ),
            });
        }
    };

    // Validate and convert to DistillationResult
    validate_and_convert_response(raw, material)
}

/// Validate the raw backend response and convert to DistillationResult
fn validate_and_convert_response(
    raw: RawBackendResponse,
    material: &DistillationMaterial,
) -> Result<DistillationResult, String> {
    // Check for abstain first
    if let Some(reason) = &raw.abstain_reason {
        if !reason.is_empty() {
            return Ok(DistillationResult::Abstained {
                reason: reason.clone(),
            });
        }
    }

    // Validate required fields for artifact creation
    let memory_kind = match raw.memory_kind {
        Some(k) => k,
        None => {
            return Ok(DistillationResult::Error {
                message: "Backend response missing required field: memory_kind".to_string(),
            });
        }
    };

    // memory_text must be non-empty to create a candidate
    let memory_text = raw.memory_text.unwrap_or_default();
    if memory_text.trim().is_empty() {
        return Ok(DistillationResult::Error {
            message: "Backend response has empty memory_text, cannot create candidate".to_string(),
        });
    }

    // source_event_ids must be a subset of input event ids
    let source_event_ids = raw.source_event_ids.unwrap_or_default();
    let input_event_ids: std::collections::HashSet<&String> =
        material.events.iter().map(|e| &e.event_id).collect();

    for id in &source_event_ids {
        if !input_event_ids.contains(id) {
            return Ok(DistillationResult::Error {
                message: format!("Backend response references unknown event_id: {}", id),
            });
        }
    }

    // Build the artifact
    let artifact = DistillationArtifact {
        memory_text,
        memory_kind,
        source_event_ids,
        source_quotes: raw.source_quotes.unwrap_or_default(),
        producer_notes: raw.producer_notes,
        abstain_reason: None,
        embed: raw.embed.unwrap_or(true),
    };

    Ok(DistillationResult::Artifact(artifact))
}

// ---------------------------------------------------------------------------
// Memory database path helper
// ---------------------------------------------------------------------------

pub(super) fn memory_db_path() -> std::path::PathBuf {
    Database::memory_dir().join("cozmio.db")
}

pub(super) fn open_memory_db_for_test(test_id: &str) -> Result<Database, String> {
    // Use a unique temp path for each test to avoid conflicts
    let temp_db_path = std::env::temp_dir()
        .join("cozmio_distill_trace_test_db")
        .join(test_id)
        .join("cozmio.db");
    std::fs::create_dir_all(&temp_db_path.parent().unwrap()).map_err(|e| e.to_string())?;
    let db = Database::new(&temp_db_path).map_err(|e| e.to_string())?;
    cozmio_memory::schema::run_migrations(&db).map_err(|e| e.to_string())?;
    Ok(db)
}

pub(super) fn open_memory_db() -> Result<Database, String> {
    let db = Database::new(&memory_db_path()).map_err(|e| e.to_string())?;
    cozmio_memory::schema::run_migrations(&db).map_err(|e| e.to_string())?;
    Ok(db)
}
