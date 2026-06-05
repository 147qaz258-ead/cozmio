//! Durable compression job records.
//!
//! A compression job is a durable unit of work that survives app restarts.
//! When the model is busy, returns 502, or produces only thinking output,
//! the job enters a waiting/retry state rather than being lost.
//!
//! Job records are persisted under `memory/runs/digestion/jobs/<date>/<job-id>.json`.
//!
//! Anchor: `docs/superpowers/plans/2026-06-02-stage1-12b-model-arbitration-and-time-segmented-compression-backlog-plan.md` RP-4

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Status of a compression job.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CompressionJobStatus {
    /// Job created, waiting to be picked up.
    Queued,
    /// Waiting for a model slot (coordinator busy).
    WaitingModelSlot,
    /// Model call in progress.
    RunningModel,
    /// Model returned thinking-only, needs finalize call.
    NeedsFinalize,
    /// Writing Gold chunk and downstream artifacts.
    WritingGold,
    /// All artifacts written successfully.
    Completed,
    /// Model call failed, will retry.
    FailedWaitingRetry,
}

impl std::fmt::Display for CompressionJobStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CompressionJobStatus::Queued => write!(f, "queued"),
            CompressionJobStatus::WaitingModelSlot => write!(f, "waiting_model_slot"),
            CompressionJobStatus::RunningModel => write!(f, "running_model"),
            CompressionJobStatus::NeedsFinalize => write!(f, "needs_finalize"),
            CompressionJobStatus::WritingGold => write!(f, "writing_gold"),
            CompressionJobStatus::Completed => write!(f, "completed"),
            CompressionJobStatus::FailedWaitingRetry => write!(f, "failed_waiting_retry"),
        }
    }
}

/// Durable compression job record.
///
/// Survives app restarts. Tracks the full lifecycle of a compression
/// attempt from segment selection through Gold chunk writing.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompressionJobRecord {
    pub job_id: String,
    pub source_kind: String,
    pub date: String,
    pub segment_id: String,
    pub segment_path: String,
    pub status: CompressionJobStatus,
    pub created_at: String,
    pub updated_at: String,
    pub model_wait_ms: Option<u64>,
    pub model_run_ms: Option<u64>,
    pub prompt_tokens: Option<u64>,
    pub completion_tokens: Option<u64>,
    pub content_chars: Option<u64>,
    pub thinking_chars: Option<u64>,
    pub error_layer: Option<String>,
    pub error_message: Option<String>,
    pub chunk_id: Option<String>,
}

/// Create a new compression job record in queued state.
pub fn create_job(
    jobs_dir: &Path,
    source_kind: &str,
    date: &str,
    segment_id: &str,
    segment_path: &str,
) -> Result<CompressionJobRecord, String> {
    let job_id = format!("job-{}", ulid::Ulid::new());
    let now = chrono::Utc::now().to_rfc3339();

    let record = CompressionJobRecord {
        job_id: job_id.clone(),
        source_kind: source_kind.to_string(),
        date: date.to_string(),
        segment_id: segment_id.to_string(),
        segment_path: segment_path.to_string(),
        status: CompressionJobStatus::Queued,
        created_at: now.clone(),
        updated_at: now,
        model_wait_ms: None,
        model_run_ms: None,
        prompt_tokens: None,
        completion_tokens: None,
        content_chars: None,
        thinking_chars: None,
        error_layer: None,
        error_message: None,
        chunk_id: None,
    };

    save_job(jobs_dir, date, &record)?;
    Ok(record)
}

/// Update a job's status and optional fields.
pub fn update_job_status(
    jobs_dir: &Path,
    date: &str,
    job_id: &str,
    status: CompressionJobStatus,
    updates: JobUpdates,
) -> Result<(), String> {
    let job_path = job_path(jobs_dir, date, job_id);
    let mut record = load_job(&job_path)?;

    record.status = status;
    record.updated_at = chrono::Utc::now().to_rfc3339();

    if let Some(model_wait_ms) = updates.model_wait_ms {
        record.model_wait_ms = Some(model_wait_ms);
    }
    if let Some(model_run_ms) = updates.model_run_ms {
        record.model_run_ms = Some(model_run_ms);
    }
    if let Some(prompt_tokens) = updates.prompt_tokens {
        record.prompt_tokens = Some(prompt_tokens);
    }
    if let Some(completion_tokens) = updates.completion_tokens {
        record.completion_tokens = Some(completion_tokens);
    }
    if let Some(content_chars) = updates.content_chars {
        record.content_chars = Some(content_chars);
    }
    if let Some(thinking_chars) = updates.thinking_chars {
        record.thinking_chars = Some(thinking_chars);
    }
    if let Some(error_layer) = updates.error_layer {
        record.error_layer = Some(error_layer);
    }
    if let Some(error_message) = updates.error_message {
        record.error_message = Some(error_message);
    }
    if let Some(chunk_id) = updates.chunk_id {
        record.chunk_id = Some(chunk_id);
    }

    save_job(jobs_dir, date, &record)
}

/// Partial updates for a job record.
#[derive(Debug, Default)]
pub struct JobUpdates {
    pub model_wait_ms: Option<u64>,
    pub model_run_ms: Option<u64>,
    pub prompt_tokens: Option<u64>,
    pub completion_tokens: Option<u64>,
    pub content_chars: Option<u64>,
    pub thinking_chars: Option<u64>,
    pub error_layer: Option<String>,
    pub error_message: Option<String>,
    pub chunk_id: Option<String>,
}

/// Load a job record from disk.
pub fn load_job(job_path: &Path) -> Result<CompressionJobRecord, String> {
    let content = std::fs::read_to_string(job_path)
        .map_err(|e| format!("read job record failed: {e}"))?;
    serde_json::from_str(&content)
        .map_err(|e| format!("parse job record failed: {e}"))
}

/// Save a job record to disk. Atomic write via tmp+rename.
pub fn save_job(
    jobs_dir: &Path,
    date: &str,
    record: &CompressionJobRecord,
) -> Result<(), String> {
    let date_dir = jobs_dir.join(date);
    std::fs::create_dir_all(&date_dir)
        .map_err(|e| format!("create jobs date dir failed: {e}"))?;

    let path = date_dir.join(format!("{}.json", record.job_id));
    let json = serde_json::to_string_pretty(record)
        .map_err(|e| format!("serialize job record failed: {e}"))?;
    let tmp_path = path.with_extension("json.tmp");
    std::fs::write(&tmp_path, &json)
        .map_err(|e| format!("write job record tmp failed: {e}"))?;
    std::fs::rename(&tmp_path, &path)
        .map_err(|e| format!("rename job record failed: {e}"))?;
    Ok(())
}

/// Compute the path to a job record file.
fn job_path(jobs_dir: &Path, date: &str, job_id: &str) -> PathBuf {
    jobs_dir.join(date).join(format!("{}.json", job_id))
}

/// List all pending (non-completed, non-terminal) jobs.
///
/// Returns jobs sorted by created_at (oldest first).
pub fn list_pending_jobs(jobs_dir: &Path) -> Result<Vec<CompressionJobRecord>, String> {
    let mut result = Vec::new();
    if !jobs_dir.exists() {
        return Ok(result);
    }

    for date_entry in
        std::fs::read_dir(jobs_dir).map_err(|e| format!("read jobs dir: {e}"))?
    {
        let date_entry = date_entry.map_err(|e| format!("read date entry: {e}"))?;
        if !date_entry.path().is_dir() {
            continue;
        }
        for job_entry in std::fs::read_dir(date_entry.path())
            .map_err(|e| format!("read job dir: {e}"))?
        {
            let job_entry = job_entry.map_err(|e| format!("read job entry: {e}"))?;
            let path = job_entry.path();
            if path.extension().map(|e| e == "json").unwrap_or(false) {
                if let Ok(record) = load_job(&path) {
                    match record.status {
                        CompressionJobStatus::Queued
                        | CompressionJobStatus::WaitingModelSlot
                        | CompressionJobStatus::RunningModel
                        | CompressionJobStatus::NeedsFinalize
                        | CompressionJobStatus::FailedWaitingRetry => {
                            result.push(record);
                        }
                        CompressionJobStatus::WritingGold
                        | CompressionJobStatus::Completed => {}
                    }
                }
            }
        }
    }

    result.sort_by(|a, b| a.created_at.cmp(&b.created_at));
    Ok(result)
}

/// Load all jobs for a given date (for audit/reporting).
pub fn list_jobs_for_date(
    jobs_dir: &Path,
    date: &str,
) -> Result<Vec<CompressionJobRecord>, String> {
    let date_dir = jobs_dir.join(date);
    if !date_dir.exists() {
        return Ok(Vec::new());
    }

    let mut result = Vec::new();
    for entry in
        std::fs::read_dir(&date_dir).map_err(|e| format!("read jobs date dir: {e}"))?
    {
        let entry = entry.map_err(|e| format!("read job entry: {e}"))?;
        let path = entry.path();
        if path.extension().map(|e| e == "json").unwrap_or(false) {
            if let Ok(record) = load_job(&path) {
                result.push(record);
            }
        }
    }

    result.sort_by(|a, b| a.created_at.cmp(&b.created_at));
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_and_load_job() {
        let dir = tempfile::tempdir().unwrap();
        let jobs_dir = dir.path().join("jobs");

        let record = create_job(
            &jobs_dir,
            "world-session",
            "2026-06-02",
            "000001",
            "/path/to/segment.md",
        )
        .unwrap();

        assert_eq!(record.status, CompressionJobStatus::Queued);
        assert_eq!(record.source_kind, "world-session");
        assert_eq!(record.segment_id, "000001");

        let loaded = load_job(&job_path(&jobs_dir, "2026-06-02", &record.job_id)).unwrap();
        assert_eq!(loaded.job_id, record.job_id);
    }

    #[test]
    fn update_job_status_transitions() {
        let dir = tempfile::tempdir().unwrap();
        let jobs_dir = dir.path().join("jobs");

        let record = create_job(
            &jobs_dir,
            "world-session",
            "2026-06-02",
            "000001",
            "/path/to/segment.md",
        )
        .unwrap();

        // Queued → WaitingModelSlot
        update_job_status(
            &jobs_dir,
            "2026-06-02",
            &record.job_id,
            CompressionJobStatus::WaitingModelSlot,
            JobUpdates::default(),
        )
        .unwrap();

        let loaded = load_job(&job_path(&jobs_dir, "2026-06-02", &record.job_id)).unwrap();
        assert_eq!(loaded.status, CompressionJobStatus::WaitingModelSlot);

        // WaitingModelSlot → RunningModel
        update_job_status(
            &jobs_dir,
            "2026-06-02",
            &record.job_id,
            CompressionJobStatus::RunningModel,
            JobUpdates {
                model_wait_ms: Some(1500),
                ..Default::default()
            },
        )
        .unwrap();

        let loaded = load_job(&job_path(&jobs_dir, "2026-06-02", &record.job_id)).unwrap();
        assert_eq!(loaded.status, CompressionJobStatus::RunningModel);
        assert_eq!(loaded.model_wait_ms, Some(1500));
    }

    #[test]
    fn list_pending_jobs_excludes_completed() {
        let dir = tempfile::tempdir().unwrap();
        let jobs_dir = dir.path().join("jobs");

        let r1 = create_job(&jobs_dir, "world-session", "2026-06-02", "000001", "p1").unwrap();
        let r2 = create_job(&jobs_dir, "world-day", "2026-06-02", "000002", "p2").unwrap();

        // Complete r1
        update_job_status(
            &jobs_dir,
            "2026-06-02",
            &r1.job_id,
            CompressionJobStatus::Completed,
            JobUpdates {
                chunk_id: Some("chunk-001".to_string()),
                ..Default::default()
            },
        )
        .unwrap();

        // Fail r2
        update_job_status(
            &jobs_dir,
            "2026-06-02",
            &r2.job_id,
            CompressionJobStatus::FailedWaitingRetry,
            JobUpdates {
                error_layer: Some("model".to_string()),
                error_message: Some("502".to_string()),
                ..Default::default()
            },
        )
        .unwrap();

        let pending = list_pending_jobs(&jobs_dir).unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].job_id, r2.job_id);
        assert_eq!(pending[0].status, CompressionJobStatus::FailedWaitingRetry);
    }

    #[test]
    fn job_status_display() {
        assert_eq!(CompressionJobStatus::Queued.to_string(), "queued");
        assert_eq!(
            CompressionJobStatus::WaitingModelSlot.to_string(),
            "waiting_model_slot"
        );
        assert_eq!(
            CompressionJobStatus::RunningModel.to_string(),
            "running_model"
        );
        assert_eq!(
            CompressionJobStatus::NeedsFinalize.to_string(),
            "needs_finalize"
        );
        assert_eq!(
            CompressionJobStatus::Completed.to_string(),
            "completed"
        );
        assert_eq!(
            CompressionJobStatus::FailedWaitingRetry.to_string(),
            "failed_waiting_retry"
        );
    }

    #[test]
    fn list_jobs_for_date_returns_all() {
        let dir = tempfile::tempdir().unwrap();
        let jobs_dir = dir.path().join("jobs");

        create_job(&jobs_dir, "world-session", "2026-06-02", "000001", "p1").unwrap();
        create_job(&jobs_dir, "world-day", "2026-06-02", "000002", "p2").unwrap();
        create_job(&jobs_dir, "world-session", "2026-06-03", "000001", "p3").unwrap();

        let day2 = list_jobs_for_date(&jobs_dir, "2026-06-02").unwrap();
        assert_eq!(day2.len(), 2);

        let day3 = list_jobs_for_date(&jobs_dir, "2026-06-03").unwrap();
        assert_eq!(day3.len(), 1);
    }
}
