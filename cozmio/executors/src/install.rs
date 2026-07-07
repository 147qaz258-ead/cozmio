pub use super::types::{
    ExecutorInstallJob, ExecutorInstallManifest, ExecutorInstallUserConfirmation,
};

use super::catalog;
use super::discovery::now_ms;
use super::events::executor_data_root;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

static INSTALL_JOBS: OnceLock<Mutex<BTreeMap<String, ExecutorInstallJob>>> = OnceLock::new();

fn jobs() -> &'static Mutex<BTreeMap<String, ExecutorInstallJob>> {
    INSTALL_JOBS.get_or_init(|| Mutex::new(BTreeMap::new()))
}

pub fn manifest_for_adapter(adapter_id: &str) -> Option<ExecutorInstallManifest> {
    catalog::built_in_catalog()
        .into_iter()
        .find(|entry| entry.adapter_id == adapter_id)
        .map(|entry| ExecutorInstallManifest {
            adapter_id: entry.adapter_id.clone(),
            source_kind: entry.official_source.source_kind,
            source_url: Some(entry.official_source.source_ref),
            publisher: Some(entry.publisher),
            license: Some(entry.license_ref),
            version: None,
            expected_hash: None,
            execution_policy: if entry.official_source.verified {
                String::from("requires_user_confirm")
            } else {
                String::from("blocked_unverified_hash")
            },
            command_preview: entry
                .install_methods
                .first()
                .and_then(|method| method.command_preview.as_ref())
                .map(|parts| parts.join(" ")),
            requires_admin: false,
            install_root: None,
        })
}

pub fn create_install_job(adapter_id: &str) -> Result<ExecutorInstallJob, String> {
    let manifest = manifest_for_adapter(adapter_id)
        .ok_or_else(|| format!("No install manifest is registered for adapter {adapter_id}"))?;
    let now = now_ms();
    let job_id = format!("{adapter_id}-{now}");
    let job_log_ref = install_job_json_path(&job_id)
        .to_string_lossy()
        .into_owned();
    let job = ExecutorInstallJob {
        job_id: job_id.clone(),
        adapter_id: adapter_id.to_string(),
        phase: String::from("awaiting_user_confirm"),
        source_kind: manifest.source_kind.clone(),
        source_url: manifest.source_url.clone(),
        publisher: manifest.publisher.clone(),
        license: manifest.license.clone(),
        version: manifest.version.clone(),
        expected_hash: manifest.expected_hash.clone(),
        command_preview: manifest.command_preview.clone(),
        requires_admin: manifest.requires_admin,
        install_root: manifest.install_root.clone(),
        user_confirmation: None,
        logs: vec![String::from(
            "created install job; awaiting user confirmation",
        )],
        policy_status: String::from("awaiting_user_confirm"),
        policy_reason: None,
        created_at_ms: now,
        updated_at_ms: now,
        manifest,
        job_log_ref: Some(job_log_ref),
    };
    write_job_to_disk(&job)?;
    let mut guard = jobs()
        .lock()
        .map_err(|_| String::from("executor install job store lock poisoned"))?;
    guard.insert(job_id, job.clone());
    Ok(job)
}

pub fn confirm_install_job(job_id: &str) -> Result<ExecutorInstallJob, String> {
    let mut job = read_install_job(job_id)?
        .ok_or_else(|| format!("executor install job {job_id} was not found"))?;
    if job.phase == "cancelled" {
        return Ok(job);
    }
    let now = now_ms();
    job.updated_at_ms = now;
    job.user_confirmation = Some(ExecutorInstallUserConfirmation {
        confirmed_at_ms: now,
        confirmation_kind: String::from("explicit_user_confirm"),
    });
    job.logs.push(String::from("user confirmation recorded"));

    let policy = validate_execution_policy(&job);
    match policy {
        Ok(()) => {
            job.phase = String::from("completed");
            job.policy_status = String::from("allowed_dry_run_manual");
            job.policy_reason = Some(String::from(
                "manual/dry-run installer did not download or execute external binaries",
            ));
            job.logs.push(String::from(
                "manual/dry-run install stage completed without external execution",
            ));
        }
        Err(reason) => {
            job.phase = String::from("blocked_by_policy");
            job.policy_status = String::from("blocked_by_policy");
            job.policy_reason = Some(reason.clone());
            job.logs.push(format!("blocked_by_policy: {reason}"));
        }
    }
    persist_job(job)
}

pub fn cancel_install_job(job_id: &str) -> Result<ExecutorInstallJob, String> {
    let mut job = read_install_job(job_id)?
        .ok_or_else(|| format!("executor install job {job_id} was not found"))?;
    let now = now_ms();
    job.updated_at_ms = now;
    job.phase = String::from("cancelled");
    job.policy_status = String::from("cancelled");
    job.logs.push(String::from("install job cancelled"));
    persist_job(job)
}

pub fn read_install_job(job_id: &str) -> Result<Option<ExecutorInstallJob>, String> {
    if let Some(job) = jobs()
        .lock()
        .map_err(|_| String::from("executor install job store lock poisoned"))?
        .get(job_id)
        .cloned()
    {
        return Ok(Some(job));
    }
    read_job_from_disk(job_id).map(Some).or_else(|error| {
        if error == "not_found" {
            Ok(None)
        } else {
            Err(error)
        }
    })
}

pub fn latest_install_job_for_adapter(adapter_id: &str) -> Option<ExecutorInstallJob> {
    jobs().lock().ok().and_then(|guard| {
        guard
            .values()
            .filter(|job| job.adapter_id == adapter_id)
            .max_by_key(|job| job.updated_at_ms)
            .cloned()
    })
}

pub fn list_install_jobs() -> Vec<ExecutorInstallJob> {
    let mut values = read_jobs_from_disk();
    if values.is_empty() {
        values = jobs()
            .lock()
            .map(|guard| guard.values().cloned().collect())
            .unwrap_or_default();
    }
    values
}

fn validate_execution_policy(job: &ExecutorInstallJob) -> Result<(), String> {
    if job.user_confirmation.is_none() {
        return Err(String::from("user confirmation is required"));
    }
    if job
        .source_url
        .as_deref()
        .unwrap_or_default()
        .trim()
        .is_empty()
    {
        return Err(String::from("source_url is required"));
    }
    if job
        .publisher
        .as_deref()
        .unwrap_or_default()
        .trim()
        .is_empty()
    {
        return Err(String::from("publisher is required"));
    }
    if job
        .expected_hash
        .as_deref()
        .unwrap_or_default()
        .trim()
        .is_empty()
        && job.manifest.execution_policy != "allow_manual_without_download"
    {
        return Err(String::from(
            "expected_hash is not verified; download/install execution is blocked",
        ));
    }
    Ok(())
}

fn persist_job(job: ExecutorInstallJob) -> Result<ExecutorInstallJob, String> {
    write_job_to_disk(&job)?;
    let mut guard = jobs()
        .lock()
        .map_err(|_| String::from("executor install job store lock poisoned"))?;
    guard.insert(job.job_id.clone(), job.clone());
    Ok(job)
}

fn install_job_dir(job_id: &str) -> PathBuf {
    executor_data_root().join("install_jobs").join(job_id)
}

fn install_job_json_path(job_id: &str) -> PathBuf {
    install_job_dir(job_id).join("job.json")
}

fn write_job_to_disk(job: &ExecutorInstallJob) -> Result<(), String> {
    let path = install_job_json_path(&job.job_id);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let bytes = serde_json::to_vec_pretty(job).map_err(|error| error.to_string())?;
    fs::write(path, bytes).map_err(|error| error.to_string())
}

fn read_job_from_disk(job_id: &str) -> Result<ExecutorInstallJob, String> {
    let path = install_job_json_path(job_id);
    if !path.exists() {
        return Err(String::from("not_found"));
    }
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    serde_json::from_slice(&bytes).map_err(|error| error.to_string())
}

fn read_jobs_from_disk() -> Vec<ExecutorInstallJob> {
    let root = executor_data_root().join("install_jobs");
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(_) => return Vec::new(),
    };
    entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let bytes = fs::read(entry.path().join("job.json")).ok()?;
            serde_json::from_slice::<ExecutorInstallJob>(&bytes).ok()
        })
        .collect()
}

pub fn clear_memory_cache_for_tests() {
    if let Ok(mut guard) = jobs().lock() {
        guard.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_job_create_read_cancel_confirm_policy_block() {
        let root = tempfile::tempdir().expect("temp dir");
        std::env::set_var("COZMIO_EXECUTOR_REGISTRY_ROOT", root.path());
        clear_memory_cache_for_tests();

        let job = create_install_job("openhands").expect("create job");
        assert_eq!(job.phase, "awaiting_user_confirm");
        assert!(job
            .job_log_ref
            .as_deref()
            .unwrap_or_default()
            .ends_with("job.json"));
        assert!(install_job_json_path(&job.job_id).exists());

        let read = read_install_job(&job.job_id)
            .expect("read job")
            .expect("job exists");
        assert_eq!(read.job_id, job.job_id);

        let confirmed = confirm_install_job(&job.job_id).expect("confirm job");
        assert_eq!(confirmed.phase, "blocked_by_policy");
        assert_eq!(confirmed.policy_status, "blocked_by_policy");
        assert!(confirmed.user_confirmation.is_some());

        let cancelled = cancel_install_job(&job.job_id).expect("cancel job");
        assert_eq!(cancelled.phase, "cancelled");
        std::env::remove_var("COZMIO_EXECUTOR_REGISTRY_ROOT");
    }
}
