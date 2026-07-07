use crate::runtime::startup_report::{
    RuntimeAgentSurfaceReport, RuntimeMigrationReadiness, RuntimeMigrationUnitReport,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub(crate) fn agent_surface_reports(
    service_state: &BTreeMap<String, String>,
    data_root: &Path,
) -> Vec<RuntimeAgentSurfaceReport> {
    vec![
        RuntimeAgentSurfaceReport {
            id: "assistant.recall".to_string(),
            label: "Main agent loop (crate: cozmio_recall)".to_string(),
            start_mode:
                "On demand through recall_start_session / recall_send_message legacy commands."
                    .to_string(),
            service_ref: None,
            service_state: None,
            context_entry: "cozmio/recall/src/reactor_context.rs + cozmio/recall/src/prompts/system.md".to_string(),
            tool_entry: "cozmio/recall/src/api_tool_registry.rs and cozmio/tools/src/registry.rs".to_string(),
            data_refs: paths(data_root, &["sessions", "output", "memory/recall/traces"]),
            notes: "Historical name is recall. This surface is the chat/main-loop harness, not the skill or memory owner; skill lookup and usage are runtime-injected bridges.".to_string(),
        },
        RuntimeAgentSurfaceReport {
            id: "cozmio.query_loop".to_string(),
            label: "Query HTTP/API facade (crate: cozmio_query)".to_string(),
            start_mode:
                "Startup service through query_descriptor; serves the local query HTTP API when running."
                    .to_string(),
            service_ref: Some("query".to_string()),
            service_state: service_state.get("query").cloned(),
            context_entry:
                "cozmio/query/src/api_server.rs; cozmio/query/src/lib.rs::query_loop is placeholder."
                    .to_string(),
            tool_entry: "cozmio/query/src/api_tools.rs + cozmio/query/src/api_tool_registry.rs".to_string(),
            data_refs: paths(data_root, &["fact_stream", "cozmio/api_endpoint", "cozmio.log"]),
            notes: "Active runtime effect is QueryApiServer over fact_stream. cozmio_query::query_loop currently returns no StreamEvent values and is not the assistant.recall runtime.".to_string(),
        },
        RuntimeAgentSurfaceReport {
            id: "memory.runtime".to_string(),
            label: "Memory bootstrap and extraction runtime".to_string(),
            start_mode: "Startup service; waits until app_running is Running.".to_string(),
            service_ref: Some("memory_runtime".to_string()),
            service_state: service_state.get("memory_runtime").cloned(),
            context_entry: "cozmio/memory/src/workspace_bootstrap.rs + cozmio/recall/src/warmup.rs".to_string(),
            tool_entry: "memory commands registered in src-tauri main invoke_handler.".to_string(),
            data_refs: paths(data_root, &["memory", "memory/recall/traces"]),
            notes: "Creates usable memory roots, then starts digestion/extraction only with an AppHandle.".to_string(),
        },
        RuntimeAgentSurfaceReport {
            id: "memory.curator".to_string(),
            label: "Background memory curator agent".to_string(),
            start_mode: "Startup service through curator_trigger.".to_string(),
            service_ref: Some("curator_trigger".to_string()),
            service_state: service_state.get("curator_trigger").cloned(),
            context_entry: "cozmio/curator/src/prompts/system.md + cozmio/curator/src/system_prompt.rs".to_string(),
            tool_entry: "cozmio/curator/src/tools.rs".to_string(),
            data_refs: paths(
                data_root,
                &["memory_curator", "memory/curator_spool", "memory/recall/traces"],
            ),
            notes: "Uses the memory_curator model route; provider/route failure is logged by startup_curator.".to_string(),
        },
        RuntimeAgentSurfaceReport {
            id: "subagent.compat".to_string(),
            label: "Subagent compatibility surface".to_string(),
            start_mode: "Library/tool surface, not an independent startup loop.".to_string(),
            service_ref: None,
            service_state: None,
            context_entry: "cozmio/subagent/src/prompt.rs".to_string(),
            tool_entry: "cozmio/subagent/src/types.rs + recall agent tool integration.".to_string(),
            data_refs: paths(data_root, &["sessions", "output"]),
            notes: "Active compatibility surface for filtered worker tools plus isolated transcript/output refs; swarm remains a separate migration unit, not active runtime.".to_string(),
        },
        RuntimeAgentSurfaceReport {
            id: "world.context".to_string(),
            label: "World projector context".to_string(),
            start_mode: "Startup service through world_projector/world_daemon/world_signal_feeder.".to_string(),
            service_ref: Some("world_projector".to_string()),
            service_state: service_state.get("world_projector").cloned(),
            context_entry: "cozmio/world/src/context_provider.rs".to_string(),
            tool_entry: "worldbench and world commands registered in src-tauri main invoke_handler.".to_string(),
            data_refs: paths(data_root, &["state", "world"]),
            notes: "Provides file-backed world evidence; it is context infrastructure, not a chat agent.".to_string(),
        },
    ]
}

pub(crate) fn migration_unit_reports(repo_root: &Path) -> Vec<RuntimeMigrationUnitReport> {
    vec![
        migration_unit(
            repo_root,
            "cozmio.query_loop",
            "cozmio/query",
            RuntimeMigrationReadiness::ActiveRustRuntime,
            "cozmio_query is compiled into src-tauri and startup_descriptors::query_descriptor starts QueryApiServer. cozmio_query::query_loop is still a placeholder that returns no StreamEvent values.",
            "Keep the HTTP/API facade visible; implement query_loop before advertising it as a model orchestration runtime.",
        ),
        migration_unit(
            repo_root,
            "cozmio.coordinator",
            "cozmio/coordinator",
            RuntimeMigrationReadiness::CompiledNoRuntimeEntrypoint,
            "cozmio_coordinator is a compiled Rust crate imported by src-tauri, but no startup descriptor, Tauri command, or resident task spawns it as an independent runtime entrypoint.",
            "Route coordinator mode through the active agent/tool surface before marking it runtime-active.",
        ),
        migration_unit(
            repo_root,
            "cozmio.curator",
            "cozmio/curator",
            RuntimeMigrationReadiness::ActiveRustRuntime,
            "Real Rust crate, registered through curator_trigger.",
            "Keep wiring visible in startup_report and fix provider/config failures when observed.",
        ),
        migration_unit(
            repo_root,
            "cozmio.executors.relay_client",
            "cozmio/executors/relay-client",
            RuntimeMigrationReadiness::ActiveRustRuntime,
            "Executor relay client package used by src-tauri relay bridge; not a top-level product module.",
            "Keep relay changes under executors unless the execution architecture is redesigned.",
        ),
        migration_unit(
            repo_root,
            "cozmio.executors.relay_engine",
            "cozmio/executors/relay-engine",
            RuntimeMigrationReadiness::ActiveRustRuntime,
            "Executor relay engine binary spawned on demand by src-tauri relay bridge.",
            "Keep relay changes under executors and expose runtime effects through relay bridge/state.",
        ),
        migration_unit(
            repo_root,
            "cozmio.swarm",
            "cozmio/swarm",
            RuntimeMigrationReadiness::WorkspacePlaceholder,
            "Cargo workspace member, but lib.rs is empty and implementation files are TypeScript migration source.",
            "Translate/adapt one backend behind a Rust API before treating it as runnable.",
        ),
        migration_unit(
            repo_root,
            "cozmio.input",
            "cozmio/input",
            RuntimeMigrationReadiness::WorkspacePlaceholder,
            "Cargo workspace member, but lib.rs is empty and implementation files are TypeScript migration source.",
            "Wire a Rust input pipeline or move TS references out of the product crate tree.",
        ),
        migration_unit(
            repo_root,
            "cozmio.messages",
            "cozmio/messages",
            RuntimeMigrationReadiness::WorkspacePlaceholder,
            "Cargo workspace member, but lib.rs is empty and implementation files are TypeScript migration source.",
            "Translate message mapping/system init before listing it as usable runtime.",
        ),
        migration_unit(
            repo_root,
            "cozmio.suggestion",
            "cozmio/suggestion",
            RuntimeMigrationReadiness::WorkspacePlaceholder,
            "Cargo workspace member, but lib.rs is empty and implementation files are TypeScript migration source.",
            "Adapt prompt suggestion/speculation as a sidecar or remove it from active layout docs.",
        ),
        migration_unit(
            repo_root,
            "cozmio.ref",
            "cozmio/ref",
            RuntimeMigrationReadiness::DeprecatedSourcePath,
            "Deprecated reference location; should not exist under the product crate tree.",
            "Keep reference sources under docs/migration/claude-code-reference only.",
        ),
        migration_unit(
            repo_root,
            "local.claude_code",
            "_local/claude-code",
            RuntimeMigrationReadiness::MigrationSource,
            "Ignored local upstream mirror for comparing Claude Code architecture.",
            "Do not import it as a product module; translate only the concrete slice being wired.",
        ),
        migration_unit(
            repo_root,
            "docs.claude_code_reference",
            "docs/migration/claude-code-reference",
            RuntimeMigrationReadiness::MigrationSource,
            "Reference-only migration source, not a runtime module.",
            "Copy from here only when translating/splitting/wiring a concrete Rust module.",
        ),
    ]
}

pub(crate) fn source_repo_root() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or(manifest_dir)
}

fn migration_unit(
    repo_root: &Path,
    id: &str,
    path: &str,
    readiness: RuntimeMigrationReadiness,
    wiring: &str,
    next_action: &str,
) -> RuntimeMigrationUnitReport {
    RuntimeMigrationUnitReport {
        id: id.to_string(),
        path: path.to_string(),
        exists_in_source_tree: repo_root.join(path).exists(),
        readiness,
        wiring: wiring.to_string(),
        next_action: next_action.to_string(),
    }
}

fn paths(data_root: &Path, refs: &[&str]) -> Vec<String> {
    refs.iter()
        .map(|item| data_root.join(item).to_string_lossy().into_owned())
        .collect()
}
