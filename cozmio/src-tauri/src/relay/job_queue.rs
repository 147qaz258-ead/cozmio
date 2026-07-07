//! Durable job queue for Relay tasks.
//!
//! Each job is persisted as a JSON file under AppData/Local/cozmio/relay_jobs/.
//! The queue does NOT implement autonomous scheduling or recurrence.
//! It only provides durable persistence for manual and approved tasks.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RelayJob {
    pub job_id: String,
    pub trigger_source: JobTriggerSource,
    pub approval: Option<JobApproval>,
    pub status: JobStatus,
    pub session_id: Option<String>,
    pub artifact_path: Option<String>,
    pub cancel_event: Option<JobCancelEvent>,
    pub retry_policy: JobRetryPolicy,
    pub audit: Vec<JobAuditEntry>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum JobTriggerSource {
    Manual { user_action: String },
    Approved { approver: String, reason: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct JobApproval {
    pub approved_at_ms: i64,
    pub approval_kind: String,
    pub approver: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Queued,
    Approved,
    Running,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct JobCancelEvent {
    pub cancelled_at_ms: i64,
    pub reason: String,
    pub interrupt_sent: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct JobRetryPolicy {
    pub max_retries: u32,
    pub retry_count: u32,
    pub retry_on_failure: bool,
}

impl Default for JobRetryPolicy {
    fn default() -> Self {
        Self {
            max_retries: 0,
            retry_count: 0,
            retry_on_failure: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct JobAuditEntry {
    pub timestamp_ms: i64,
    pub event: String,
    pub detail: Option<String>,
}

fn jobs_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("relay_jobs")
}

fn job_path(data_dir: &Path, job_id: &str) -> PathBuf {
    jobs_dir(data_dir).join(format!("{}.json", job_id))
}

fn ensure_dir(dir: &Path) -> Result<(), String> {
    if !dir.exists() {
        fs::create_dir_all(dir).map_err(|e| format!("create_dir_all failed: {}", e))?;
    }
    Ok(())
}

fn read_job_from_disk(path: &Path) -> Result<RelayJob, String> {
    let data = fs::read_to_string(path).map_err(|e| format!("read failed: {}", e))?;
    serde_json::from_str(&data).map_err(|e| format!("parse failed: {}", e))
}

fn write_job_to_disk(data_dir: &Path, job: &RelayJob) -> Result<(), String> {
    let dir = jobs_dir(data_dir);
    ensure_dir(&dir)?;
    let path = job_path(data_dir, &job.job_id);
    let data = serde_json::to_string_pretty(job).map_err(|e| format!("serialize failed: {}", e))?;
    fs::write(&path, data).map_err(|e| format!("write failed: {}", e))
}

pub fn enqueue_job(data_dir: &Path, trigger: JobTriggerSource) -> Result<RelayJob, String> {
    let now_ms = now_ms();
    let job_id = format!("{}", ulid::Ulid::new());
    let mut job = RelayJob {
        job_id,
        trigger_source: trigger,
        approval: None,
        status: JobStatus::Queued,
        session_id: None,
        artifact_path: None,
        cancel_event: None,
        retry_policy: JobRetryPolicy::default(),
        audit: vec![JobAuditEntry {
            timestamp_ms: now_ms,
            event: "enqueued".to_string(),
            detail: None,
        }],
        created_at_ms: now_ms,
        updated_at_ms: now_ms,
        extra: serde_json::Map::new(),
    };
    if let JobTriggerSource::Approved { .. } = &job.trigger_source {
        job.status = JobStatus::Approved;
    }
    write_job_to_disk(data_dir, &job)?;
    Ok(job)
}

pub fn approve_job(
    data_dir: &Path,
    job_id: &str,
    approval: JobApproval,
) -> Result<RelayJob, String> {
    let path = job_path(data_dir, job_id);
    if !path.exists() {
        return Err(format!("job {} not found", job_id));
    }
    let mut job = read_job_from_disk(&path)?;
    if job.status != JobStatus::Queued {
        return Err(format!(
            "job {} is not queued (status={:?})",
            job_id, job.status
        ));
    }
    job.status = JobStatus::Approved;
    job.approval = Some(approval);
    job.updated_at_ms = now_ms();
    job.audit.push(JobAuditEntry {
        timestamp_ms: now_ms(),
        event: "approved".to_string(),
        detail: None,
    });
    write_job_to_disk(data_dir, &job)?;
    Ok(job)
}

pub fn start_job(data_dir: &Path, job_id: &str, session_id: &str) -> Result<RelayJob, String> {
    let path = job_path(data_dir, job_id);
    if !path.exists() {
        return Err(format!("job {} not found", job_id));
    }
    let mut job = read_job_from_disk(&path)?;
    if !matches!(job.status, JobStatus::Approved | JobStatus::Queued) {
        return Err(format!(
            "job {} cannot start (status={:?})",
            job_id, job.status
        ));
    }
    job.status = JobStatus::Running;
    job.session_id = Some(session_id.to_string());
    job.updated_at_ms = now_ms();
    job.audit.push(JobAuditEntry {
        timestamp_ms: now_ms(),
        event: "started".to_string(),
        detail: Some(session_id.to_string()),
    });
    write_job_to_disk(data_dir, &job)?;
    Ok(job)
}

pub fn complete_job(
    data_dir: &Path,
    job_id: &str,
    artifact_path: Option<&str>,
) -> Result<RelayJob, String> {
    let path = job_path(data_dir, job_id);
    if !path.exists() {
        return Err(format!("job {} not found", job_id));
    }
    let mut job = read_job_from_disk(&path)?;
    job.status = JobStatus::Completed;
    job.artifact_path = artifact_path.map(str::to_string);
    job.updated_at_ms = now_ms();
    job.audit.push(JobAuditEntry {
        timestamp_ms: now_ms(),
        event: "completed".to_string(),
        detail: artifact_path.map(str::to_string),
    });
    write_job_to_disk(data_dir, &job)?;
    Ok(job)
}

pub fn fail_job(data_dir: &Path, job_id: &str, error: &str) -> Result<RelayJob, String> {
    let path = job_path(data_dir, job_id);
    if !path.exists() {
        return Err(format!("job {} not found", job_id));
    }
    let mut job = read_job_from_disk(&path)?;
    if job.retry_policy.retry_on_failure
        && job.retry_policy.retry_count < job.retry_policy.max_retries
    {
        job.retry_policy.retry_count += 1;
        job.status = JobStatus::Queued;
        job.audit.push(JobAuditEntry {
            timestamp_ms: now_ms(),
            event: "retry_queued".to_string(),
            detail: Some(error.to_string()),
        });
    } else {
        job.status = JobStatus::Failed;
        job.audit.push(JobAuditEntry {
            timestamp_ms: now_ms(),
            event: "failed".to_string(),
            detail: Some(error.to_string()),
        });
    }
    job.updated_at_ms = now_ms();
    write_job_to_disk(data_dir, &job)?;
    Ok(job)
}

pub fn cancel_job(
    data_dir: &Path,
    job_id: &str,
    reason: &str,
    interrupt_sent: bool,
) -> Result<RelayJob, String> {
    let path = job_path(data_dir, job_id);
    if !path.exists() {
        return Err(format!("job {} not found", job_id));
    }
    let mut job = read_job_from_disk(&path)?;
    job.status = JobStatus::Cancelled;
    job.cancel_event = Some(JobCancelEvent {
        cancelled_at_ms: now_ms(),
        reason: reason.to_string(),
        interrupt_sent,
    });
    job.updated_at_ms = now_ms();
    job.audit.push(JobAuditEntry {
        timestamp_ms: now_ms(),
        event: "cancelled".to_string(),
        detail: Some(reason.to_string()),
    });
    write_job_to_disk(data_dir, &job)?;
    Ok(job)
}

pub fn list_jobs(data_dir: &Path) -> Vec<RelayJob> {
    let dir = jobs_dir(data_dir);
    if !dir.exists() {
        return Vec::new();
    }
    let mut jobs = Vec::new();
    let entries = match fs::read_dir(&dir) {
        Ok(e) => e,
        Err(_) => return jobs,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("json") {
            if let Ok(job) = read_job_from_disk(&path) {
                jobs.push(job);
            }
        }
    }
    jobs.sort_by(|a, b| b.created_at_ms.cmp(&a.created_at_ms));
    jobs
}

pub fn read_job(data_dir: &Path, job_id: &str) -> Result<Option<RelayJob>, String> {
    let path = job_path(data_dir, job_id);
    if !path.exists() {
        return Ok(None);
    }
    Ok(Some(read_job_from_disk(&path)?))
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tmp_dir() -> PathBuf {
        std::env::temp_dir().join(format!("cozmio_job_queue_test_{}", std::process::id()))
    }

    #[test]
    fn enqueue_and_read() {
        let dir = tmp_dir();
        let _ = fs::remove_dir_all(&dir);
        let job = enqueue_job(
            &dir,
            JobTriggerSource::Manual {
                user_action: "test".into(),
            },
        )
        .expect("enqueue");
        assert_eq!(job.status, JobStatus::Queued);
        assert!(job.audit.iter().any(|a| a.event == "enqueued"));
        let read = read_job(&dir, &job.job_id).expect("read");
        assert!(read.is_some());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn approve_and_start() {
        let dir = tmp_dir();
        let _ = fs::remove_dir_all(&dir);
        let job = enqueue_job(
            &dir,
            JobTriggerSource::Manual {
                user_action: "test".into(),
            },
        )
        .expect("enqueue");
        let approved = approve_job(
            &dir,
            &job.job_id,
            JobApproval {
                approved_at_ms: now_ms(),
                approval_kind: "manual".into(),
                approver: "user".into(),
            },
        )
        .expect("approve");
        assert_eq!(approved.status, JobStatus::Approved);
        let started = start_job(&dir, &job.job_id, "session-1").expect("start");
        assert_eq!(started.status, JobStatus::Running);
        assert_eq!(started.session_id.as_deref(), Some("session-1"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn complete_and_cancel() {
        let dir = tmp_dir();
        let _ = fs::remove_dir_all(&dir);
        let job = enqueue_job(
            &dir,
            JobTriggerSource::Approved {
                approver: "user".into(),
                reason: "test".into(),
            },
        )
        .expect("enqueue");
        let _ = start_job(&dir, &job.job_id, "session-2").expect("start");
        let completed =
            complete_job(&dir, &job.job_id, Some("/tmp/artifact.txt")).expect("complete");
        assert_eq!(completed.status, JobStatus::Completed);
        assert_eq!(
            completed.artifact_path.as_deref(),
            Some("/tmp/artifact.txt")
        );
        let job2 = enqueue_job(
            &dir,
            JobTriggerSource::Manual {
                user_action: "cancel-test".into(),
            },
        )
        .expect("enqueue2");
        let cancelled = cancel_job(&dir, &job2.job_id, "user abort", true).expect("cancel");
        assert_eq!(cancelled.status, JobStatus::Cancelled);
        assert!(cancelled.cancel_event.is_some());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn fail_with_retry() {
        let dir = tmp_dir();
        let _ = fs::remove_dir_all(&dir);
        let mut job = enqueue_job(
            &dir,
            JobTriggerSource::Manual {
                user_action: "retry-test".into(),
            },
        )
        .expect("enqueue");
        job.retry_policy = JobRetryPolicy {
            max_retries: 1,
            retry_count: 0,
            retry_on_failure: true,
        };
        write_job_to_disk(&dir, &job).expect("write retry policy");
        let failed = fail_job(&dir, &job.job_id, "timeout").expect("fail");
        assert_eq!(failed.status, JobStatus::Queued);
        assert_eq!(failed.retry_policy.retry_count, 1);
        let failed2 = fail_job(&dir, &job.job_id, "timeout2").expect("fail2");
        assert_eq!(failed2.status, JobStatus::Failed);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_jobs_returns_all() {
        let dir = tmp_dir();
        let _ = fs::remove_dir_all(&dir);
        let _ = enqueue_job(
            &dir,
            JobTriggerSource::Manual {
                user_action: "a".into(),
            },
        )
        .expect("enq");
        let _ = enqueue_job(
            &dir,
            JobTriggerSource::Manual {
                user_action: "b".into(),
            },
        )
        .expect("enq");
        let jobs = list_jobs(&dir);
        assert_eq!(jobs.len(), 2);
        let _ = fs::remove_dir_all(&dir);
    }
}
