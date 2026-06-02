pub mod audit;
pub mod branch;
pub mod branch_compactor;
pub mod budget;
pub mod chunk;
pub mod compression_slice;
pub mod digestion;
pub mod dream_loop;
pub mod gold_writer;
pub mod packet;
pub mod paths;
pub mod scheduler;
pub mod sleep_loop;
pub mod spine;
pub mod tools;
pub mod tree_index;
pub mod vector;

pub use paths::MemoryRuntimePaths;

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
    let paths = MemoryRuntimePaths::from_data_dir(data_dir);

    // 1. Ensure canonical directories
    paths.ensure_dirs()?;

    // 1.5. Initialize vector runtime as a default memory resource.
    // Embedding availability is recorded as a mechanical runtime fact; a
    // failed FastEmbed init must not block the rest of memory bootstrap.
    if let Err(e) = vector::init_vector_index(&paths.vector_index_path) {
        log::warn!("[memory_vector] init index failed: {e}");
    }
    match cozmio_memory::embed_provider::create_provider(
        cozmio_memory::embed_provider::ProviderType::FastEmbed,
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

    // 2. Read legacy files as evidence (do not fail if missing)
    let profile_evidence = std::fs::read_to_string(
        data_dir.join("memory").join("profile.md"),
    )
    .ok();

    let context_spine_evidence = std::fs::read_to_string(
        data_dir.join("memory").join("context_spine.md"),
    )
    .ok();

    // 3. Build initial spine if it doesn't exist or needs refresh
    if spine::spine_needs_refresh(data_dir) {
        let branch_index_summary = "(no branches yet — first boot)".to_string();

        let input = spine::SpineBuildInput {
            previous_spine: spine::read_spine(data_dir),
            profile_evidence,
            context_spine_evidence,
            branch_index_summary,
        };

        let content = spine::build_initial_spine(&input);

        // Validate before writing
        if let Err(e) = spine::validate_spine(&content) {
            log::warn!("[memory_runtime] spine validation failed, writing minimal: {e}");
            let minimal = "# Memory Spine\n\nFirst boot — no content yet.\n";
            spine::write_spine_atomic(data_dir, minimal)?;
        } else {
            spine::write_spine_atomic(data_dir, &content)?;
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
    match crate::runtime_data_contract::audit_runtime_root(data_dir) {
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
