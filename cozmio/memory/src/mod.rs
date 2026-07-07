pub mod adapters;
pub mod audit;
pub mod backlog_migration;
pub mod branch;
pub mod branch_compactor;
pub mod budget;
pub mod chat_commands;
pub mod chunk;
pub mod commands;
pub mod competition_commands;
pub mod compression_slice;
pub mod context_provider;
pub mod experience_recorder;
pub mod feedback_commands;
// RP-4: digestion module is deprecated (Silver-layer packet buffering replaced by
// direct Bronze reads). #[allow(deprecated)] suppresses intra-crate warnings;
// the module will be removed once all call sites are migrated.
#[allow(deprecated)]
pub mod digestion;
pub mod dream_loop;
pub mod gold_writer;
pub mod identity_bootstrap;
pub mod job;
pub mod memory_contract;
pub mod memory_entries_store;
pub mod memory_entry;
pub mod migration;
pub mod model_memory_files;
pub mod packet;
pub mod paths;
pub mod run_guide;
pub mod scheduler;
pub mod sleep_loop;
pub mod spine;
pub mod time_index;
pub mod tools;
pub mod tree_index;
pub mod vector;
pub mod workspace_bootstrap;

pub use adapters::{AdapterRegistry, MemorySourceAdapter};
pub use paths::MemoryRuntimePaths;
pub use workspace_bootstrap::{CapabilityManifest, CapabilityRoot};

use std::path::Path;

/// Bootstrap the memory runtime system.
///
/// Called once at app startup. Ensures canonical directories exist,
/// reads legacy files as evidence, writes the initial spine if needed,
/// and writes the runtime audit.
///
/// Does NOT delete or move any old files. Old files are treated as
/// evidence-only migration sources.
pub fn bootstrap(data_dir: &Path) -> Result<(), String> {
    let paths = MemoryRuntimePaths::from_app_paths(&crate::utils::paths::AppPaths::new(data_dir));

    // 1. Ensure canonical directories
    paths.ensure_dirs()?;

    // 1.1. Ensure memory_entries table exists (RP-1)
    if let Ok(conn) = memory_entries_store::open_entries_db(data_dir) {
        if let Err(e) = memory_entries_store::ensure_memory_entries_table(&conn) {
            log::warn!("[memory_entries] ensure table failed: {e}");
        }
    }

    // 1.1.1. RP-10: Migrate existing memory/*.md files into memory_entries
    if let Err(e) = migration::migrate_memory_files(data_dir) {
        log::warn!("[memory_runtime] migration failed: {e}");
    }

    // 1.1.2. RP-8: Register ScreenCapture adapter and run initial poll
    {
        let mut registry = adapters::AdapterRegistry::new();
        registry.register(Box::new(
            adapters::screen_capture_adapter::ScreenCaptureAdapter::new(data_dir),
        ));
        let new_entries = registry.poll_all();
        for entry in &new_entries {
            if let Err(e) = memory_entries_store::write_entry(data_dir, entry) {
                log::warn!("[memory_entries] adapter write failed: {e}");
            }
        }
        if !new_entries.is_empty() {
            log::info!(
                "[memory_entries] adapter poll wrote {} entries",
                new_entries.len()
            );
        }
    }

    // 1.2. Bootstrap World Workspace (Plan 15 RP-1+RP-2)
    // Creates minimal workspace files,
    // capability root manifest, and workspace directories.
    if let Err(e) = workspace_bootstrap::bootstrap_workspace(data_dir) {
        log::warn!("[workspace_bootstrap] bootstrap failed: {e}");
    }

    // 1.2.1. Bootstrap identity and memory contract (RP-3)
    if let Err(e) = identity_bootstrap::create_default_identity(data_dir) {
        log::warn!("[identity_bootstrap] failed: {e}");
    }
    if let Err(e) = memory_contract::create_memory_contract(data_dir) {
        log::warn!("[memory_contract] failed: {e}");
    }

    // 1.3. Build time index for today (Plan 15 RP-5)
    let today = time_index::today_date();
    match time_index::write_time_index(data_dir, &today) {
        Ok(path) => log::info!("[time_index] written: {}", path),
        Err(e) => log::warn!("[time_index] write failed: {e}"),
    }

    // 1.5. Initialize vector runtime as a default memory resource.
    // Embedding availability is recorded as a mechanical runtime fact; a
    // failed FastEmbed init must not block the rest of memory bootstrap.
    if let Err(e) = vector::init_vector_index(&paths.vector_index_path) {
        log::warn!("[memory_vector] init index failed: {e}");
    }
    // RP-6: Initialize raw world vector table for screen-memory ranges.
    if let Err(e) = vector::init_raw_world_vectors(&paths.vector_index_path) {
        log::warn!("[raw_world_vector] init table failed: {e}");
    }
    match crate::embed_provider::create_provider(
        crate::embed_provider::ProviderType::FastEmbed,
    ) {
        Ok(provider) => {
            let status = vector::VectorModelStatus {
                provider: "fastembed".to_string(),
                model: provider.model_name().to_string(),
                compiled: provider.is_compiled(),
                available: provider.is_available(),
                dimension: provider.dimension(),
                last_checked_at: chrono::Utc::now().to_rfc3339(),
            };
            if let Err(e) = vector::write_model_status(&paths.vector_model_status_path, &status) {
                log::warn!("[memory_vector] write model status failed: {e}");
            }
            log::info!(
                "[memory_vector] provider=fastembed model={} compiled={} available={} dimension={}",
                status.model,
                status.compiled,
                status.available,
                status.dimension
            );

            // RP-6: Embed recent screen-memory ranges into raw_world_vectors.
            let sm_db_path = crate::utils::paths::AppPaths::new(data_dir).perception.screen.db_path;
            if sm_db_path.exists() {
                match vector::embed_recent_screen_memory_ranges(
                    &paths.vector_index_path,
                    &sm_db_path,
                    24, // lookback 24 hours
                    provider.as_ref(),
                ) {
                    Ok(n) if n > 0 => {
                        log::info!("[raw_world_vector] embedded {} screen-memory ranges", n);
                    }
                    Ok(_) => {}
                    Err(e) => {
                        log::warn!("[raw_world_vector] embed failed: {}", e);
                    }
                }
            }
        }
        Err(e) => {
            let status = vector::VectorModelStatus {
                provider: "fastembed".to_string(),
                model: "fastembed-default".to_string(),
                compiled: true,
                available: false,
                dimension: 384,
                last_checked_at: chrono::Utc::now().to_rfc3339(),
            };
            let _ = vector::write_model_status(&paths.vector_model_status_path, &status);
            log::warn!("[memory_vector] provider init failed: {e}");
        }
    }

    // 3. Migrate legacy buffers to time-segmented backlog
    match backlog_migration::migrate_legacy_buffers(data_dir) {
        Ok(report) => {
            if report.segments_created > 0 {
                log::info!(
                    "[backlog_migration] migrated {} legacy buffers → {} segments ({} bytes)",
                    report.legacy_buffers_found,
                    report.segments_created,
                    report.total_bytes_migrated
                );
            }
        }
        Err(e) => {
            log::warn!("[backlog_migration] migration failed: {e}");
        }
    }

    // 4. Run runtime audit
    match audit::run_audit(data_dir) {
        Ok(audit) => {
            log::info!(
                "[memory_runtime] bootstrap complete: spine={} branches={} chunks={}",
                audit.spine_exists,
                audit.branch_count,
                audit.chunk_count
            );
        }
        Err(e) => {
            log::warn!("[memory_runtime] audit failed: {e}");
        }
    }

    // 5. Write runtime data contract manifests for all top-level directories
    match crate::runtime::contract::audit_runtime_root(data_dir) {
        Ok(audit_result) => {
            log::info!(
                "[runtime_data_contract] manifests written: {} dirs classified, {} unknown",
                audit_result.entries.len(),
                audit_result.unknown_dirs.len()
            );
        }
        Err(e) => {
            log::warn!("[runtime_data_contract] audit failed: {e}");
        }
    }

    Ok(())
}
