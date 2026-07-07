#![allow(deprecated)]

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::paths::MemoryRuntimePaths;

/// Runtime audit record for the memory system.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeAudit {
    pub generated_at: String,
    pub spine_exists: bool,
    pub spine_bytes: Option<u64>,
    pub spine_mtime: Option<String>,
    pub branch_count: usize,
    pub chunk_count: usize,
    pub tree_index_exists: bool,
    pub canonical_dirs_exist: bool,
    pub legacy_files_as_evidence: Vec<LegacyEvidenceEntry>,
    #[serde(default)]
    pub backlog: Option<BacklogHealthReport>,
}

/// Backlog health report for the time-segmented compression queue.
///
/// Provides visibility into the compression pipeline state so that
/// missing Gold chunks can be explained (pending/waiting/failed).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BacklogHealthReport {
    pub backlog_segment_count: usize,
    pub pending_segment_count: usize,
    pub running_job_count: usize,
    pub needs_finalize_count: usize,
    pub completed_job_count: usize,
    pub failed_job_count: usize,
    pub pending_bytes: u64,
    pub consumed_bytes: u64,
    pub cursor_lag_bytes: u64,
    pub oldest_pending_at: Option<String>,
    pub last_model_wait_ms: Option<u64>,
    pub last_model_run_ms: Option<u64>,
    pub last_error_layer: Option<String>,
    pub last_error_message: Option<String>,
    pub gold_chunk_count: usize,
    pub source_ref_retention_rate: Option<f64>,
    pub legacy_buffers_exist: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LegacyEvidenceEntry {
    pub path: String,
    pub exists: bool,
    pub byte_size: Option<u64>,
    pub is_evidence_only: bool,
}

/// Run a runtime audit of the memory system and write runtime_audit.json.
pub fn run_audit(data_dir: &Path) -> Result<RuntimeAudit, String> {
    let paths = MemoryRuntimePaths::from_app_paths(&crate::utils::paths::AppPaths::new(data_dir));
    let generated_at = chrono::Utc::now().to_rfc3339();

    let spine_meta = std::fs::metadata(&paths.spine_path).ok();
    let spine_exists = spine_meta.is_some();
    let spine_bytes = spine_meta.as_ref().map(|m| m.len());
    let spine_mtime = spine_meta.and_then(|m| m.modified().ok()).map(|t| {
        let dt: chrono::DateTime<chrono::Utc> = t.into();
        dt.to_rfc3339()
    });

    let branch_count = paths.list_branch_files().map(|v| v.len()).unwrap_or(0);
    let chunk_count = paths.list_chunk_files().map(|v| v.len()).unwrap_or(0);
    let tree_index_exists = paths.tree_index_path.exists();

    let canonical_dirs_exist = paths.memory_root.exists()
        && paths.branches_dir.exists()
        && paths.chunks_dir.exists()
        && paths.skill_candidates_dir.exists()
        && paths.dreams_dir.exists();

    // Check legacy files as evidence only
    let legacy_paths = [
        (
            "memory/profile.md",
            data_dir.join("memory").join("profile.md"),
        ),
        (
            "memory/context_spine.md",
            data_dir.join("memory").join("context_spine.md"),
        ),
        (
            "docs/context/human_context.md",
            data_dir.join("docs/context/human_context.md"),
        ),
    ];

    let legacy_files_as_evidence: Vec<LegacyEvidenceEntry> = legacy_paths
        .iter()
        .map(|(label, path)| {
            let meta = std::fs::metadata(path).ok();
            LegacyEvidenceEntry {
                path: label.to_string(),
                exists: meta.is_some(),
                byte_size: meta.map(|m| m.len()),
                is_evidence_only: true,
            }
        })
        .collect();

    let audit = RuntimeAudit {
        generated_at,
        spine_exists,
        spine_bytes,
        spine_mtime,
        branch_count,
        chunk_count,
        tree_index_exists,
        canonical_dirs_exist,
        legacy_files_as_evidence,
        backlog: compute_backlog_health(&paths),
    };

    // Write audit to disk
    let json =
        serde_json::to_string_pretty(&audit).map_err(|e| format!("serialize audit failed: {e}"))?;
    let tmp_path = paths.runtime_audit_path.with_extension("json.tmp");
    std::fs::write(&tmp_path, &json).map_err(|e| format!("write audit tmp failed: {e}"))?;
    std::fs::rename(&tmp_path, &paths.runtime_audit_path)
        .map_err(|e| format!("rename audit failed: {e}"))?;

    Ok(audit)
}

/// Compute backlog health report from current state.
fn compute_backlog_health(paths: &MemoryRuntimePaths) -> Option<BacklogHealthReport> {
    use super::job::{self, CompressionJobStatus};
    use super::packet::{self, BacklogSegmentStatus};

    // List all pending segments
    let pending_segments = packet::list_pending_backlog_segments(&paths.packet_backlog_dir).ok();
    let pending_count = pending_segments.as_ref().map(|v| v.len()).unwrap_or(0);

    // List all jobs
    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
    let jobs = job::list_jobs_for_date(&paths.digestion_jobs_dir, &today).ok();

    let running_count = jobs
        .as_ref()
        .map(|v| {
            v.iter()
                .filter(|j| {
                    j.status == CompressionJobStatus::RunningModel
                        || j.status == CompressionJobStatus::WaitingModelSlot
                })
                .count()
        })
        .unwrap_or(0);

    let needs_finalize_count = jobs
        .as_ref()
        .map(|v| {
            v.iter()
                .filter(|j| j.status == CompressionJobStatus::NeedsFinalize)
                .count()
        })
        .unwrap_or(0);

    let completed_count = jobs
        .as_ref()
        .map(|v| {
            v.iter()
                .filter(|j| j.status == CompressionJobStatus::Completed)
                .count()
        })
        .unwrap_or(0);

    let failed_count = jobs
        .as_ref()
        .map(|v| {
            v.iter()
                .filter(|j| j.status == CompressionJobStatus::FailedWaitingRetry)
                .count()
        })
        .unwrap_or(0);

    // Compute pending bytes
    let pending_bytes = pending_segments
        .as_ref()
        .map(|v| v.iter().map(|(_, m)| m.byte_count).sum())
        .unwrap_or(0);

    // Find oldest pending
    let oldest_pending_at = pending_segments
        .as_ref()
        .and_then(|v| v.first().map(|(_, m)| m.created_at.clone()));

    // Get last error from jobs
    let (last_error_layer, last_error_message) = jobs
        .as_ref()
        .and_then(|v| {
            v.iter()
                .filter(|j| j.error_layer.is_some())
                .max_by(|a, b| a.updated_at.cmp(&b.updated_at))
                .map(|j| (j.error_layer.clone(), j.error_message.clone()))
        })
        .unwrap_or((None, None));

    // Get last model metrics
    let (last_model_wait_ms, last_model_run_ms) = jobs
        .as_ref()
        .and_then(|v| {
            v.iter()
                .filter(|j| j.model_wait_ms.is_some() || j.model_run_ms.is_some())
                .max_by(|a, b| a.updated_at.cmp(&b.updated_at))
                .map(|j| (j.model_wait_ms, j.model_run_ms))
        })
        .unwrap_or((None, None));

    // Count gold chunks
    let gold_chunk_count = paths.list_chunk_files().map(|v| v.len()).unwrap_or(0);

    // Check legacy buffers
    let legacy_buffers_exist = [
        "world-session.md",
        "world-day.md",
        "world-current.md",
        "model-trace.md",
    ]
    .iter()
    .any(|name| {
        let path = paths.packet_buffers_dir.join(name);
        path.exists()
            && std::fs::metadata(&path)
                .map(|m| m.len() > 0)
                .unwrap_or(false)
    });

    // Compute consumed bytes from segments
    let consumed_bytes = if paths.packet_backlog_dir.exists() {
        let mut total = 0u64;
        if let Ok(entries) = std::fs::read_dir(&paths.packet_backlog_dir) {
            for entry in entries.flatten() {
                if let Ok(date_entries) = std::fs::read_dir(entry.path()) {
                    for date_entry in date_entries.flatten() {
                        if let Ok(seg_entries) = std::fs::read_dir(date_entry.path()) {
                            for seg_entry in seg_entries.flatten() {
                                let p = seg_entry.path();
                                if p.extension().map(|e| e == "json").unwrap_or(false) {
                                    if let Ok(meta) = packet::load_segment_meta(&p) {
                                        if meta.status == BacklogSegmentStatus::Consumed {
                                            total += meta.byte_count;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        total
    } else {
        0
    };

    // Compute cursor lag
    let cursor_lag_bytes = pending_bytes;

    // Compute source ref retention rate
    let source_ref_retention_rate = if pending_count > 0 || completed_count > 0 {
        let total = pending_count + completed_count;
        if total > 0 {
            Some((completed_count as f64) / (total as f64))
        } else {
            None
        }
    } else {
        None
    };

    // Total segment count
    let backlog_segment_count = pending_count + completed_count;

    Some(BacklogHealthReport {
        backlog_segment_count,
        pending_segment_count: pending_count,
        running_job_count: running_count,
        needs_finalize_count,
        completed_job_count: completed_count,
        failed_job_count: failed_count,
        pending_bytes,
        consumed_bytes,
        cursor_lag_bytes,
        oldest_pending_at,
        last_model_wait_ms,
        last_model_run_ms,
        last_error_layer,
        last_error_message,
        gold_chunk_count,
        source_ref_retention_rate,
        legacy_buffers_exist,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_audit_on_empty_dirs() {
        let dir = tempfile::tempdir().unwrap();
        let paths =
            MemoryRuntimePaths::from_app_paths(&crate::utils::paths::AppPaths::new(dir.path()));
        paths.ensure_dirs().unwrap();

        let audit = run_audit(dir.path()).unwrap();
        assert!(!audit.spine_exists);
        assert_eq!(audit.branch_count, 0);
        assert_eq!(audit.chunk_count, 0);
        assert!(audit.canonical_dirs_exist);
    }

    #[test]
    fn run_audit_detects_spine() {
        let dir = tempfile::tempdir().unwrap();
        let paths =
            MemoryRuntimePaths::from_app_paths(&crate::utils::paths::AppPaths::new(dir.path()));
        paths.ensure_dirs().unwrap();
        super::super::spine::write_spine_atomic(dir.path(), "# Test Spine\n").unwrap();

        let audit = run_audit(dir.path()).unwrap();
        assert!(audit.spine_exists);
        assert!(audit.spine_bytes.unwrap() > 0);
        assert!(audit.spine_mtime.is_some());
    }

    #[test]
    fn run_audit_writes_audit_file() {
        let dir = tempfile::tempdir().unwrap();
        let paths =
            MemoryRuntimePaths::from_app_paths(&crate::utils::paths::AppPaths::new(dir.path()));
        paths.ensure_dirs().unwrap();

        run_audit(dir.path()).unwrap();
        assert!(paths.runtime_audit_path.exists());
    }

    #[test]
    fn run_audit_legacy_evidence() {
        let dir = tempfile::tempdir().unwrap();
        let paths =
            MemoryRuntimePaths::from_app_paths(&crate::utils::paths::AppPaths::new(dir.path()));
        paths.ensure_dirs().unwrap();

        // Create a legacy profile.md
        std::fs::write(paths.memory_root.join("profile.md"), "# Old Profile").unwrap();

        let audit = run_audit(dir.path()).unwrap();
        let profile_entry = audit
            .legacy_files_as_evidence
            .iter()
            .find(|e| e.path == "memory/profile.md")
            .unwrap();
        assert!(profile_entry.exists);
        assert!(profile_entry.is_evidence_only);
    }
}
