//! Providers assemble context roots and entries from module-level declarations.
//!
//! This module is a pure aggregator: it collects roots and entries from
//! the module-owned `context_provider.rs` files. It does NOT own any
//! entrypoint facts — those belong to the declaring modules.
//!
//! The workspace and traces providers are temporarily placed here until
//! a dedicated module owns them (see Risk in RP-1 plan).

use std::path::Path;

use super::entry::{ContextAffordance, ContextEntry, ContextRoot};

/// Build the recall runtime context: roots and entries for the system prompt.
///
/// Returns `(roots, entries)` — roots describe top-level namespaces,
/// entries describe specific entrypoint files with affordances.
///
/// Sources:
/// - `world_projector::context_provider` — world/ roots and entries
/// - `memory_runtime::context_provider` — memory/ roots and entries
/// - workspace_bootstrap — temporary, to be migrated
/// - traces — debug/audit only
pub fn build_recall_runtime_context(
    data_dir: &Path,
    _session_id: &str,
) -> (Vec<ContextRoot>, Vec<ContextEntry>) {
    let mut roots = Vec::new();
    let mut entries = Vec::new();

    // Module-owned providers
    roots.extend(crate::world_projector::context_provider::recall_context_roots(data_dir));
    entries.extend(crate::world_projector::context_provider::recall_context_entries(data_dir));
    roots.extend(crate::memory_runtime::context_provider::recall_context_roots(data_dir));
    entries.extend(crate::memory_runtime::context_provider::recall_context_entries(data_dir));

    // Workspace provider — temporary here until project discovery owns it
    roots.push(ContextRoot {
        provider: "workspace_bootstrap",
        root_alias: "workspace".to_string(),
        read: true,
        write: true,
        resolver: "path_validation",
    });
    entries.push(ContextEntry {
        provider: "workspace_bootstrap",
        root_alias: "workspace".to_string(),
        display_path: "workspace/".to_string(),
        affordance: ContextAffordance {
            text: "当前授权工作区入口".to_string(),
        },
        read: true,
        write: true,
    });

    // Trace/audit — debug/audit only, not default Recall evidence
    roots.push(ContextRoot {
        provider: "traces",
        root_alias: "traces".to_string(),
        read: true,
        write: false,
        resolver: "path_validation",
    });
    entries.push(ContextEntry {
        provider: "traces",
        root_alias: "traces".to_string(),
        display_path: "traces/".to_string(),
        affordance: ContextAffordance {
            text: "debug/audit only，不默认作为 Recall 回答证据入口".to_string(),
        },
        read: true,
        write: false,
    });

    (roots, entries)
}
