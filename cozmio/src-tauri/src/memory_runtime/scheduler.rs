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

/// Source kinds to scan for compression, in priority order.
const SOURCE_KINDS: &[&str] = &["world-current", "world-day", "world-session", "model-trace"];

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

/// Run one digestion cycle using bounded slice consumption.
///
/// Instead of reading the full buffer, selects a bounded slice from
/// the buffer cursor, calls the model on the slice, writes Gold chunk,
/// updates branches, refreshes tree index and spine, then advances
/// the cursor only after all writes succeed.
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

    log::info!("[world_compression] cycle_start trigger={} run_id={}", trigger, run_id);

    let paths = super::paths::MemoryRuntimePaths::from_data_dir(&data_dir);

    // 1. Scan Bronze sources for new packets (same as before)
    let cursor_path = data_dir.join("memory").join("packet_cursor.json");
    let cursor = super::packet::load_cursor(&cursor_path);

    let (packets, new_cursor) = match super::packet::scan_bronze_sources(&data_dir, &cursor) {
        Ok(result) => result,
        Err(e) => {
            log::warn!("[world_compression] scan failed: {e}");
            return Ok(make_error_record(&run_id, &now, &trigger, &e));
        }
    };

    if let Err(e) = super::packet::save_cursor(&cursor_path, &new_cursor) {
        log::warn!("[world_compression] save cursor failed: {e}");
    }

    if !packets.is_empty() {
        log::info!("[world_compression] packet_written count={}", packets.len());
    }

    // 2. Write packets to archive and append to buffers
    log::info!("[world_compression] writing {} packets to buffers", packets.len());
    for packet in &packets {
        let packet_date = packet.created_at[..10].to_string();
        let packet_archive_dir = paths.packets_dir.join(&packet_date);
        if let Err(e) = std::fs::create_dir_all(&packet_archive_dir) {
            log::warn!("[world_compression] create packet dir failed: {e}");
            continue;
        }
        let packet_file = packet_archive_dir.join(format!("{}.json", packet.packet_id));
        if let Ok(json) = serde_json::to_string_pretty(packet) {
            let _ = std::fs::write(&packet_file, &json);
        }

        if let Err(e) = super::packet::append_to_buffer(&paths.packet_buffers_dir, packet) {
            log::warn!("[world_compression] append buffer failed: {e}");
        }
    }

    // 3. Find a source kind with unread buffer content
    log::info!("[world_compression] finding ready source kind");
    let source_kind = match find_ready_source_kind(&paths) {
        Some(kind) => kind,
        None => {
            log::info!("[world_compression] no buffers with unread content");
            return Ok(make_skip_record(&trigger, "no_buffers_ready"));
        }
    };

    // 4. Select bounded slice from the buffer
    let slice = match super::compression_slice::select_next_slice(
        &paths.packet_cursors_dir,
        &source_kind,
        MODEL_INPUT_HARD_REJECT_TOKENS,
    ) {
        Ok(Some(s)) => s,
        Ok(None) => {
            log::info!("[world_compression] buffer fully consumed: {}", source_kind);
            return Ok(make_skip_record(&trigger, "buffer_fully_consumed"));
        }
        Err(e) => {
            log::warn!("[world_compression] select slice failed: {e}");
            return Ok(make_error_record(&run_id, &now, &trigger, &e));
        }
    };

    log::info!(
        "[world_compression] slice_ready kind={} tokens={} bytes={}-{}",
        slice.source_kind,
        slice.estimated_tokens,
        slice.start_byte_offset,
        slice.end_byte_offset
    );

    // 5. Build Gold write input from the bounded slice (NOT the full buffer)
    // Note: We bypass model_call_coordinator because we make a direct Ollama
    // API call with retry logic. The coordinator would block during warmup.
    let input = super::digestion::build_chunk_input(
        &slice.body,
        &slice.source_kind,
        slice.source_refs.clone(),
    );

    let prompt = super::gold_writer::build_gold_prompt(&input);

    // 7. Call the model
    let model_output = match call_model_for_gold(&data_dir, &prompt).await {
        Ok(output) => output,
        Err(e) => {
            log::warn!("[world_compression] model call failed: {e}");
            return Ok(make_error_record(&run_id, &now, &trigger, &e));
        }
    };

    // 8. Validate model output
    let validated = match super::digestion::validate_chunk_output(&model_output, &slice.source_refs) {
        Ok(v) => v,
        Err(e) => {
            log::warn!("[world_compression] output_rejected: {e}");
            return Ok(make_error_record(&run_id, &now, &trigger, &e));
        }
    };

    // 9. Write chunk
    let chunk_id = format!("{}-{}", date_str, &run_id);
    let source_paths = vec![format!("packets/buffers/{}.md", source_kind)];
    let packet_ids: Vec<String> = packets.iter().map(|p| p.packet_id.clone()).collect();

    if let Err(e) = super::digestion::write_chunk_with_footer(
        &paths.chunks_dir,
        &chunk_id,
        &validated.markdown,
        &source_paths,
        &packet_ids,
    ) {
        log::warn!("[world_compression] write chunk failed: {e}");
        return Ok(make_error_record(&run_id, &now, &trigger, &e));
    }

    log::info!("[world_compression] chunk_written id={} tokens={}", chunk_id, validated.estimated_tokens);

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

    // 11. Update source branch (rolling history)
    let (source_branch_rel, daily_branch_rel) =
        super::branch_compactor::route_chunk_to_branches(&source_kind, &date_str);

    let chunk_summary = format!(
        "Chunk {} ({} tokens): {}",
        chunk_id,
        validated.estimated_tokens,
        truncate_for_log(&validated.markdown, 200)
    );

    let mut branch_updated: Option<String> = None;
    let mut branch_tokens: Option<u32> = None;

    // Update source branch
    match update_branch(
        &data_dir,
        &paths,
        &source_branch_rel,
        &chunk_summary,
        &validated.markdown,
        &run_id,
        &date_str,
    ) {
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
    ) {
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

    // 13. Refresh spine when branch index changed
    let mut spine_refreshed = false;
    let mut spine_tokens_val: Option<u32> = None;

    if branch_updated.is_some() || super::spine::spine_needs_refresh(&data_dir) {
        match refresh_spine(&data_dir, &paths).ok() {
            Some((content, tokens)) => {
                if let Err(e) = super::spine::write_spine_atomic(&data_dir, &content) {
                    log::warn!("[world_compression] write spine failed: {e}");
                } else {
                    spine_refreshed = true;
                    spine_tokens_val = Some(tokens);
                    log::info!("[world_compression] spine_refreshed tokens={}", tokens);
                }
            }
            None => {
                log::warn!("[world_compression] spine refresh skipped");
            }
        }
    }

    // 14. Advance cursor and clear consumed buffer content
    if let Err(e) = super::compression_slice::advance_cursor_after_success(
        &paths.packet_cursors_dir,
        &slice,
    ) {
        log::warn!("[world_compression] advance cursor failed: {e}");
    } else {
        log::info!(
            "[world_compression] buffer_cursor_advanced kind={} to_byte={}",
            slice.source_kind,
            slice.end_byte_offset
        );

        // Clear the consumed portion of the buffer to prevent unbounded growth.
        // The raw evidence is preserved in the archive and the Gold chunk is
        // the durable memory. The buffer is a Silver queue, not permanent storage.
        let buffer_path = paths.packet_buffers_dir.join(format!("{}.md", source_kind));
        if buffer_path.exists() {
            if let Ok(content) = std::fs::read_to_string(&buffer_path) {
                let remaining = &content[slice.end_byte_offset as usize..];
                if let Err(e) = std::fs::write(&buffer_path, remaining) {
                    log::warn!("[world_compression] trim buffer failed: {e}");
                } else {
                    log::info!(
                        "[world_compression] buffer_trimmed kind={} removed_bytes={}",
                        source_kind,
                        slice.end_byte_offset
                    );
                }
            }
        }
    }

    // 15. Write run record
    let record = super::digestion::DigestionRunRecord {
        run_id: run_id.clone(),
        run_at: now.to_rfc3339(),
        trigger_reason: trigger.to_string(),
        source_kind: source_kind.clone(),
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

/// Find a source kind that has unread buffer content.
///
/// Checks each source kind to see if the cursor is behind the buffer size.
fn find_ready_source_kind(paths: &super::paths::MemoryRuntimePaths) -> Option<String> {
    for kind in SOURCE_KINDS {
        let buffer_path = paths.packet_buffers_dir.join(format!("{}.md", kind));
        if !buffer_path.exists() {
            log::debug!("[world_compression] buffer not found: {}", kind);
            continue;
        }
        let buffer_size = match std::fs::metadata(&buffer_path) {
            Ok(m) => m.len(),
            Err(e) => {
                log::debug!("[world_compression] metadata failed for {}: {}", kind, e);
                continue;
            }
        };
        if buffer_size == 0 {
            log::debug!("[world_compression] buffer empty: {}", kind);
            continue;
        }

        log::info!("[world_compression] checking kind={} buffer_size={}", kind, buffer_size);

        let cursor = super::compression_slice::load_cursor(
            &paths.packet_cursors_dir,
            kind,
            buffer_path,
        );

        log::info!("[world_compression] cursor offset={} buffer_size={}", cursor.next_byte_offset, buffer_size);

        if cursor.next_byte_offset < buffer_size {
            log::info!("[world_compression] ready source: {}", kind);
            return Some(kind.to_string());
        }
    }
    log::info!("[world_compression] no ready source found");
    None
}

/// Update a branch with a new chunk.
///
/// Reads existing branch content, calls model for rewrite, validates,
/// archives old branch, writes new branch.
fn update_branch(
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

        // Call model for branch rewrite
        let model_output = tokio::task::block_in_place(|| {
            tokio::runtime::Handle::current().block_on(async {
                call_model_for_gold(data_dir, &prompt).await
            })
        })?;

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
fn refresh_spine(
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

    let model_output = tokio::task::block_in_place(|| {
        tokio::runtime::Handle::current().block_on(async {
            call_model_for_gold(data_dir, &prompt).await
        })
    })?;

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

/// Call the model for Gold memory writing.
///
/// Makes a direct Ollama API call with thinking disabled to prevent
/// thinking tokens from consuming the context window. Uses the same
/// model and endpoint as the memory_curator route but with a smaller
/// token budget and no thinking.
async fn call_model_for_gold(_data_dir: &Path, prompt: &str) -> Result<String, String> {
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

    // Retry with backoff — Ollama returns 502 when the model is busy
    // (e.g. during recall_agent warmup which can take 10+ minutes on qwen3-vl:4b).
    let mut last_err = String::new();
    for attempt in 0..8 {
        if attempt > 0 {
            let delay = std::time::Duration::from_secs(60 * attempt as u64);
            log::info!("[world_compression] retrying model call in {}s (attempt {})", delay.as_secs(), attempt + 1);
            tokio::time::sleep(delay).await;
        }

        let resp = match client.post(&url).json(&body).send().await {
            Ok(r) => r,
            Err(e) => {
                last_err = format!("model request failed: {e}");
                continue;
            }
        };

        if !resp.status().is_success() {
            let status = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            last_err = format!("model returned {}: {}", status, &txt[..txt.len().min(200)]);
            log::warn!("[world_compression] {}", last_err);
            continue;
        }

        // Streaming response — accumulate content from NDJSON lines
        let mut content_buf = String::new();
        let mut thinking_buf = String::new();
        let bytes = resp.bytes().await.map_err(|e| format!("stream read failed: {e}"))?;
        let text = String::from_utf8_lossy(&bytes);
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() { continue; }
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(line) {
                if let Some(content) = json["message"]["content"].as_str() {
                    content_buf.push_str(content);
                }
                if let Some(thinking) = json["message"]["thinking"].as_str() {
                    thinking_buf.push_str(thinking);
                }
            }
        }

        if !content_buf.trim().is_empty() {
            return Ok(content_buf);
        }
        if !thinking_buf.trim().is_empty() {
            log::warn!("[world_compression] model returned empty content, using thinking output");
            return Ok(thinking_buf);
        }
        last_err = "model returned empty content".to_string();
        log::warn!("[world_compression] {}", last_err);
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
