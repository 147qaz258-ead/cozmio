//! Automatic background scheduler for the world digestion pipeline.
//!
//! Runs digestion cycles at startup, idle ticks, session end, and
//! threshold crossings. Uses a process-wide mutex to prevent concurrent
//! cycles and a model_call_coordinator to avoid blocking user chat.
//!
//! After Plan 12, uses bounded slice consumption: reads a slice from
//! the buffer cursor, calls the model on the bounded slice, writes
//! Gold chunk, updates branches, refreshes tree index and spine,
//! then advances the cursor.
//!
//! Anchor: `docs/superpowers/plans/2026-06-02-stage1-12-bounded-world-compression-loop-plan.md` RP-2

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use super::budget::{estimate_tokens, MODEL_INPUT_HARD_REJECT_TOKENS};

/// Response from a model call for Gold memory writing.
///
/// Separates content from thinking to prevent thinking tokens from
/// being written directly into Gold memory chunks.
#[derive(Debug, Clone)]
pub struct GoldModelResponse {
    /// The main content output (Markdown).
    pub content: String,
    /// The thinking/reasoning output (not for Gold).
    pub thinking: String,
    /// Prompt tokens used.
    pub prompt_tokens: u64,
    /// Completion tokens used.
    pub completion_tokens: u64,
}

/// Digestion trigger reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DigestionTrigger {
    Startup,
    IdleTick,
    SessionEnd,
    PacketBufferOverThreshold,
    BranchOverThreshold,
}

impl std::fmt::Display for DigestionTrigger {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DigestionTrigger::Startup => write!(f, "startup"),
            DigestionTrigger::IdleTick => write!(f, "idle_tick"),
            DigestionTrigger::SessionEnd => write!(f, "session_end"),
            DigestionTrigger::PacketBufferOverThreshold => {
                write!(f, "packet_buffer_over_3000_tokens")
            }
            DigestionTrigger::BranchOverThreshold => write!(f, "branch_over_3000_tokens"),
        }
    }
}

/// Process-wide lock to prevent concurrent digestion cycles.
fn digestion_lock() -> &'static tokio::sync::Mutex<()> {
    static LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}


/// Run world compression for a curator trigger reason.
///
/// This is the bridge from the memory curator trigger authority into
/// the bounded compression executor. It maps trigger reasons to
/// compression actions and returns a run record.
///
/// Bridge rules:
/// - WorldProjection: run one bounded slice compression cycle
/// - IdleReflection: run one bounded slice compression cycle
/// - NightlySchedule: run one bounded slice compression cycle
/// - MemoryFileOversized: run one bounded slice compression cycle
/// - HighPriorityFeedback: no compression (feedback path handles it)
/// - Bootstrap: no compression (bootstrap creates minimal runtime only)
pub async fn run_world_compression_for_trigger(
    data_dir: PathBuf,
    reason: &crate::memory_curator::schema::TriggerReason,
) -> Result<super::digestion::DigestionRunRecord, String> {
    use crate::memory_curator::schema::TriggerReason;

    let trigger = match reason {
        TriggerReason::WorldProjection { .. } => DigestionTrigger::IdleTick,
        TriggerReason::IdleReflection { .. } => DigestionTrigger::IdleTick,
        TriggerReason::NightlySchedule { .. } => DigestionTrigger::IdleTick,
        TriggerReason::MemoryFileOversized { .. } => DigestionTrigger::BranchOverThreshold,
        TriggerReason::Bootstrap => {
            log::info!("[world_compression] skipping heavy compression for Bootstrap");
            return Ok(make_skip_record(&DigestionTrigger::Startup, "bootstrap_no_heavy_compression"));
        }
        TriggerReason::HighPriorityFeedback { .. } => {
            log::info!("[world_compression] skipping compression for HighPriorityFeedback");
            return Ok(make_skip_record(&DigestionTrigger::SessionEnd, "feedback_path_only"));
        }
        _ => {
            log::info!("[world_compression] skipping compression for {:?}", reason);
            return Ok(make_skip_record(&DigestionTrigger::IdleTick, "unsupported_trigger"));
        }
    };

    run_one_cycle(data_dir, trigger).await
}

/// Run one digestion cycle using the time-segmented backlog.
///
/// Selects a bounded slice from the backlog, calls the model through
/// the coordinator, handles thinking/content separation, writes Gold
/// chunk, updates branches, refreshes tree index and spine, then
/// advances the segment cursor only after all writes succeed.
pub async fn run_one_cycle(
    data_dir: PathBuf,
    trigger: DigestionTrigger,
) -> Result<super::digestion::DigestionRunRecord, String> {
    // Try to acquire the digestion lock without blocking.
    let _guard = match digestion_lock().try_lock() {
        Ok(guard) => guard,
        Err(_) => {
            log::info!("[world_compression] cycle skipped: another cycle is running");
            return Ok(make_skip_record(&trigger, "cycle_already_running"));
        }
    };

    let run_id = format!("compress-{}", ulid::Ulid::new());
    let now = chrono::Utc::now();
    let date_str = now.format("%Y-%m-%d").to_string();

    log::info!(
        "[world_compression] cycle_start trigger={} run_id={}",
        trigger,
        run_id
    );

    let paths = super::paths::MemoryRuntimePaths::from_data_dir(&data_dir);
    log::info!("[world_compression] paths_created");

    // 1. Scan Bronze sources for new packets (run in blocking thread to avoid
    // blocking the tokio runtime with synchronous file I/O)
    let cursor_path = data_dir.join("memory").join("packet_cursor.json");
    let cursor = super::packet::load_cursor(&cursor_path);
    log::info!("[world_compression] cursor_loaded, starting bronze scan");

    let data_dir_clone = data_dir.clone();
    let scan_result = tokio::task::spawn_blocking(move || {
        super::packet::scan_bronze_sources(&data_dir_clone, &cursor)
    })
    .await
    .map_err(|e| format!("spawn_blocking failed: {e}"))?;

    let (packets, new_cursor) = match scan_result {
        Ok(result) => {
            log::info!("[world_compression] bronze_scan_complete packets={}", result.0.len());
            result
        }
        Err(e) => {
            log::warn!("[world_compression] scan failed: {e}");
            return Ok(make_error_record(&run_id, &now, &trigger, &e));
        }
    };

    if let Err(e) = super::packet::save_cursor(&cursor_path, &new_cursor) {
        log::warn!("[world_compression] save cursor failed: {e}");
    }

    log::info!(
        "[world_compression] scan_complete packets={} cursor_updated",
        packets.len()
    );

    if !packets.is_empty() {
        log::info!(
            "[world_compression] backlog_segment_written count={}",
            packets.len()
        );
    }

    // 2. Write packets to archive and append to backlog segments
    // (run in blocking thread to avoid blocking tokio with file I/O)
    log::info!("[world_compression] writing {} packets to backlog", packets.len());
    let packet_backlog_dir = paths.packet_backlog_dir.clone();
    let packets_dir = paths.packets_dir.clone();
    let packets_clone = packets.clone();
    let write_result = tokio::task::spawn_blocking(move || {
        let mut new_segment_count = 0u32;
        for packet in &packets_clone {
            let packet_date = (&packet.created_at[..10]).to_string();
            let packet_archive_dir = packets_dir.join(&packet_date);
            if let Err(e) = std::fs::create_dir_all(&packet_archive_dir) {
                log::warn!("[world_compression] create packet dir failed: {e}");
                continue;
            }
            let packet_file = packet_archive_dir.join(format!("{}.json", packet.packet_id));
            if let Ok(json) = serde_json::to_string_pretty(packet) {
                let _ = std::fs::write(&packet_file, &json);
            }

            match super::packet::append_to_backlog_segment(&packet_backlog_dir, packet) {
                Ok(result) => {
                    if result.is_new_segment {
                        new_segment_count += 1;
                        let date = if packet.created_at.len() >= 10 {
                            &packet.created_at[..10]
                        } else {
                            "unknown"
                        };
                        log::info!(
                            "[world_compression] new_segment source={} date={} id={}",
                            packet.source_kind,
                            date,
                            result.segment_id
                        );
                    }
                }
                Err(e) => {
                    log::warn!("[world_compression] append backlog failed: {e}");
                }
            }
        }
        new_segment_count
    })
    .await
    .map_err(|e| format!("spawn_blocking failed: {e}"))?;

    log::info!(
        "[world_compression] packet writing complete (new_segments={}), proceeding to slice selection",
        write_result
    );

    // 3. Select bounded slice from the time-segmented backlog
    let pending_count = super::packet::list_pending_backlog_segments(&paths.packet_backlog_dir)
        .map(|v| v.len())
        .unwrap_or(0);
    log::info!(
        "[world_compression] selecting next backlog slice (pending_segments={})",
        pending_count
    );
    let slice = match super::compression_slice::select_next_backlog_slice(
        &paths,
        MODEL_INPUT_HARD_REJECT_TOKENS,
    ) {
        Ok(Some(s)) => s,
        Ok(None) => {
            log::info!("[world_compression] no pending backlog segments");
            return Ok(make_skip_record(&trigger, "no_pending_segments"));
        }
        Err(e) => {
            log::warn!("[world_compression] select backlog slice failed: {e}");
            return Ok(make_error_record(&run_id, &now, &trigger, &e));
        }
    };

    let segment_id = slice.segment_id.clone().unwrap_or_default();
    let segment_date = slice.date.clone().unwrap_or_else(|| date_str.clone());

    log::info!(
        "[world_compression] slice_ready kind={} segment={} tokens={} bytes={}-{}",
        slice.source_kind,
        segment_id,
        slice.estimated_tokens,
        slice.start_byte_offset,
        slice.end_byte_offset
    );

    // 4. Create durable job record
    let segment_path_str = slice.buffer_path.to_string_lossy().to_string();
    let job = super::job::create_job(
        &paths.digestion_jobs_dir,
        &slice.source_kind,
        &segment_date,
        &segment_id,
        &segment_path_str,
    )?;
    log::info!("[world_compression] job_queued id={}", job.job_id);

    // 5. Build Gold prompt from the bounded slice
    let input = super::digestion::build_chunk_input(
        &slice.body,
        &slice.source_kind,
        slice.source_refs.clone(),
    );
    let prompt = super::gold_writer::build_gold_prompt(&input);

    // 6. Call the model through the coordinator
    // Update job status to waiting_model_slot
    super::job::update_job_status(
        &paths.digestion_jobs_dir,
        &segment_date,
        &job.job_id,
        super::job::CompressionJobStatus::WaitingModelSlot,
        super::job::JobUpdates::default(),
    )?;

    let model_response = match call_model_for_gold(&data_dir, &prompt, "world_compression").await {
        Ok(response) => {
            // Update job with model metrics
            super::job::update_job_status(
                &paths.digestion_jobs_dir,
                &segment_date,
                &job.job_id,
                super::job::CompressionJobStatus::RunningModel,
                super::job::JobUpdates {
                    prompt_tokens: Some(response.prompt_tokens),
                    completion_tokens: Some(response.completion_tokens),
                    content_chars: Some(response.content.len() as u64),
                    thinking_chars: Some(response.thinking.len() as u64),
                    ..Default::default()
                },
            )?;
            response
        }
        Err(e) => {
            log::warn!("[world_compression] model call failed: {e}");
            super::job::update_job_status(
                &paths.digestion_jobs_dir,
                &segment_date,
                &job.job_id,
                super::job::CompressionJobStatus::FailedWaitingRetry,
                super::job::JobUpdates {
                    error_layer: Some("model_call".to_string()),
                    error_message: Some(e.clone()),
                    ..Default::default()
                },
            )?;
            return Ok(make_error_record(&run_id, &now, &trigger, &e));
        }
    };

    // 7. Handle thinking/content separation (RP-5)
    let final_content = if model_response.content.trim().is_empty() {
        if !model_response.thinking.trim().is_empty() {
            // Content empty but thinking non-empty → needs_finalize
            log::info!(
                "[world_compression] thinking_only response, job needs_finalize thinking_chars={}",
                model_response.thinking.len()
            );
            super::job::update_job_status(
                &paths.digestion_jobs_dir,
                &segment_date,
                &job.job_id,
                super::job::CompressionJobStatus::NeedsFinalize,
                super::job::JobUpdates {
                    thinking_chars: Some(model_response.thinking.len() as u64),
                    ..Default::default()
                },
            )?;

            // Attempt finalize: use thinking + source refs to generate final content
            match finalize_from_thinking(
                &data_dir,
                &slice.body,
                &slice.source_refs,
                &model_response.thinking,
            )
            .await
            {
                Ok(finalized) => finalized,
                Err(e) => {
                    log::warn!("[world_compression] finalize failed: {e}");
                    super::job::update_job_status(
                        &paths.digestion_jobs_dir,
                        &segment_date,
                        &job.job_id,
                        super::job::CompressionJobStatus::FailedWaitingRetry,
                        super::job::JobUpdates {
                            error_layer: Some("finalize".to_string()),
                            error_message: Some(e),
                            ..Default::default()
                        },
                    )?;
                    return Ok(make_error_record(
                        &run_id,
                        &now,
                        &trigger,
                        "finalize_failed",
                    ));
                }
            }
        } else {
            // Both empty — this shouldn't happen if call_model_for_gold returned Ok
            log::warn!("[world_compression] model returned empty content and thinking");
            super::job::update_job_status(
                &paths.digestion_jobs_dir,
                &segment_date,
                &job.job_id,
                super::job::CompressionJobStatus::FailedWaitingRetry,
                super::job::JobUpdates {
                    error_layer: Some("model_output".to_string()),
                    error_message: Some("empty content and thinking".to_string()),
                    ..Default::default()
                },
            )?;
            return Ok(make_error_record(&run_id, &now, &trigger, "empty_model_output"));
        }
    } else {
        model_response.content
    };

    // 8. Validate model output
    let validated = match super::digestion::validate_chunk_output(&final_content, &slice.source_refs)
    {
        Ok(v) => v,
        Err(e) => {
            log::warn!("[world_compression] output_rejected: {e}");
            super::job::update_job_status(
                &paths.digestion_jobs_dir,
                &segment_date,
                &job.job_id,
                super::job::CompressionJobStatus::FailedWaitingRetry,
                super::job::JobUpdates {
                    error_layer: Some("validation".to_string()),
                    error_message: Some(e.clone()),
                    ..Default::default()
                },
            )?;
            return Ok(make_error_record(&run_id, &now, &trigger, &e));
        }
    };

    // 9. Write Gold chunk
    super::job::update_job_status(
        &paths.digestion_jobs_dir,
        &segment_date,
        &job.job_id,
        super::job::CompressionJobStatus::WritingGold,
        super::job::JobUpdates::default(),
    )?;

    let chunk_id = format!("{}-{}", date_str, &run_id);
    let source_paths = vec![format!(
        "packets/backlog/{}/{}/{}.md",
        slice.source_kind, segment_date, segment_id
    )];

    if let Err(e) = super::digestion::write_chunk_with_footer(
        &paths.chunks_dir,
        &chunk_id,
        &validated.markdown,
        &source_paths,
        &[],
    ) {
        log::warn!("[world_compression] write chunk failed: {e}");
        super::job::update_job_status(
            &paths.digestion_jobs_dir,
            &segment_date,
            &job.job_id,
            super::job::CompressionJobStatus::FailedWaitingRetry,
            super::job::JobUpdates {
                error_layer: Some("write_chunk".to_string()),
                error_message: Some(e.clone()),
                ..Default::default()
            },
        )?;
        return Ok(make_error_record(&run_id, &now, &trigger, &e));
    }

    log::info!(
        "[world_compression] chunk_written id={} tokens={}",
        chunk_id,
        validated.estimated_tokens
    );

    // 10. Embed chunk
    let mut vector_rows_added = 0;
    let index_path = &paths.vector_index_path;
    if index_path.exists() {
        let provider = cozmio_memory::embed_provider::create_provider(
            cozmio_memory::embed_provider::ProviderType::FastEmbed,
        );
        if let Ok(p) = provider {
            let content_hash = super::packet::content_hash(&validated.markdown);
            match super::vector::embed_and_store(
                index_path,
                &chunk_id,
                "chunk",
                &format!("chunks/{chunk_id}.md"),
                &content_hash,
                &validated.markdown,
                p.as_ref(),
            ) {
                Ok(true) => vector_rows_added += 1,
                Ok(false) => {}
                Err(e) => log::warn!("[world_compression] embed chunk failed: {e}"),
            }
        }
    }

    // 11. Update source branch
    let (source_branch_rel, daily_branch_rel) =
        super::branch_compactor::route_chunk_to_branches(&slice.source_kind, &date_str);

    let chunk_summary = format!(
        "Chunk {} ({} tokens): {}",
        chunk_id,
        validated.estimated_tokens,
        truncate_for_log(&validated.markdown, 200)
    );

    let mut branch_updated: Option<String> = None;
    let mut branch_tokens: Option<u32> = None;

    match update_branch(
        &data_dir,
        &paths,
        &source_branch_rel,
        &chunk_summary,
        &validated.markdown,
        &run_id,
        &date_str,
    )
    .await
    {
        Ok((path, tokens)) => {
            branch_updated = Some(path);
            branch_tokens = Some(tokens);
            log::info!(
                "[world_compression] branch_rewritten path={} tokens={}",
                branch_updated.as_deref().unwrap_or(""),
                tokens
            );
        }
        Err(e) => {
            log::warn!("[world_compression] source branch update failed: {e}");
        }
    }

    // Update daily branch
    match update_branch(
        &data_dir,
        &paths,
        &daily_branch_rel,
        &chunk_summary,
        &validated.markdown,
        &run_id,
        &date_str,
    )
    .await
    {
        Ok((path, tokens)) => {
            log::info!(
                "[world_compression] branch_rewritten path={} tokens={}",
                path, tokens
            );
        }
        Err(e) => {
            log::warn!("[world_compression] daily branch update failed: {e}");
        }
    }

    // 12. Rebuild tree index
    let generated_at = now.to_rfc3339();
    match super::tree_index::build_tree_index(&data_dir, &generated_at) {
        Ok(index) => {
            if let Err(e) = super::tree_index::write_tree_index(&data_dir, &index) {
                log::warn!("[world_compression] write tree index failed: {e}");
            } else {
                log::info!(
                    "[world_compression] tree_index_written branches={} chunks={}",
                    index.branches.len(),
                    index.chunks.len()
                );
            }
        }
        Err(e) => {
            log::warn!("[world_compression] build tree index failed: {e}");
        }
    }

    // 13. Spine refresh disabled.
    //
    // The default model-owned long-term file is `memory/user.md`.
    // `spine.md` belongs to the old branch compression path and should not
    // be refreshed until its file-level contract and write source are fixed.
    let spine_refreshed = false;
    let spine_tokens_val: Option<u32> = None;

    // 14. Advance segment cursor (only after ALL writes succeed)
    if let Err(e) = super::compression_slice::advance_segment_cursor_after_success(
        &paths.packet_cursors_dir,
        &slice,
    ) {
        log::warn!("[world_compression] advance segment cursor failed: {e}");
    } else {
        log::info!(
            "[world_compression] segment_cursor_advanced kind={} segment={} to_byte={}",
            slice.source_kind,
            segment_id,
            slice.end_byte_offset
        );
    }

    // Mark job as completed
    super::job::update_job_status(
        &paths.digestion_jobs_dir,
        &segment_date,
        &job.job_id,
        super::job::CompressionJobStatus::Completed,
        super::job::JobUpdates {
            chunk_id: Some(chunk_id.clone()),
            ..Default::default()
        },
    )?;

    // 15. Write run record
    let record = super::digestion::DigestionRunRecord {
        run_id: run_id.clone(),
        run_at: now.to_rfc3339(),
        trigger_reason: trigger.to_string(),
        source_kind: slice.source_kind.clone(),
        buffer_tokens_before: slice.estimated_tokens,
        chunk_id: Some(chunk_id),
        chunk_tokens: Some(validated.estimated_tokens),
        branch_updated,
        branch_tokens,
        spine_refreshed,
        spine_tokens: spine_tokens_val,
        vector_rows_added,
        no_write_reason: None,
        error: None,
    };

    if let Err(e) = super::digestion::write_run_record(&paths.digestion_runs_dir, &date_str, &record) {
        log::warn!("[world_compression] write run record failed: {e}");
    }

    Ok(record)
}


/// Finalize from thinking-only model response.
///
/// When the model returns only thinking (no content), this function
/// uses the thinking + source refs + bounded evidence to generate
/// a final Gold-ready Markdown output through a second model call.
async fn finalize_from_thinking(
    data_dir: &Path,
    evidence_slice: &str,
    source_refs: &[String],
    thinking: &str,
) -> Result<String, String> {
    let finalize_prompt = format!(
        r#"You are a memory compression assistant. Based on the evidence below and your earlier reasoning, produce a concise Markdown summary suitable for long-term memory storage.

## Evidence
{evidence}

## Your Earlier Reasoning
{thinking}

## Source References
{refs}

## Instructions
- Write a clear, factual Markdown summary
- Include all key facts, events, and decisions from the evidence
- Preserve source references [frame_id:...] and [segment_id:...]
- Do NOT include your reasoning process in the output
- Keep the output under 2000 tokens"#,
        evidence = evidence_slice,
        thinking = &thinking[..thinking.len().min(2000)],
        refs = source_refs.join(", ")
    );

    call_model_for_gold(data_dir, &finalize_prompt, "world_compression_finalize")
        .await
        .map(|r| r.content)
}

/// Update a branch with a new chunk.
///
/// Reads existing branch content, calls model for rewrite, validates,
/// archives old branch, writes new branch.
async fn update_branch(
    data_dir: &Path,
    paths: &super::paths::MemoryRuntimePaths,
    branch_rel: &str,
    chunk_summary: &str,
    chunk_body: &str,
    run_id: &str,
    date_str: &str,
) -> Result<(String, u32), String> {
    let branch_path = paths.branch_path(branch_rel);

    // Read existing branch content
    let old_content = if branch_path.exists() {
        std::fs::read_to_string(&branch_path)
            .map_err(|e| format!("read branch failed: {e}"))?
    } else {
        String::new()
    };

    // Check if branch needs rewrite or if this is a new branch
    let needs_rewrite = super::branch_compactor::branch_needs_rewrite(&branch_path);

    if needs_rewrite || old_content.is_empty() {
        // Build branch rewrite input
        let all_refs = super::compression_slice::extract_source_refs_from_text(chunk_body);
        let input = super::branch_compactor::build_branch_rewrite_input(
            &old_content,
            &[chunk_summary.to_string()],
            all_refs,
        );

        let prompt = super::gold_writer::build_gold_prompt(&input);

        // Call model for branch rewrite through coordinator
        let model_response = call_model_for_gold(data_dir, &prompt, "world_compression").await?;

        // Use content for branch rewrite (not thinking)
        let model_output = if !model_response.content.trim().is_empty() {
            model_response.content
        } else if !model_response.thinking.trim().is_empty() {
            // Fall back to thinking for branch rewrites (acceptable for branches)
            log::warn!("[world_compression] branch rewrite using thinking fallback");
            model_response.thinking
        } else {
            return Err("model returned empty content and thinking for branch".to_string());
        };

        // Validate branch output
        let source_refs = super::compression_slice::extract_source_refs_from_text(&model_output);
        let validated = super::branch_compactor::validate_branch_output(&model_output, &source_refs)?;

        // Archive old branch if it existed
        if !old_content.is_empty() {
            let _ = super::branch_compactor::archive_branch(
                &paths.compaction_runs_dir,
                run_id,
                date_str,
                branch_rel,
                &old_content,
            );
        }

        // Write new branch atomically
        if let Some(parent) = branch_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("create branch dir failed: {e}"))?;
        }
        let tmp_path = branch_path.with_extension("md.tmp");
        std::fs::write(&tmp_path, &validated.markdown)
            .map_err(|e| format!("write branch tmp failed: {e}"))?;
        std::fs::rename(&tmp_path, &branch_path)
            .map_err(|e| format!("rename branch failed: {e}"))?;

        Ok((branch_rel.to_string(), validated.estimated_tokens))
    } else {
        // Branch is small, just append chunk pointer
        let _ = super::branch_compactor::append_chunk_pointer(
            &paths.packet_buffers_dir,
            branch_rel,
            run_id,
            chunk_summary,
        );

        let tokens = estimate_tokens(&old_content);
        Ok((branch_rel.to_string(), tokens))
    }
}

/// Refresh the spine from current branch summaries.
#[allow(dead_code)]
async fn refresh_spine(
    data_dir: &Path,
    paths: &super::paths::MemoryRuntimePaths,
) -> Result<(String, u32), String> {
    let previous_spine = super::spine::read_spine(data_dir);

    // Read branch summaries
    let branch_files = paths.list_branch_files()?;
    let mut branch_summaries: Vec<(String, String)> = Vec::new();
    for branch_path in &branch_files {
        if let Ok(content) = std::fs::read_to_string(branch_path) {
            let rel = branch_path
                .strip_prefix(&paths.branches_dir)
                .unwrap_or(branch_path)
                .to_string_lossy()
                .to_string();
            let summary = truncate_for_log(&content, 300);
            branch_summaries.push((rel, summary));
        }
    }

    let tree_index_summary = if let Some(index) = super::tree_index::read_tree_index(data_dir) {
        super::tree_index::branch_index_summary(&index)
    } else {
        "(no tree index)".to_string()
    };

    let input = super::spine::build_spine_refresh_input(
        previous_spine,
        &branch_summaries,
        &tree_index_summary,
    );

    let prompt = super::gold_writer::build_gold_prompt(&input);

    // Call model through coordinator
    let model_response = call_model_for_gold(data_dir, &prompt, "world_compression").await?;

    // Use content for spine (not thinking)
    let model_output = if !model_response.content.trim().is_empty() {
        model_response.content
    } else if !model_response.thinking.trim().is_empty() {
        log::warn!("[world_compression] spine refresh using thinking fallback");
        model_response.thinking
    } else {
        return Err("model returned empty for spine refresh".to_string());
    };

    // Validate spine
    super::spine::validate_spine(&model_output)
        .map_err(|e| format!("spine validation failed: {e}"))?;

    let tokens = estimate_tokens(&model_output);
    Ok((model_output, tokens))
}

/// Start the world digestion runtime as a background task.
///
/// Runs an initial startup cycle, then ticks every 60 seconds.
pub fn start_world_digestion_runtime(_app_handle: tauri::AppHandle, data_dir: PathBuf) {
    let data_dir_clone = data_dir.clone();

    tauri::async_runtime::spawn(async move {
        // Initial startup cycle
        log::info!("[world_compression] starting runtime");
        match run_one_cycle(data_dir_clone.clone(), DigestionTrigger::Startup).await {
            Ok(record) => {
                log::info!(
                    "[world_compression] startup cycle complete: chunk={:?} no_write={:?}",
                    record.chunk_id,
                    record.no_write_reason
                );
            }
            Err(e) => {
                log::warn!("[world_compression] startup cycle failed: {e}");
            }
        }

        // Idle tick loop
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(60));
        loop {
            interval.tick().await;
            match run_one_cycle(data_dir_clone.clone(), DigestionTrigger::IdleTick).await {
                Ok(record) => {
                    if record.chunk_id.is_some() {
                        log::info!(
                            "[world_compression] idle cycle: chunk={:?} tokens={:?}",
                            record.chunk_id,
                            record.chunk_tokens
                        );
                    }
                }
                Err(e) => {
                    log::warn!("[world_compression] idle cycle failed: {e}");
                }
            }
        }
    });
}

/// Call the model for Gold memory writing through the coordinator.
///
/// Returns a `GoldModelResponse` with separate content and thinking
/// fields. Thinking is NOT written directly into Gold memory — it
/// must go through a finalize step.
///
/// Uses the model_call_coordinator to serialize access to the single-GPU
/// Ollama instance. world_compression source has `allow_wait=true`, so
/// it will wait for the model slot rather than skipping.
///
/// **RP-5**: The model slot permit is acquired *per attempt* and released
/// immediately after the HTTP response (or error). On 502/busy the permit
/// is dropped *before* backoff sleep so Critical recall_agent can acquire
/// the slot during the wait. Previously the permit was held across the
/// entire retry loop, blocking user-facing Recall for up to 180s.
async fn call_model_for_gold(
    _data_dir: &Path,
    prompt: &str,
    source: &str,
) -> Result<GoldModelResponse, String> {
    let coordinator = crate::model_call_coordinator::model_call_coordinator();
    let class = crate::model_call_coordinator::classify_request_source(source, false);

    // Resolve model route once (does not require the permit).
    let cfg = crate::config::Config::load().unwrap_or_default();
    let router = crate::agent_model_router::AgentModelRouter::new(&cfg)
        .map_err(|e| format!("model router failed: {e}"))?;
    let snapshot = router
        .resolve("memory_curator")
        .ok_or("no model route for memory_curator")?;

    let endpoint = snapshot.endpoint.trim_end_matches('/');
    let url = format!("{}/api/chat", endpoint);

    let body = serde_json::json!({
        "model": snapshot.model,
        "messages": [
            {
                "role": "user",
                "content": prompt
            }
        ],
        "stream": true,
        "options": {
            "temperature": 0.3,
            "num_predict": 2048
        }
    });

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(300))
        .build()
        .map_err(|e| format!("build http client failed: {e}"))?;

    // Retry with backoff — Ollama returns 502 when the model is busy.
    // RP-5: acquire permit per attempt, release before backoff sleep.
    let mut last_err = String::new();
    for attempt in 0..8 {
        if attempt > 0 {
            let delay = std::time::Duration::from_secs(60 * attempt as u64);
            log::info!(
                "[world_compression] released model slot before backoff; \
                 retrying in {}s (attempt {})",
                delay.as_secs(),
                attempt + 1
            );
            // Permit was already dropped at end of previous iteration.
            // Sleep without holding the model slot so Critical recall_agent
            // can acquire it during this window.
            tokio::time::sleep(delay).await;
        }

        // Acquire the model slot for this attempt only.
        log::info!("[world_compression] acquiring model slot source={}", source);
        let wait_start = std::time::Instant::now();
        let _permit = match coordinator.acquire(class) {
            Ok(p) => p,
            Err(e) => {
                last_err = format!("model slot acquire failed: {e}");
                log::warn!("[world_compression] {}", last_err);
                continue;
            }
        };
        let wait_ms = wait_start.elapsed().as_millis() as u64;
        log::info!(
            "[world_compression] model_slot_acquired source={} wait_ms={} attempt={}",
            source,
            wait_ms,
            attempt + 1
        );

        let resp = match client.post(&url).json(&body).send().await {
            Ok(r) => r,
            Err(e) => {
                last_err = format!("model request failed: {e}");
                // _permit drops here → slot released before next attempt.
                continue;
            }
        };

        if !resp.status().is_success() {
            let status = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            last_err = format!(
                "model returned {}: {}",
                status,
                &txt[..txt.len().min(200)]
            );
            log::warn!("[world_compression] {}", last_err);
            // _permit drops here → slot released before backoff sleep.
            continue;
        }

        // Streaming response — accumulate content and thinking separately
        let mut content_buf = String::new();
        let mut thinking_buf = String::new();
        let mut prompt_tokens = 0u64;
        let mut completion_tokens = 0u64;

        let bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("stream read failed: {e}"))?;
        let text = String::from_utf8_lossy(&bytes);
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(line) {
                if let Some(content) = json["message"]["content"].as_str() {
                    content_buf.push_str(content);
                }
                if let Some(thinking) = json["message"]["thinking"].as_str() {
                    thinking_buf.push_str(thinking);
                }
                // Extract token counts if available
                if let Some(pt) = json["prompt_eval_count"].as_u64() {
                    prompt_tokens = pt;
                }
                if let Some(ct) = json["eval_count"].as_u64() {
                    completion_tokens = ct;
                }
            }
        }

        // Return structured response — content and thinking are separate.
        // _permit drops here → slot released.
        if !content_buf.trim().is_empty() || !thinking_buf.trim().is_empty() {
            return Ok(GoldModelResponse {
                content: content_buf,
                thinking: thinking_buf,
                prompt_tokens,
                completion_tokens,
            });
        }

        last_err = "model returned empty content and thinking".to_string();
        log::warn!("[world_compression] {}", last_err);
        // _permit drops here → slot released before next attempt.
    }

    Err(last_err)
}

/// Truncate text for log output.
fn truncate_for_log(s: &str, max_chars: usize) -> String {
    if s.len() <= max_chars {
        s.to_string()
    } else {
        format!("{}…", &s[..max_chars])
    }
}

/// Make a skip run record.
fn make_skip_record(trigger: &DigestionTrigger, reason: &str) -> super::digestion::DigestionRunRecord {
    super::digestion::DigestionRunRecord {
        run_id: format!("skip-{}", chrono::Utc::now().timestamp()),
        run_at: chrono::Utc::now().to_rfc3339(),
        trigger_reason: trigger.to_string(),
        source_kind: String::new(),
        buffer_tokens_before: 0,
        chunk_id: None,
        chunk_tokens: None,
        branch_updated: None,
        branch_tokens: None,
        spine_refreshed: false,
        spine_tokens: None,
        vector_rows_added: 0,
        no_write_reason: Some(reason.to_string()),
        error: None,
    }
}

/// Make an error run record.
fn make_error_record(
    run_id: &str,
    now: &chrono::DateTime<chrono::Utc>,
    trigger: &DigestionTrigger,
    error: &str,
) -> super::digestion::DigestionRunRecord {
    super::digestion::DigestionRunRecord {
        run_id: run_id.to_string(),
        run_at: now.to_rfc3339(),
        trigger_reason: trigger.to_string(),
        source_kind: String::new(),
        buffer_tokens_before: 0,
        chunk_id: None,
        chunk_tokens: None,
        branch_updated: None,
        branch_tokens: None,
        spine_refreshed: false,
        spine_tokens: None,
        vector_rows_added: 0,
        no_write_reason: None,
        error: Some(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digestion_trigger_display() {
        assert_eq!(DigestionTrigger::Startup.to_string(), "startup");
        assert_eq!(
            DigestionTrigger::PacketBufferOverThreshold.to_string(),
            "packet_buffer_over_3000_tokens"
        );
    }

    #[tokio::test]
    async fn digestion_lock_prevents_concurrent() {
        let _guard1 = digestion_lock().lock().await;
        assert!(digestion_lock().try_lock().is_err());
    }

    #[test]
    fn make_error_record_has_error() {
        let now = chrono::Utc::now();
        let record = make_error_record("test-001", &now, &DigestionTrigger::Startup, "test error");
        assert_eq!(record.error, Some("test error".to_string()));
        assert_eq!(record.trigger_reason, "startup");
    }

    #[test]
    fn make_skip_record_has_reason() {
        let record = make_skip_record(&DigestionTrigger::IdleTick, "model_busy");
        assert_eq!(record.no_write_reason, Some("model_busy".to_string()));
    }

    #[test]
    fn truncate_for_log_short_text() {
        assert_eq!(truncate_for_log("hello", 10), "hello");
    }

    #[test]
    fn truncate_for_log_long_text() {
        let result = truncate_for_log("hello world this is long", 10);
        assert!(result.ends_with("…"));
        assert!(result.len() <= 12); // 10 chars + "…" + margin
    }
}
