use cozmio_memory::{
    competition::backfill_candidate_embeddings,
    embed_provider::{create_provider, ProviderType},
    Database, DistillationJob, DistillationJobStore, MemoryCandidate, MemoryCandidateStore,
};
use uuid::Uuid;

use crate::config::Config;
use crate::ledger::{event_type, LedgerEvent, LedgerManager};

use super::backend::call_distillation_backend;
use super::material::{build_material_assembly, build_signal_facts, content_ref_range_metadata, is_execution_chain_event, is_user_confirmed_event};
use super::types::*;

// ---------------------------------------------------------------------------
// Memory candidate creation
// ---------------------------------------------------------------------------

/// Create a MemoryCandidate from a DistillationArtifact and metadata.
pub(crate) fn create_memory_candidate(
    artifact: &DistillationArtifact,
    source_id: &str,
    events: &[LedgerEvent],
    producer: &str,
) -> MemoryCandidate {
    // Build source_paths and source_ranges from content_refs in events
    let source_paths: Vec<String> = events
        .iter()
        .filter_map(|e| e.content_ref.as_ref())
        .map(|c| c.path_or_key.clone())
        .collect();

    let source_ranges: Vec<String> = events
        .iter()
        .filter_map(|e| e.content_ref.as_ref())
        .filter_map(content_ref_range_metadata)
        .collect();

    MemoryCandidate {
        memory_id: Uuid::new_v4().to_string(),
        created_at: chrono::Utc::now().timestamp(),
        producer: producer.to_string(),
        source_event_ids: artifact.source_event_ids.clone(),
        source_paths,
        source_ranges,
        memory_text: artifact.memory_text.clone(),
        memory_kind: artifact.memory_kind.clone(),
        signal_facts: build_signal_facts(events),
        supersedes: None,
        expires_at: None,
        status: "active".to_string(),
        embedding_ref: None,
    }
}

pub(super) fn memory_candidate_to_json(candidate: MemoryCandidate) -> serde_json::Value {
    serde_json::json!({
        "memory_id": candidate.memory_id,
        "created_at": candidate.created_at,
        "producer": candidate.producer,
        "source_event_ids": candidate.source_event_ids,
        "source_paths": candidate.source_paths,
        "source_ranges": candidate.source_ranges,
        "memory_text": candidate.memory_text,
        "memory_kind": candidate.memory_kind,
        "signal_facts": candidate.signal_facts,
        "supersedes": candidate.supersedes,
        "expires_at": candidate.expires_at,
        "status": candidate.status,
        "embedding_ref": candidate.embedding_ref,
    })
}

/// Create and insert a DistillationJob with status="started".
fn create_started_job(
    db: &Database,
    trace_id: Option<String>,
    trigger: &str,
    producer: &str,
    input_event_ids: Vec<String>,
    input_content_refs: Vec<String>,
) -> Result<DistillationJob, String> {
    let job = DistillationJob {
        job_id: Uuid::new_v4().to_string(),
        created_at: chrono::Utc::now().timestamp(),
        trigger: trigger.to_string(),
        trace_id,
        date: None,
        producer: producer.to_string(),
        input_event_ids,
        input_content_refs,
        status: "started".to_string(),
        output_artifact_ref: None,
        error_text: None,
    };

    let store = DistillationJobStore::new(db);
    store.insert_job(&job).map_err(|e| e.to_string())?;
    Ok(job)
}

/// Update DistillationJob status based on result.
fn update_job_status(
    db: &Database,
    job_id: &str,
    status: &str,
    output_artifact_ref: Option<&str>,
    error_text: Option<&str>,
) -> Result<(), String> {
    let store = DistillationJobStore::new(db);
    store
        .update_job_status(job_id, status, output_artifact_ref, error_text)
        .map_err(|e| e.to_string())?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Shared distillation job runner
// ---------------------------------------------------------------------------

/// Run a distillation job end-to-end: call backend, store candidate, update job.
///
/// This is the shared core used by both `distill_trace` and `distill_event_range`.
fn run_distillation_job(
    db: &Database,
    assembly: MaterialAssembly,
    job: DistillationJob,
    source_id: &str,
    config: &Config,
) -> Result<MemoryCandidate, String> {
    let result = call_distillation_backend(&assembly.material, config);

    match result {
        Ok(DistillationResult::Artifact(artifact)) => {
            if artifact.memory_text.trim().is_empty() {
                update_job_status(
                    db,
                    &job.job_id,
                    "failed",
                    None,
                    Some("Backend returned empty memory_text"),
                )?;
                return Err("Backend returned empty memory_text".to_string());
            }

            let candidate =
                create_memory_candidate(&artifact, source_id, &assembly.events, "distill-command");

            let store = MemoryCandidateStore::new(db);
            store.insert(&candidate).map_err(|e| e.to_string())?;

            if let Ok(provider) = create_provider(ProviderType::FastEmbed) {
                if provider.is_available() {
                    let _ = backfill_candidate_embeddings(db, provider.as_ref(), 1)
                        .map_err(|e| log::warn!("Candidate embedding backfill failed: {}", e));
                }
            }

            update_job_status(
                db,
                &job.job_id,
                "succeeded",
                Some(&candidate.memory_id),
                None,
            )?;

            Ok(candidate)
        }
        Ok(DistillationResult::Abstained { reason }) => {
            update_job_status(db, &job.job_id, "abstained", None, Some(&reason))?;
            Err(format!("Distillation backend abstained: {}", reason))
        }
        Ok(DistillationResult::Error { message }) => {
            update_job_status(db, &job.job_id, "failed", None, Some(&message))?;
            Err(format!("Distillation backend error: {}", message))
        }
        Err(e) => {
            update_job_status(db, &job.job_id, "failed", None, Some(&e))?;
            Err(format!("Failed to call distillation backend: {}", e))
        }
    }
}

// ---------------------------------------------------------------------------
// Main implementation
// ---------------------------------------------------------------------------

/// Internal implementation of distill_trace that accepts a database parameter.
///
/// Returns the created MemoryCandidate on success.
pub fn distill_trace_impl_with_db(
    ledger_manager: &LedgerManager,
    config: &Config,
    db: &Database,
    trace_id: String,
) -> Result<MemoryCandidate, String> {
    // Step 1: Query ledger for trace events
    let events = ledger_manager
        .get_trace(&trace_id)
        .map_err(|e| e.to_string())?;

    if events.is_empty() {
        return Err(format!("No events found for trace_id: {}", trace_id));
    }

    // Step 2: Extract execution chain events (filter to relevant types)
    let execution_refs: Vec<&LedgerEvent> = events
        .iter()
        .filter(|e| is_execution_chain_event(e) || is_user_confirmed_event(e))
        .collect();

    if execution_refs.is_empty() {
        return Err(format!(
            "No execution chain events found for trace_id: {}. \
             Expected events: relay_dispatched, execution_progress_received, \
             execution_result_received, execution_error_received, user_confirmed",
            trace_id
        ));
    }

    // Clone to owned Vec for passing to functions that need owned values
    let execution_events: Vec<LedgerEvent> = execution_refs.iter().map(|e| (*e).clone()).collect();

    // Step 3: Build reusable material assembly
    let assembly = build_material_assembly(&trace_id, execution_events);

    // Step 4: Create DistillationJob with status=started
    let job = create_started_job(
        db,
        Some(trace_id.clone()),
        "manual_trace",
        "distill-command",
        assembly.input_event_ids.clone(),
        assembly.input_content_refs.clone(),
    )?;

    // Step 5-9: Run distillation job (shared with distill_event_range)
    run_distillation_job(db, assembly, job, &trace_id, config)
}

/// Internal implementation of distill_trace.
///
/// Returns the created MemoryCandidate on success.
pub fn distill_trace_impl(
    ledger_manager: &LedgerManager,
    config: &Config,
    trace_id: String,
) -> Result<MemoryCandidate, String> {
    let db = super::backend::open_memory_db()?;
    distill_trace_impl_with_db(ledger_manager, config, &db, trace_id)
}

pub fn distill_event_range_impl_with_db(
    ledger_manager: &LedgerManager,
    config: &Config,
    db: &Database,
    start_timestamp: i64,
    end_timestamp: i64,
) -> Result<MemoryCandidate, String> {
    if start_timestamp > end_timestamp {
        return Err(format!(
            "Invalid event range: start_timestamp {} is after end_timestamp {}",
            start_timestamp, end_timestamp
        ));
    }

    let events = ledger_manager
        .get_by_date_range(start_timestamp, end_timestamp)
        .map_err(|e| format!("Failed to query ledger by event range: {}", e))?;

    if events.is_empty() {
        return Err(format!(
            "No events found in timestamp range {}..={}",
            start_timestamp, end_timestamp
        ));
    }

    let range_id = format!("event_range:{}-{}", start_timestamp, end_timestamp);
    let assembly = build_material_assembly(&range_id, events);

    let job = create_started_job(
        db,
        None,
        "event_range",
        "distill-command",
        assembly.input_event_ids.clone(),
        assembly.input_content_refs.clone(),
    )?;

    run_distillation_job(db, assembly, job, &range_id, config)
}

pub fn distill_event_range_impl(
    ledger_manager: &LedgerManager,
    config: &Config,
    start_timestamp: i64,
    end_timestamp: i64,
) -> Result<MemoryCandidate, String> {
    let db = super::backend::open_memory_db()?;
    distill_event_range_impl_with_db(ledger_manager, config, &db, start_timestamp, end_timestamp)
}

/// Parse a YYYY-MM-DD date string into a (start_timestamp, end_timestamp) range.
/// Returns (midnight Unix timestamp, 23:59:59 Unix timestamp) for that date.
fn parse_date_to_timestamp_range(date: &str) -> Result<(i64, i64), String> {
    use chrono::{NaiveDate, TimeZone, Utc};

    let naive_date = NaiveDate::parse_from_str(date, "%Y-%m-%d").map_err(|e| {
        format!(
            "Invalid date format '{}': {}. Expected YYYY-MM-DD.",
            date, e
        )
    })?;

    let start_datetime = naive_date.and_hms_opt(0, 0, 0).unwrap();
    let end_datetime = naive_date.and_hms_opt(23, 59, 59).unwrap();

    let start_timestamp = Utc
        .from_local_datetime(&start_datetime)
        .earliest()
        .map(|dt| dt.timestamp())
        .ok_or_else(|| format!("Failed to convert start datetime for date '{}'", date))?;

    let end_timestamp = Utc
        .from_local_datetime(&end_datetime)
        .earliest()
        .map(|dt| dt.timestamp())
        .ok_or_else(|| format!("Failed to convert end datetime for date '{}'", date))?;

    Ok((start_timestamp, end_timestamp))
}

/// Internal implementation of distill_date.
///
/// Queries the ledger for events on the given date, finds traces with terminal
/// execution result/error events, deduplicates by trace_id, and runs distill_trace
/// serially for each trace. Returns all successfully generated candidates.
pub fn distill_date_impl(
    ledger_manager: &LedgerManager,
    config: &Config,
    date: &str,
) -> Result<Vec<MemoryCandidate>, String> {
    // Step 1: Parse date and convert to timestamp range
    let (start_ts, end_ts) = parse_date_to_timestamp_range(date)?;

    // Step 2: Query ledger for events in date range
    let events = ledger_manager
        .get_by_date_range(start_ts, end_ts)
        .map_err(|e| format!("Failed to query ledger by date: {}", e))?;

    if events.is_empty() {
        return Ok(Vec::new());
    }

    // Step 3: Find traces with terminal execution events
    let trace_ids: Vec<String> = events
        .iter()
        .filter(|e| {
            e.event_type == event_type::EXECUTION_RESULT_RECEIVED
                || e.event_type == event_type::EXECUTION_ERROR_RECEIVED
        })
        .filter_map(|e| e.trace_id.clone())
        .collect();

    // Step 4: Deduplicate by trace_id
    let unique_trace_ids: Vec<String> = {
        let mut seen = std::collections::HashSet::new();
        trace_ids
            .into_iter()
            .filter(|tid| seen.insert(tid.clone()))
            .collect()
    };

    if unique_trace_ids.is_empty() {
        return Ok(Vec::new());
    }

    // Step 5: Call distill_trace serially for each trace
    let mut candidates = Vec::new();
    for trace_id in unique_trace_ids {
        let trace_id_clone = trace_id.clone();
        match distill_trace_impl(ledger_manager, config, trace_id) {
            Ok(candidate) => candidates.push(candidate),
            Err(e) => {
                // Log but continue - partial results are acceptable for batch processing
                log::warn!(
                    "distill_date: distill_trace failed for trace_id={}: {}",
                    trace_id_clone,
                    e
                );
            }
        }
    }

    Ok(candidates)
}

// ---------------------------------------------------------------------------
// get_memory_candidates - query candidates from store
// ---------------------------------------------------------------------------

/// Internal implementation of get_memory_candidates.
///
/// Queries the MemoryCandidateStore for candidates with optional status filter.
pub fn get_memory_candidates_impl(
    db: &Database,
    limit: usize,
    status: Option<&str>,
) -> Result<Vec<serde_json::Value>, String> {
    let store = MemoryCandidateStore::new(db);
    let candidates = store
        .list(limit, status)
        .map_err(|e| format!("Failed to list memory candidates: {}", e))?;

    let json_values: Vec<serde_json::Value> = candidates
        .into_iter()
        .map(|c| {
            serde_json::json!({
                "memory_id": c.memory_id,
                "created_at": c.created_at,
                "producer": c.producer,
                "source_event_ids": c.source_event_ids,
                "source_paths": c.source_paths,
                "source_ranges": c.source_ranges,
                "memory_text": c.memory_text,
                "memory_kind": c.memory_kind,
                "signal_facts": c.signal_facts,
                "supersedes": c.supersedes,
                "expires_at": c.expires_at,
                "status": c.status,
                "embedding_ref": c.embedding_ref,
            })
        })
        .collect();

    Ok(json_values)
}

// ---------------------------------------------------------------------------
// reject_memory_candidate - mark a candidate as rejected
// ---------------------------------------------------------------------------

/// Internal implementation of reject_memory_candidate.
pub fn reject_memory_candidate_impl(db: &Database, memory_id: &str) -> Result<(), String> {
    let store = MemoryCandidateStore::new(db);
    store
        .reject(memory_id)
        .map_err(|e| format!("Failed to reject memory candidate: {}", e))
}

// ---------------------------------------------------------------------------
// get_distillation_jobs - list distillation job history
// ---------------------------------------------------------------------------

/// Internal implementation of get_distillation_jobs.
///
/// Queries the DistillationJobStore for jobs ordered by created_at DESC.
pub fn get_distillation_jobs_impl(
    db: &Database,
    limit: usize,
) -> Result<Vec<serde_json::Value>, String> {
    let store = DistillationJobStore::new(db);
    let jobs = store
        .list_jobs(limit, None)
        .map_err(|e| format!("Failed to list distillation jobs: {}", e))?;

    let json_values: Vec<serde_json::Value> = jobs
        .into_iter()
        .map(|j| {
            serde_json::json!({
                "job_id": j.job_id,
                "created_at": j.created_at,
                "trigger": j.trigger,
                "trace_id": j.trace_id,
                "date": j.date,
                "producer": j.producer,
                "status": j.status,
                "error_text": j.error_text,
            })
        })
        .collect();

    Ok(json_values)
}
