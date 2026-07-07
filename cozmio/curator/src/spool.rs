//! Curator spool paths, state, and artifact management.
//!
//! Layout under <data_dir>/memory/curator_spool/:
//!   state.json
//!   status.json
//!   runs/<run_id>/

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use chrono::Local;
use serde::{Deserialize, Serialize};

use cozmio_memory::utils::paths::AppPaths;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

pub const CURATOR_SPOOL_MIN_BYTES: u64 = 16 * 1024;
pub const CURATOR_SPOOL_FIRST_RUN_MIN_BYTES: u64 = 4 * 1024;
pub const CURATOR_SPOOL_MAX_SLICE_BYTES: u64 = 48 * 1024;
pub const CURATOR_SPOOL_TICK_SECS: u64 = 60;
pub const CURATOR_INBOX_FIRST_RUN_MIN_BYTES: u64 = 1;
pub const CURATOR_INBOX_MIN_BYTES: u64 = 1;
pub const CURATOR_INBOX_MAX_SLICE_BYTES: u64 = 16 * 1024;

// ---------------------------------------------------------------------------
// Paths
// ---------------------------------------------------------------------------

pub type CuratorSpoolPaths = cozmio_memory::utils::paths::CuratorSpoolSubPaths;

/// Derive CuratorSpoolPaths from an existing AppPaths reference.
pub fn from_app_paths(paths: &AppPaths) -> CuratorSpoolPaths {
    paths.curator.spool.clone()
}

// ---------------------------------------------------------------------------
// Run artifact paths
// ---------------------------------------------------------------------------

pub type CuratorRunArtifactPaths = cozmio_memory::utils::paths::CuratorRunArtifactSubPaths;

// ---------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CuratorSpoolState {
    pub version: u32,
    pub sources: BTreeMap<String, CuratorSourceState>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CuratorSourceState {
    pub processed_until_byte: u64,
    pub last_seen_size: u64,
    pub last_seen_hash: String,
    pub last_handled_run_id: Option<String>,
    pub last_attempt_run_id: Option<String>,
    pub last_attempt_status: Option<String>,
    pub updated_at_ms: i64,
}

// ---------------------------------------------------------------------------
// Packet
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CuratorSpoolPacket {
    pub run_id: String,
    pub wakeup: String,
    pub source_display_path: String,
    pub source_slice_path: String,
    pub byte_start: u64,
    pub byte_end: u64,
    pub line_aligned: bool,
    pub memory_entrypoints: Vec<String>,
    pub supporting_entrypoints: Vec<String>,
}

// ---------------------------------------------------------------------------
// Candidate / Slice (for runtime use)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct CuratorSourceCandidate {
    pub source_id: String,
    pub display_path: String,
    pub physical_path: PathBuf,
    pub current_size: u64,
    pub processed_until_byte: u64,
    pub pending_bytes: u64,
    pub max_slice_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct CuratorSourceSlice {
    pub run_id: String,
    pub source_id: String,
    pub display_path: String,
    pub byte_start: u64,
    pub byte_end: u64,
    pub line_aligned: bool,
    pub body: String,
}

// ---------------------------------------------------------------------------
// Status
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CuratorSpoolStatus {
    pub updated_at_ms: i64,
    pub active_run_id: Option<String>,
    pub sources_scanned: usize,
    pub eligible_sources: usize,
    pub next_source: Option<String>,
    pub next_pending_bytes: u64,
    pub last_attempt_status: Option<String>,
    pub last_handled_run_id: Option<String>,
}

// ---------------------------------------------------------------------------
// Wakeup & Source Registry
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CuratorWakeup {
    Tick,
    AppStart,
    NightlyWindow,
    IdleWindow,
    ModelQueueAvailable,
    PreviousAttemptRetryDue,
    FeedbackSourceArrived,
}

#[derive(Debug, Clone)]
pub struct CuratorSourceRegistry {
    pub sources: Vec<CuratorSourceSpec>,
}

#[derive(Debug, Clone)]
pub struct CuratorSourceSpec {
    pub source_id: String,
    pub display_path: String,
    pub physical_path: PathBuf,
    pub enabled: bool,
    pub source_kind: String,
    pub min_bytes: u64,
    pub first_run_min_bytes: u64,
    pub max_slice_bytes: u64,
}

/// Build the source registry for a given wakeup event.
///
/// Registers mechanical source files that Curator can inspect.
pub fn build_source_registry(data_dir: &Path, _wakeup: CuratorWakeup) -> CuratorSourceRegistry {
    let today = Local::now().format("%Y-%m-%d").to_string();
    let app_paths = AppPaths::new(data_dir);
    let display_path = format!("state/world/days/{today}.md");
    let physical_path = app_paths
        .state
        .world
        .join("days")
        .join(format!("{today}.md"));

    let mut sources = Vec::new();
    if physical_path.exists() {
        sources.push(CuratorSourceSpec {
            source_id: display_path.clone(),
            display_path,
            physical_path,
            enabled: true,
            source_kind: "world_day".to_string(),
            min_bytes: CURATOR_SPOOL_MIN_BYTES,
            first_run_min_bytes: CURATOR_SPOOL_FIRST_RUN_MIN_BYTES,
            max_slice_bytes: CURATOR_SPOOL_MAX_SLICE_BYTES,
        });
    }

    for (display_path, physical_path) in crate::inbox::list_inbox_items(data_dir) {
        sources.push(CuratorSourceSpec {
            source_id: display_path.clone(),
            display_path,
            physical_path,
            enabled: true,
            source_kind: "memory_inbox".to_string(),
            min_bytes: CURATOR_INBOX_MIN_BYTES,
            first_run_min_bytes: CURATOR_INBOX_FIRST_RUN_MIN_BYTES,
            max_slice_bytes: CURATOR_INBOX_MAX_SLICE_BYTES,
        });
    }

    CuratorSourceRegistry { sources }
}

/// Scan the registry and return sources eligible for a curator run.
///
/// Eligibility rules:
///   pending_bytes = current_size - processed_until_byte
///   eligible when:
///     processed_until_byte == 0 && current_size >= first_run_min_bytes
///     OR pending_bytes >= min_bytes
pub fn scan_eligible_sources(
    state: &CuratorSpoolState,
    registry: &CuratorSourceRegistry,
) -> Result<Vec<CuratorSourceCandidate>, String> {
    let mut candidates = Vec::new();

    for spec in &registry.sources {
        if !spec.enabled {
            continue;
        }

        let current_size = match std::fs::metadata(&spec.physical_path) {
            Ok(m) => m.len(),
            Err(_) => 0,
        };

        let processed_until_byte = state
            .sources
            .get(&spec.source_id)
            .map(|s| s.processed_until_byte)
            .unwrap_or(0);

        let pending_bytes = current_size.saturating_sub(processed_until_byte);

        let eligible = if processed_until_byte == 0 {
            current_size >= spec.first_run_min_bytes
        } else {
            pending_bytes >= spec.min_bytes
        };

        if eligible {
            candidates.push(CuratorSourceCandidate {
                source_id: spec.source_id.clone(),
                display_path: spec.display_path.clone(),
                physical_path: spec.physical_path.clone(),
                current_size,
                processed_until_byte,
                pending_bytes,
                max_slice_bytes: spec.max_slice_bytes,
            });
        }
    }

    Ok(candidates)
}

// ---------------------------------------------------------------------------
// Slice creation
// ---------------------------------------------------------------------------

/// Create a line-aligned source slice from a candidate source file.
///
/// Line alignment rules:
/// - `byte_start = candidate.processed_until_byte`
/// - `byte_end = min(candidate.current_size, byte_start + max_slice_bytes)`
/// - If `byte_start` is not zero, move to the next newline in the file content.
/// - Move `byte_end` backward to the previous newline.
/// - If alignment would produce an empty slice, fall back to raw byte bounds
///   and set `line_aligned=false`.
/// - Read the file content from `candidate.physical_path` for the slice range.
/// - Return `CuratorSourceSlice` with `run_id` as a new ULID.
pub fn create_source_slice(
    candidate: &CuratorSourceCandidate,
    max_slice_bytes: u64,
) -> Result<CuratorSourceSlice, String> {
    let run_id = ulid::Ulid::new().to_string();

    let mut byte_start = candidate.processed_until_byte;
    let mut byte_end = std::cmp::min(candidate.current_size, byte_start + max_slice_bytes);

    // Read the full file content for line alignment.
    let full_content = std::fs::read_to_string(&candidate.physical_path).map_err(|e| {
        format!(
            "read source file {}: {e}",
            candidate.physical_path.display()
        )
    })?;

    let bytes = full_content.as_bytes();
    let mut line_aligned = true;

    // If byte_start is not zero, move to the next newline.
    if byte_start > 0 && (byte_start as usize) < bytes.len() {
        if let Some(offset) = memchr_offset(bytes, byte_start as usize, b'\n') {
            byte_start = (offset + 1) as u64; // skip past the newline
        } else {
            // No newline found after byte_start — cannot align.
            line_aligned = false;
        }
    }

    // Move byte_end backward to the previous newline.
    if byte_end > byte_start && (byte_end as usize) < bytes.len() {
        if let Some(offset) = memchr_offset_rev(bytes, byte_end as usize, b'\n') {
            byte_end = (offset + 1) as u64; // include the newline
        } else {
            line_aligned = false;
        }
    } else if byte_end > byte_start && (byte_end as usize) >= bytes.len() {
        // byte_end is at or past end-of-file — use the full content length.
        byte_end = bytes.len() as u64;
    }

    // If alignment produced an empty slice, fall back to raw bounds.
    if byte_start >= byte_end {
        byte_start = candidate.processed_until_byte;
        byte_end = std::cmp::min(candidate.current_size, byte_start + max_slice_bytes);
        line_aligned = false;
    }

    // Extract the slice body.
    let start_usize = byte_start as usize;
    let end_usize = std::cmp::min(byte_end as usize, bytes.len());
    let body = if start_usize < end_usize {
        String::from_utf8_lossy(&bytes[start_usize..end_usize]).to_string()
    } else {
        String::new()
    };

    Ok(CuratorSourceSlice {
        run_id,
        source_id: candidate.source_id.clone(),
        display_path: candidate.display_path.clone(),
        byte_start,
        byte_end,
        line_aligned,
        body,
    })
}

/// Find the first occurrence of `needle` in `haystack` at or after `start`.
/// Returns the index of the needle, or None.
fn memchr_offset(haystack: &[u8], start: usize, needle: u8) -> Option<usize> {
    for i in start..haystack.len() {
        if haystack[i] == needle {
            return Some(i);
        }
    }
    None
}

/// Find the last occurrence of `needle` in `haystack` at or before `start` (exclusive).
/// Returns the index of the needle, or None.
fn memchr_offset_rev(haystack: &[u8], start: usize, needle: u8) -> Option<usize> {
    for i in (0..start).rev() {
        if haystack[i] == needle {
            return Some(i);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Run artifacts
// ---------------------------------------------------------------------------

/// Build the prompt text for a curator run, filling in values from the packet.
pub fn build_prompt_text(packet: &CuratorSpoolPacket) -> String {
    let memory_entrypoints = render_bullets(&packet.memory_entrypoints);
    let supporting_entrypoints = render_bullets(&packet.supporting_entrypoints);
    format!(
        "You are Cozmio's memory curator.\n\n\
Input:\n\
- source slice path: {source_slice_path}\n\
- source display path: {source_display_path}\n\
- source byte range: {byte_start}..{byte_end}\n\
- memory entrypoints:\n\
{memory_entrypoints}\
- supporting entrypoints:\n\
{supporting_entrypoints}\n\
Use the available generic tools. Read the source slice and memory entrypoints. \
Write only when the source contains durable material. Abstain when it does not.",
        source_slice_path = packet.source_slice_path,
        source_display_path = packet.source_display_path,
        byte_start = packet.byte_start,
        byte_end = packet.byte_end,
        memory_entrypoints = memory_entrypoints,
        supporting_entrypoints = supporting_entrypoints,
    )
}

fn render_bullets(paths: &[String]) -> String {
    let mut out = String::new();
    for path in paths {
        out.push_str("  - ");
        out.push_str(path);
        out.push('\n');
    }
    out
}

pub fn formal_memory_entrypoints() -> Vec<String> {
    let mut paths = vec![format!(
        "memory/{}",
        cozmio_memory::model_memory_files::MEMORY_INDEX_FILE
    )];
    for file in cozmio_memory::model_memory_files::MODEL_MEMORY_FILES {
        paths.push(format!("memory/{}", file.rel_path));
    }
    paths
}

/// Write all run artifacts (packet.json, source_slice.md, prompt.md, result.json)
/// into the run directory. Returns the artifact paths.
pub fn write_run_artifacts(
    paths: &CuratorSpoolPaths,
    packet: &CuratorSpoolPacket,
    slice: &CuratorSourceSlice,
    prompt: &str,
) -> Result<CuratorRunArtifactPaths, String> {
    let run_dir = paths.run_dir(&packet.run_id);
    std::fs::create_dir_all(&run_dir)
        .map_err(|e| format!("create run dir {}: {e}", run_dir.display()))?;

    let artifact_paths = CuratorRunArtifactPaths::from_run_dir(&run_dir);

    // 1. packet.json
    let packet_json =
        serde_json::to_string_pretty(packet).map_err(|e| format!("serialize packet: {e}"))?;
    std::fs::write(&artifact_paths.packet_path, packet_json)
        .map_err(|e| format!("write packet.json: {e}"))?;

    // 2. source_slice.md
    std::fs::write(&artifact_paths.source_slice_path, &slice.body)
        .map_err(|e| format!("write source_slice.md: {e}"))?;

    // 3. prompt.md
    std::fs::write(&artifact_paths.prompt_path, prompt)
        .map_err(|e| format!("write prompt.md: {e}"))?;

    // 4. result.json placeholder
    let result_placeholder = serde_json::json!({
        "run_id": packet.run_id,
        "status": "started",
    });
    let result_json = serde_json::to_string_pretty(&result_placeholder)
        .map_err(|e| format!("serialize result placeholder: {e}"))?;
    std::fs::write(&artifact_paths.result_path, result_json)
        .map_err(|e| format!("write result.json: {e}"))?;

    Ok(artifact_paths)
}

// ---------------------------------------------------------------------------
// I/O helpers
// ---------------------------------------------------------------------------

pub fn load_state(paths: &CuratorSpoolPaths) -> CuratorSpoolState {
    match std::fs::read_to_string(&paths.state_path) {
        Ok(json) => serde_json::from_str(&json).unwrap_or_default(),
        Err(_) => CuratorSpoolState::default(),
    }
}

pub fn save_state(paths: &CuratorSpoolPaths, state: &CuratorSpoolState) -> Result<(), String> {
    let json = serde_json::to_string_pretty(state).map_err(|e| format!("serialize state: {e}"))?;
    std::fs::write(&paths.state_path, json).map_err(|e| format!("write state: {e}"))
}

pub fn write_status(paths: &CuratorSpoolPaths, status: &CuratorSpoolStatus) -> Result<(), String> {
    let json =
        serde_json::to_string_pretty(status).map_err(|e| format!("serialize status: {e}"))?;
    std::fs::write(&paths.status_path, json).map_err(|e| format!("write status: {e}"))
}

// ---------------------------------------------------------------------------
// Run status & result (RP-5)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum CuratorSpoolRunStatus {
    Started,
    Abstained,
    Completed,
    CompletedWithoutWrite,
    ModelFailed,
    AlreadyRunning,
    ToolRuntimeFailed,
}

#[derive(Debug, Clone)]
pub struct CuratorSpoolRunResult {
    pub run_id: String,
    pub status: CuratorSpoolRunStatus,
    pub source_display_path: String,
    pub byte_start: u64,
    pub byte_end: u64,
    pub read_assigned_source: bool,
    pub write_calls: usize,
    pub written_paths: Vec<String>,
    pub abstain_reason: Option<String>,
    pub advanced_watermark: bool,
}

fn classify_spool_run_result(
    run_result: &crate::reactor::CuratorRunResult,
) -> (CuratorSpoolRunStatus, bool) {
    match run_result.abstain_reason.as_deref() {
        Some(crate::schema::ABSTAIN_REASON_ALREADY_RUNNING) => {
            (CuratorSpoolRunStatus::AlreadyRunning, false)
        }
        Some(crate::schema::ABSTAIN_REASON_MODEL_FAILED) => {
            (CuratorSpoolRunStatus::ModelFailed, false)
        }
        Some(crate::schema::ABSTAIN_REASON_NO_OP_GATE)
        | Some(crate::schema::ABSTAIN_REASON_MODEL_SELF)
        | Some(crate::schema::ABSTAIN_REASON_MAX_STEPS) => {
            (CuratorSpoolRunStatus::Abstained, false)
        }
        Some(_) => (CuratorSpoolRunStatus::ToolRuntimeFailed, false),
        None if run_result.abstained => (CuratorSpoolRunStatus::Abstained, false),
        None if !run_result.read_assigned_source => {
            (CuratorSpoolRunStatus::CompletedWithoutWrite, false)
        }
        None if run_result.written_paths.is_empty() => {
            (CuratorSpoolRunStatus::CompletedWithoutWrite, false)
        }
        None => (CuratorSpoolRunStatus::Completed, true),
    }
}

// ---------------------------------------------------------------------------
// run_one_spool_cycle (RP-5)
// ---------------------------------------------------------------------------

/// Execute one spool cycle: pick an eligible source, create a slice,
/// run the curator reactor, and advance the watermark if appropriate.
///
/// Returns `Ok(None)` if no eligible sources exist.
/// Returns `Ok(Some(result))` with the run outcome otherwise.
pub async fn run_one_spool_cycle(
    data_dir: PathBuf,
    curator_paths: &crate::agent_contract::paths::CuratorPaths,
    recall_paths: &crate::agent_contract::paths::RecallAgentPaths,
    provider: &dyn crate::agent_contract::model::ChatProvider,
    effective_model: &str,
    cozmio_version: &str,
    wakeup: CuratorWakeup,
) -> Result<Option<CuratorSpoolRunResult>, String> {
    // 1. Create spool paths and ensure dirs.
    let app_paths = AppPaths::new(&data_dir);
    let spool_paths = crate::spool::from_app_paths(&app_paths);
    spool_paths
        .ensure_dirs()
        .map_err(|e| format!("ensure spool dirs: {e}"))?;

    // 2. Load state.
    let mut state = load_state(&spool_paths);

    // 3. Build registry.
    let registry = build_source_registry(&data_dir, wakeup);

    // 4. Scan eligible.
    let candidates = scan_eligible_sources(&state, &registry)?;

    // 5. If no candidates, write status and return None.
    if candidates.is_empty() {
        let status = CuratorSpoolStatus {
            updated_at_ms: chrono::Utc::now().timestamp_millis(),
            active_run_id: None,
            sources_scanned: registry.sources.len(),
            eligible_sources: 0,
            next_source: None,
            next_pending_bytes: 0,
            last_attempt_status: None,
            last_handled_run_id: None,
        };
        let _ = write_status(&spool_paths, &status);
        return Ok(None);
    }

    // 6. Pick the first candidate (oldest eligible source).
    let candidate = &candidates[0];

    // 7. Generate run_id.
    let run_id = ulid::Ulid::new().to_string();

    // 8. Create source slice.
    let slice = create_source_slice(candidate, candidate.max_slice_bytes)?;

    // 9. Build packet.
    let source_slice_rel_path = format!("memory/curator_spool/runs/{}/source_slice.md", run_id);
    let packet = CuratorSpoolPacket {
        run_id: run_id.clone(),
        wakeup: format!("{:?}", wakeup),
        source_display_path: candidate.display_path.clone(),
        source_slice_path: source_slice_rel_path,
        byte_start: slice.byte_start,
        byte_end: slice.byte_end,
        line_aligned: slice.line_aligned,
        memory_entrypoints: formal_memory_entrypoints(),
        supporting_entrypoints: vec!["state/world/current.md".to_string()],
    };

    // 10. Write run artifacts.
    let prompt_text = build_prompt_text(&packet);
    let _artifact_paths = write_run_artifacts(&spool_paths, &packet, &slice, &prompt_text)?;

    // 11. Update state: set last_attempt_run_id and last_attempt_status="started".
    let source_state = state
        .sources
        .entry(candidate.source_id.clone())
        .or_insert_with(|| CuratorSourceState {
            processed_until_byte: 0,
            last_seen_size: candidate.current_size,
            last_seen_hash: String::new(),
            last_handled_run_id: None,
            last_attempt_run_id: None,
            last_attempt_status: None,
            updated_at_ms: chrono::Utc::now().timestamp_millis(),
        });
    source_state.last_attempt_run_id = Some(run_id.clone());
    source_state.last_attempt_status = Some("started".to_string());
    source_state.last_seen_size = candidate.current_size;
    source_state.updated_at_ms = chrono::Utc::now().timestamp_millis();

    // 12. Save state.
    save_state(&spool_paths, &state)?;

    // 13. Write status.json with active_run_id.
    let status_pre = CuratorSpoolStatus {
        updated_at_ms: chrono::Utc::now().timestamp_millis(),
        active_run_id: Some(run_id.clone()),
        sources_scanned: registry.sources.len(),
        eligible_sources: candidates.len(),
        next_source: Some(candidate.source_id.clone()),
        next_pending_bytes: candidate.pending_bytes,
        last_attempt_status: Some("started".to_string()),
        last_handled_run_id: None,
    };
    write_status(&spool_paths, &status_pre)?;

    // 14. Call reactor.
    let run_result = crate::reactor::run_curator_with_spool_packet(
        packet.clone(),
        curator_paths,
        recall_paths,
        provider,
        effective_model,
        cozmio_version,
    )
    .await;

    // 15. Process result. Only durable writes consume source progress.
    let (status, advanced_watermark) = classify_spool_run_result(&run_result);

    // 16. Update state: advance watermark only if appropriate.
    if advanced_watermark {
        if let Some(src) = state.sources.get_mut(&candidate.source_id) {
            src.processed_until_byte = slice.byte_end;
        }
    }
    if let Some(src) = state.sources.get_mut(&candidate.source_id) {
        src.last_handled_run_id = Some(run_id.clone());
        src.last_attempt_status = Some(format!("{:?}", status));
        src.updated_at_ms = chrono::Utc::now().timestamp_millis();
    }

    // 17. Save state.
    save_state(&spool_paths, &state)?;

    // 18. Write result.json.
    let result = CuratorSpoolRunResult {
        run_id: run_id.clone(),
        status: status.clone(),
        source_display_path: candidate.display_path.clone(),
        byte_start: slice.byte_start,
        byte_end: slice.byte_end,
        read_assigned_source: run_result.read_assigned_source,
        write_calls: run_result.written_paths.len(),
        written_paths: run_result.written_paths.clone(),
        abstain_reason: run_result.abstain_reason.clone(),
        advanced_watermark,
    };

    let result_json = serde_json::json!({
        "run_id": result.run_id,
        "status": format!("{:?}", result.status),
        "source_display_path": result.source_display_path,
        "byte_start": result.byte_start,
        "byte_end": result.byte_end,
        "read_assigned_source": result.read_assigned_source,
        "write_calls": result.write_calls,
        "written_paths": result.written_paths,
        "abstain_reason": result.abstain_reason,
        "advanced_watermark": result.advanced_watermark,
    });
    let result_json_str =
        serde_json::to_string_pretty(&result_json).map_err(|e| format!("serialize result: {e}"))?;
    let run_dir = spool_paths.run_dir(&run_id);
    std::fs::write(run_dir.join("result.json"), result_json_str)
        .map_err(|e| format!("write result.json: {e}"))?;

    // 19. Write final status.json.
    let status_post = CuratorSpoolStatus {
        updated_at_ms: chrono::Utc::now().timestamp_millis(),
        active_run_id: None,
        sources_scanned: registry.sources.len(),
        eligible_sources: candidates.len(),
        next_source: None,
        next_pending_bytes: 0,
        last_attempt_status: Some(format!("{:?}", status)),
        last_handled_run_id: Some(run_id.clone()),
    };
    write_status(&spool_paths, &status_post)?;

    // 20. Return result.
    Ok(Some(result))
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spool_paths_from_data_dir_layout() {
        let base = PathBuf::from("/tmp/test-cozmio");
        let sp =
            CuratorSpoolPaths::from_app_paths(&cozmio_memory::utils::paths::AppPaths::new(&base));
        assert_eq!(sp.root, base.join("memory").join("curator_spool"));
        assert_eq!(
            sp.state_path,
            base.join("memory").join("curator_spool").join("state.json")
        );
        assert_eq!(
            sp.status_path,
            base.join("memory")
                .join("curator_spool")
                .join("status.json")
        );
        assert_eq!(
            sp.runs_dir,
            base.join("memory").join("curator_spool").join("runs")
        );
    }

    #[test]
    fn run_dir_is_under_runs() {
        let base = PathBuf::from("/tmp/test-cozmio");
        let sp =
            CuratorSpoolPaths::from_app_paths(&cozmio_memory::utils::paths::AppPaths::new(&base));
        assert_eq!(
            sp.run_dir("abc-123"),
            base.join("memory")
                .join("curator_spool")
                .join("runs")
                .join("abc-123")
        );
    }

    #[test]
    fn ensure_dirs_creates_root_and_runs() {
        let tmp = tempfile::tempdir().unwrap();
        let sp = CuratorSpoolPaths::from_app_paths(&AppPaths::new(tmp.path()));
        sp.ensure_dirs().unwrap();
        assert!(sp.root.is_dir());
        assert!(sp.runs_dir.is_dir());
    }

    #[test]
    fn run_artifact_paths_from_run_dir() {
        let run_dir = PathBuf::from("/tmp/runs/r1");
        let ap = CuratorRunArtifactPaths::from_run_dir(&run_dir);
        assert_eq!(ap.packet_path, run_dir.join("packet.json"));
        assert_eq!(ap.source_slice_path, run_dir.join("source_slice.md"));
        assert_eq!(ap.prompt_path, run_dir.join("prompt.md"));
        assert_eq!(ap.result_path, run_dir.join("result.json"));
    }

    #[test]
    fn state_round_trip() {
        let mut sources = BTreeMap::new();
        sources.insert(
            "s1".to_string(),
            CuratorSourceState {
                processed_until_byte: 100,
                last_seen_size: 200,
                last_seen_hash: "abc".to_string(),
                last_handled_run_id: Some("r1".to_string()),
                last_attempt_run_id: None,
                last_attempt_status: Some("ok".to_string()),
                updated_at_ms: 1_700_000_000_000,
            },
        );
        let state = CuratorSpoolState {
            version: 1,
            sources,
        };
        let json = serde_json::to_string(&state).unwrap();
        let back: CuratorSpoolState = serde_json::from_str(&json).unwrap();
        assert_eq!(back.version, 1);
        let s = back.sources.get("s1").unwrap();
        assert_eq!(s.processed_until_byte, 100);
        assert_eq!(s.last_seen_size, 200);
        assert_eq!(s.last_seen_hash, "abc");
        assert_eq!(s.last_handled_run_id.as_deref(), Some("r1"));
        assert!(s.last_attempt_run_id.is_none());
        assert_eq!(s.last_attempt_status.as_deref(), Some("ok"));
        assert_eq!(s.updated_at_ms, 1_700_000_000_000);
    }

    #[test]
    fn status_round_trip() {
        let status = CuratorSpoolStatus {
            updated_at_ms: 1_700_000_000_000,
            active_run_id: Some("r1".to_string()),
            sources_scanned: 3,
            eligible_sources: 1,
            next_source: Some("s2".to_string()),
            next_pending_bytes: 4096,
            last_attempt_status: Some("ok".to_string()),
            last_handled_run_id: Some("r0".to_string()),
        };
        let json = serde_json::to_string(&status).unwrap();
        let back: CuratorSpoolStatus = serde_json::from_str(&json).unwrap();
        assert_eq!(back.updated_at_ms, 1_700_000_000_000);
        assert_eq!(back.active_run_id.as_deref(), Some("r1"));
        assert_eq!(back.sources_scanned, 3);
        assert_eq!(back.eligible_sources, 1);
        assert_eq!(back.next_source.as_deref(), Some("s2"));
        assert_eq!(back.next_pending_bytes, 4096);
        assert_eq!(back.last_attempt_status.as_deref(), Some("ok"));
        assert_eq!(back.last_handled_run_id.as_deref(), Some("r0"));
    }

    #[test]
    fn load_state_returns_default_on_missing_file() {
        let tmp = tempfile::tempdir().unwrap();
        let sp = CuratorSpoolPaths::from_app_paths(&AppPaths::new(tmp.path()));
        // Don't create dirs — file doesn't exist yet.
        let state = load_state(&sp);
        assert_eq!(state.version, 0);
        assert!(state.sources.is_empty());
    }

    #[test]
    fn save_and_load_state_round_trip() {
        let tmp = tempfile::tempdir().unwrap();
        let sp = CuratorSpoolPaths::from_app_paths(&cozmio_memory::utils::paths::AppPaths::new(
            tmp.path(),
        ));
        sp.ensure_dirs().unwrap();

        let state = CuratorSpoolState {
            version: 2,
            sources: BTreeMap::new(),
        };
        save_state(&sp, &state).unwrap();
        let loaded = load_state(&sp);
        assert_eq!(loaded.version, 2);
    }

    #[test]
    fn write_status_creates_file() {
        let tmp = tempfile::tempdir().unwrap();
        let sp = CuratorSpoolPaths::from_app_paths(&cozmio_memory::utils::paths::AppPaths::new(
            tmp.path(),
        ));
        sp.ensure_dirs().unwrap();

        let status = CuratorSpoolStatus {
            updated_at_ms: 1_700_000_000_000,
            active_run_id: None,
            sources_scanned: 0,
            eligible_sources: 0,
            next_source: None,
            next_pending_bytes: 0,
            last_attempt_status: None,
            last_handled_run_id: None,
        };
        write_status(&sp, &status).unwrap();
        assert!(sp.status_path.exists());
    }

    // -- Source registry tests -------------------------------------------------

    #[test]
    fn registry_does_not_include_current_md_as_primary() {
        // build_source_registry with a non-existent data_dir yields empty sources.
        // We verify that no source display_path equals "world/current.md".
        let tmp = tempfile::tempdir().unwrap();
        // Create the today file so registry has at least one source.
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let days_dir = tmp.path().join("state").join("world").join("days");
        std::fs::create_dir_all(&days_dir).unwrap();
        std::fs::write(days_dir.join(format!("{today}.md")), "hello world\n").unwrap();

        let registry = build_source_registry(tmp.path(), CuratorWakeup::Tick);
        for src in &registry.sources {
            assert_ne!(
                src.display_path, "state/world/current.md",
                "state/world/current.md must not be registered as a primary source"
            );
        }
        assert!(!registry.sources.is_empty());
    }

    // -- Eligibility scan tests -----------------------------------------------

    #[test]
    fn first_run_with_5kib_day_file_is_eligible() {
        // 5 KiB > first_run_min_bytes (4 KiB) => eligible on first run
        let tmp = tempfile::tempdir().unwrap();
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let days_dir = tmp.path().join("state").join("world").join("days");
        std::fs::create_dir_all(&days_dir).unwrap();
        // Write 5 KiB
        let content = "x".repeat(5 * 1024);
        std::fs::write(days_dir.join(format!("{today}.md")), &content).unwrap();

        let registry = build_source_registry(tmp.path(), CuratorWakeup::Tick);
        let state = CuratorSpoolState::default(); // no prior state => first run

        let candidates = scan_eligible_sources(&state, &registry).unwrap();
        assert_eq!(
            candidates.len(),
            1,
            "5 KiB first-run file should be eligible"
        );
        assert_eq!(candidates[0].pending_bytes, 5 * 1024);
    }

    #[test]
    fn failed_run_with_zero_processed_byte_still_eligible() {
        // processed_until_byte=0 with a provider_error last_attempt_status
        // should still be eligible (first-run path ignores last_attempt_status).
        let tmp = tempfile::tempdir().unwrap();
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let days_dir = tmp.path().join("state").join("world").join("days");
        std::fs::create_dir_all(&days_dir).unwrap();
        let content = "y".repeat(8 * 1024);
        let file_path = days_dir.join(format!("{today}.md"));
        std::fs::write(&file_path, &content).unwrap();

        let registry = build_source_registry(tmp.path(), CuratorWakeup::Tick);
        let source_id = format!("state/world/days/{today}.md");

        let mut sources = BTreeMap::new();
        sources.insert(
            source_id,
            CuratorSourceState {
                processed_until_byte: 0,
                last_seen_size: 8 * 1024,
                last_seen_hash: String::new(),
                last_handled_run_id: None,
                last_attempt_run_id: Some("failed-run".to_string()),
                last_attempt_status: Some("provider_error".to_string()),
                updated_at_ms: 0,
            },
        );
        let state = CuratorSpoolState {
            version: 1,
            sources,
        };

        let candidates = scan_eligible_sources(&state, &registry).unwrap();
        assert_eq!(
            candidates.len(),
            1,
            "Failed first-run should still be eligible for retry"
        );
    }

    #[test]
    fn incremental_run_needs_min_bytes_pending() {
        // After a successful first run, need >= 16 KiB pending.
        let tmp = tempfile::tempdir().unwrap();
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let days_dir = tmp.path().join("state").join("world").join("days");
        std::fs::create_dir_all(&days_dir).unwrap();
        // Write 20 KiB total, 10 KiB already processed => 10 KiB pending < 16 KiB min
        let content = "z".repeat(20 * 1024);
        let file_path = days_dir.join(format!("{today}.md"));
        std::fs::write(&file_path, &content).unwrap();

        let registry = build_source_registry(tmp.path(), CuratorWakeup::Tick);
        let source_id = format!("state/world/days/{today}.md");

        let mut sources = BTreeMap::new();
        sources.insert(
            source_id,
            CuratorSourceState {
                processed_until_byte: 10 * 1024,
                last_seen_size: 20 * 1024,
                last_seen_hash: String::new(),
                last_handled_run_id: Some("run-1".to_string()),
                last_attempt_run_id: None,
                last_attempt_status: Some("ok".to_string()),
                updated_at_ms: 0,
            },
        );
        let state = CuratorSpoolState {
            version: 1,
            sources,
        };

        let candidates = scan_eligible_sources(&state, &registry).unwrap();
        assert!(
            candidates.is_empty(),
            "10 KiB pending < 16 KiB min => not eligible"
        );
    }

    // -- create_source_slice tests --------------------------------------------

    #[test]
    fn create_source_slice_first_run_reads_from_start() {
        let tmp = tempfile::tempdir().unwrap();
        let file_path = tmp.path().join("test.md");
        // Write 5 lines, each 10 bytes ("012345678\n" = 10 bytes)
        let lines: String = (0..5).map(|i| format!("{:08}\n", i)).collect();
        std::fs::write(&file_path, &lines).unwrap();

        let candidate = CuratorSourceCandidate {
            source_id: "test".to_string(),
            display_path: "test.md".to_string(),
            physical_path: file_path,
            current_size: lines.len() as u64,
            processed_until_byte: 0,
            pending_bytes: lines.len() as u64,
            max_slice_bytes: 1024,
        };

        let slice = create_source_slice(&candidate, 1024).unwrap();
        assert_eq!(slice.byte_start, 0);
        assert_eq!(slice.byte_end, lines.len() as u64);
        assert!(slice.line_aligned);
        assert_eq!(slice.body, lines);
        assert!(!slice.run_id.is_empty());
    }

    #[test]
    fn create_source_slice_mid_file_aligns_to_newlines() {
        let tmp = tempfile::tempdir().unwrap();
        let file_path = tmp.path().join("test.md");
        // Create lines with known byte positions.
        // "aaa\n" = 4 bytes each, 10 lines = 40 bytes total.
        let lines: String = (0..10).map(|_| "aaa\n").collect();
        std::fs::write(&file_path, &lines).unwrap();

        let candidate = CuratorSourceCandidate {
            source_id: "test".to_string(),
            display_path: "test.md".to_string(),
            physical_path: file_path,
            current_size: lines.len() as u64,
            processed_until_byte: 5, // starts mid-line "aaa\na|aa\n..."
            pending_bytes: 35,
            max_slice_bytes: 20,
        };

        let slice = create_source_slice(&candidate, 20).unwrap();
        // byte_start should align to next newline after byte 5 => byte 8 (end of first "aaa\n")
        assert_eq!(slice.byte_start, 8);
        // byte_end should align to previous newline within 20-byte window (5+20=25)
        // 25 is in the middle of line 7 ("aaa\n" starts at 24, newline at 27)
        // so byte_end moves back to newline at 28 (end of line 6)
        assert!(slice.byte_end <= 28);
        assert!(slice.line_aligned);
        // Body should start with the content of line 2 ("aaa\n")
        assert!(slice.body.starts_with("aaa\n"));
    }

    #[test]
    fn create_source_slice_fallback_when_alignment_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let file_path = tmp.path().join("test.md");
        // A file with no newlines at all.
        let content = "x".repeat(100);
        std::fs::write(&file_path, &content).unwrap();

        let candidate = CuratorSourceCandidate {
            source_id: "test".to_string(),
            display_path: "test.md".to_string(),
            physical_path: file_path,
            current_size: 100,
            processed_until_byte: 0,
            pending_bytes: 100,
            max_slice_bytes: 50,
        };

        // max_slice_bytes = 50, but there are no newlines.
        // byte_end moves back but finds no newline => line_aligned = false.
        let slice = create_source_slice(&candidate, 50).unwrap();
        assert_eq!(slice.byte_start, 0);
        assert_eq!(slice.byte_end, 50);
        // No newline to align to, so line_aligned should be false.
        assert!(!slice.line_aligned);
        assert_eq!(slice.body.len(), 50);
    }

    // -- write_run_artifacts tests --------------------------------------------

    #[test]
    fn write_run_artifacts_creates_all_files() {
        let tmp = tempfile::tempdir().unwrap();
        let sp = CuratorSpoolPaths::from_app_paths(&cozmio_memory::utils::paths::AppPaths::new(
            tmp.path(),
        ));
        sp.ensure_dirs().unwrap();

        let packet = CuratorSpoolPacket {
            run_id: "test-run-001".to_string(),
            wakeup: "tick".to_string(),
            source_display_path: "state/world/days/2026-06-07.md".to_string(),
            source_slice_path: "memory/curator_spool/runs/test-run-001/source_slice.md".to_string(),
            byte_start: 0,
            byte_end: 100,
            line_aligned: true,
            memory_entrypoints: vec!["memory/MEMORY.md".to_string(), "memory/USER.md".to_string()],
            supporting_entrypoints: vec!["state/world/current.md".to_string()],
        };

        let slice = CuratorSourceSlice {
            run_id: "test-run-001".to_string(),
            source_id: "test-source".to_string(),
            display_path: "world/days/2026-06-07.md".to_string(),
            byte_start: 0,
            byte_end: 100,
            line_aligned: true,
            body: "test slice body content".to_string(),
        };

        let prompt = "test prompt content";
        let artifact_paths = write_run_artifacts(&sp, &packet, &slice, prompt).unwrap();

        // All files should exist.
        assert!(artifact_paths.run_dir.is_dir());
        assert!(artifact_paths.packet_path.exists());
        assert!(artifact_paths.source_slice_path.exists());
        assert!(artifact_paths.prompt_path.exists());
        assert!(artifact_paths.result_path.exists());

        // Verify content.
        let packet_content = std::fs::read_to_string(&artifact_paths.packet_path).unwrap();
        let parsed: CuratorSpoolPacket = serde_json::from_str(&packet_content).unwrap();
        assert_eq!(parsed.run_id, "test-run-001");
        assert_eq!(parsed.memory_entrypoints.len(), 2);

        let slice_content = std::fs::read_to_string(&artifact_paths.source_slice_path).unwrap();
        assert_eq!(slice_content, "test slice body content");

        let prompt_content = std::fs::read_to_string(&artifact_paths.prompt_path).unwrap();
        assert_eq!(prompt_content, "test prompt content");

        let result_content = std::fs::read_to_string(&artifact_paths.result_path).unwrap();
        let result_val: serde_json::Value = serde_json::from_str(&result_content).unwrap();
        assert_eq!(result_val["run_id"], "test-run-001");
        assert_eq!(result_val["status"], "started");
    }

    // -- Prompt forbidden phrases tests ---------------------------------------

    #[test]
    fn prompt_does_not_contain_forbidden_phrases() {
        let packet = CuratorSpoolPacket {
            run_id: "test-run".to_string(),
            wakeup: "tick".to_string(),
            source_display_path: "state/world/days/2026-06-07.md".to_string(),
            source_slice_path: "memory/curator_spool/runs/test-run/source_slice.md".to_string(),
            byte_start: 0,
            byte_end: 100,
            line_aligned: true,
            memory_entrypoints: vec!["memory/MEMORY.md".to_string(), "memory/USER.md".to_string()],
            supporting_entrypoints: vec!["state/world/current.md".to_string()],
        };

        let prompt = build_prompt_text(&packet);

        let forbidden = [
            "judge whether to write",
            "decide if this is important",
            "extract preferences",
            "classify workflow",
            "must write source refs",
            "must output machine ids",
        ];

        for phrase in &forbidden {
            assert!(
                !prompt.to_lowercase().contains(&phrase.to_lowercase()),
                "Prompt must NOT contain forbidden phrase: {:?}\nFull prompt:\n{}",
                phrase,
                prompt
            );
        }
    }

    // -- Packet memory entrypoints test ---------------------------------------

    #[test]
    fn packet_includes_memory_entrypoints() {
        let tmp = tempfile::tempdir().unwrap();
        let sp = CuratorSpoolPaths::from_app_paths(&cozmio_memory::utils::paths::AppPaths::new(
            tmp.path(),
        ));
        sp.ensure_dirs().unwrap();

        let packet = CuratorSpoolPacket {
            run_id: "test-run".to_string(),
            wakeup: "tick".to_string(),
            source_display_path: "test.md".to_string(),
            source_slice_path: "memory/curator_spool/runs/test-run/source_slice.md".to_string(),
            byte_start: 0,
            byte_end: 50,
            line_aligned: true,
            memory_entrypoints: formal_memory_entrypoints(),
            supporting_entrypoints: vec!["state/world/current.md".to_string()],
        };

        assert!(
            packet
                .memory_entrypoints
                .contains(&"memory/MEMORY.md".to_string()),
            "Packet must include memory/MEMORY.md"
        );
        assert!(
            packet
                .memory_entrypoints
                .contains(&"memory/USER.md".to_string()),
            "Packet must include memory/USER.md"
        );
        assert!(
            packet
                .memory_entrypoints
                .contains(&"memory/workflow.md".to_string()),
            "Packet must include memory/workflow.md"
        );
        assert!(
            packet
                .memory_entrypoints
                .contains(&"memory/project.md".to_string()),
            "Packet must include memory/project.md"
        );
        assert!(
            packet
                .memory_entrypoints
                .contains(&"memory/world.md".to_string()),
            "Packet must include memory/world.md"
        );
    }

    #[test]
    fn source_registry_includes_memory_inbox_items() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = crate::agent_contract::paths::CuratorPaths::from_app_paths(
            &cozmio_memory::utils::paths::AppPaths::new(tmp.path()),
        );
        let item = crate::inbox::InboxItem {
            timestamp: "2026-06-09T00:00:00Z".to_string(),
            source_kind: crate::agent_contract::inbox::InboxSourceKind::UserExplicitMemoryRequest,
            raw_text: "Remember a stable preference.".to_string(),
            session_id: Some("s1".to_string()),
            run_id: None,
            source_display_path: None,
            related_audit_path: None,
        };
        let written = crate::inbox::write_inbox_item(&paths, &item).unwrap();

        let registry = build_source_registry(tmp.path(), CuratorWakeup::FeedbackSourceArrived);
        assert!(
            registry
                .sources
                .iter()
                .any(|s| s.display_path == written.display_path && s.source_kind == "memory_inbox"),
            "registry should include inbox item source"
        );
    }

    // -- RP-5: CuratorSpoolRunStatus / CuratorSpoolRunResult tests ------

    #[test]
    fn spool_run_status_round_trip() {
        let statuses = vec![
            CuratorSpoolRunStatus::Started,
            CuratorSpoolRunStatus::Abstained,
            CuratorSpoolRunStatus::Completed,
            CuratorSpoolRunStatus::CompletedWithoutWrite,
            CuratorSpoolRunStatus::ModelFailed,
            CuratorSpoolRunStatus::AlreadyRunning,
            CuratorSpoolRunStatus::ToolRuntimeFailed,
        ];
        for status in statuses {
            let json = serde_json::to_string(&status).unwrap();
            let back: CuratorSpoolRunStatus = serde_json::from_str(&json).unwrap();
            assert_eq!(format!("{:?}", status), format!("{:?}", back));
        }
    }

    #[test]
    fn spool_run_result_fields() {
        let result = CuratorSpoolRunResult {
            run_id: "test".to_string(),
            status: CuratorSpoolRunStatus::Completed,
            source_display_path: "state/world/days/2026-06-07.md".to_string(),
            byte_start: 0,
            byte_end: 100,
            read_assigned_source: true,
            write_calls: 2,
            written_paths: vec!["memory/USER.md".to_string()],
            abstain_reason: None,
            advanced_watermark: true,
        };
        assert_eq!(result.run_id, "test");
        assert_eq!(result.byte_start, 0);
        assert_eq!(result.byte_end, 100);
        assert!(result.read_assigned_source);
        assert_eq!(result.write_calls, 2);
        assert!(result.abstain_reason.is_none());
        assert!(result.advanced_watermark);
    }

    #[test]
    fn classify_spool_run_result_treats_model_self_abstain_as_abstained() {
        let run_result = crate::reactor::CuratorRunResult {
            curator_run_id: "run-abstain".to_string(),
            total_steps: 1,
            actions_count: 0,
            read_assigned_source: true,
            written_paths: vec![],
            abstained: true,
            abstain_reason: Some(crate::schema::ABSTAIN_REASON_MODEL_SELF.to_string()),
        };

        let (status, advanced_watermark) = classify_spool_run_result(&run_result);
        assert!(matches!(status, CuratorSpoolRunStatus::Abstained));
        assert!(!advanced_watermark);
    }

    #[test]
    fn classify_spool_run_result_read_without_write_stays_retry_eligible() {
        let run_result = crate::reactor::CuratorRunResult {
            curator_run_id: "run-no-write".to_string(),
            total_steps: 2,
            actions_count: 0,
            read_assigned_source: true,
            written_paths: vec![],
            abstained: false,
            abstain_reason: None,
        };

        let (status, advanced_watermark) = classify_spool_run_result(&run_result);
        assert!(matches!(
            status,
            CuratorSpoolRunStatus::CompletedWithoutWrite
        ));
        assert!(!advanced_watermark);
    }

    #[test]
    fn classify_spool_run_result_write_advances_watermark() {
        let run_result = crate::reactor::CuratorRunResult {
            curator_run_id: "run-write".to_string(),
            total_steps: 2,
            actions_count: 1,
            read_assigned_source: true,
            written_paths: vec!["memory/project.md".to_string()],
            abstained: false,
            abstain_reason: None,
        };

        let (status, advanced_watermark) = classify_spool_run_result(&run_result);
        assert!(matches!(status, CuratorSpoolRunStatus::Completed));
        assert!(advanced_watermark);
    }

    #[test]
    fn classify_spool_run_result_unknown_abstain_maps_to_runtime_failure() {
        let run_result = crate::reactor::CuratorRunResult {
            curator_run_id: "run-runtime-fail".to_string(),
            total_steps: 1,
            actions_count: 0,
            read_assigned_source: true,
            written_paths: vec![],
            abstained: true,
            abstain_reason: Some("tool_runtime_failed".to_string()),
        };

        let (status, advanced_watermark) = classify_spool_run_result(&run_result);
        assert!(matches!(status, CuratorSpoolRunStatus::ToolRuntimeFailed));
        assert!(!advanced_watermark);
    }

    // -- RP-5: run_one_spool_cycle tests --------------------------------

    // -- Stub provider for async tests ----------------------------------

    /// A provider that always fails with an error message.
    struct FailingProvider;

    #[async_trait::async_trait]
    impl crate::agent_contract::model::ChatProvider for FailingProvider {
        fn provider_type(&self) -> &'static str {
            "failing"
        }
        async fn chat_with_chunks(
            &self,
            _messages: &[crate::agent_contract::model::ChatMessage],
            _tools: &[serde_json::Value],
            _sink: &mut dyn crate::agent_contract::model::ChatChunkSink,
        ) -> Result<crate::agent_contract::model::ChatResponse, String> {
            Err("simulated provider failure".to_string())
        }
        async fn health_check(&self) -> Result<(), String> {
            Ok(())
        }
    }

    // -- RP-5: run_one_spool_cycle tests --------------------------------

    #[tokio::test]
    async fn run_one_spool_cycle_no_eligible_sources_returns_none() {
        let tmp = tempfile::tempdir().unwrap();
        let cp = crate::agent_contract::paths::CuratorPaths::from_app_paths(
            &cozmio_memory::utils::paths::AppPaths::new(tmp.path()),
        );
        cp.ensure_dirs().unwrap();
        let rp = crate::agent_contract::paths::RecallAgentPaths::from_app_paths(
            &cozmio_memory::utils::paths::AppPaths::new(tmp.path()),
        );
        rp.ensure_dirs().unwrap();

        // No world/days file exists => no eligible sources.
        let result = run_one_spool_cycle(
            tmp.path().to_path_buf(),
            &cp,
            &rp,
            &FailingProvider,
            "test-model",
            "0.1.0",
            CuratorWakeup::Tick,
        )
        .await
        .unwrap();

        assert!(
            result.is_none(),
            "should return None when no eligible sources"
        );

        // status.json should have eligible_sources=0.
        let spool_paths = CuratorSpoolPaths::from_app_paths(&AppPaths::new(tmp.path()));
        let status_json = std::fs::read_to_string(&spool_paths.status_path).unwrap();
        let status: serde_json::Value = serde_json::from_str(&status_json).unwrap();
        assert_eq!(status["eligible_sources"], 0);
    }

    #[tokio::test]
    async fn run_one_spool_cycle_provider_failure_does_not_advance_watermark() {
        let tmp = tempfile::tempdir().unwrap();
        let cp = crate::agent_contract::paths::CuratorPaths::from_app_paths(
            &cozmio_memory::utils::paths::AppPaths::new(tmp.path()),
        );
        cp.ensure_dirs().unwrap();
        let rp = crate::agent_contract::paths::RecallAgentPaths::from_app_paths(
            &cozmio_memory::utils::paths::AppPaths::new(tmp.path()),
        );
        rp.ensure_dirs().unwrap();

        // Create a source file large enough to be eligible.
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let days_dir = tmp.path().join("state").join("world").join("days");
        std::fs::create_dir_all(&days_dir).unwrap();
        let content = "x".repeat(5 * 1024);
        std::fs::write(days_dir.join(format!("{today}.md")), &content).unwrap();

        let result = run_one_spool_cycle(
            tmp.path().to_path_buf(),
            &cp,
            &rp,
            &FailingProvider,
            "test-model",
            "0.1.0",
            CuratorWakeup::Tick,
        )
        .await
        .unwrap();

        let result = result.expect("should return Some when sources exist");

        // Provider failure -> ModelFailed, watermark NOT advanced.
        assert!(
            matches!(result.status, CuratorSpoolRunStatus::ModelFailed),
            "status should be ModelFailed, got {:?}",
            result.status
        );
        assert!(
            !result.advanced_watermark,
            "watermark must NOT advance on provider failure"
        );

        // Verify state file: processed_until_byte should still be 0.
        let spool_paths = CuratorSpoolPaths::from_app_paths(&AppPaths::new(tmp.path()));
        let state = load_state(&spool_paths);
        let source_id = format!("state/world/days/{today}.md");
        let src = state.sources.get(&source_id).unwrap();
        assert_eq!(
            src.processed_until_byte, 0,
            "processed_until_byte must remain 0 after provider failure"
        );
    }
}
