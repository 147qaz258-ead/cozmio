use crate::runtime::lifecycle::{ServiceHealth, ServiceState};
use crate::runtime::startup_report::RuntimeServiceReport;
use std::path::Path;

pub(crate) fn service_report(health: ServiceHealth, data_root: &Path) -> RuntimeServiceReport {
    let (waits_for_running, effect, data_refs) = service_contract(&health.name, data_root);
    RuntimeServiceReport {
        name: health.name,
        critical: health.critical,
        state: service_state_label(&health.state),
        waits_for_running,
        effect,
        data_refs,
    }
}

pub(crate) fn service_state_label(state: &ServiceState) -> String {
    match state {
        ServiceState::Registered => "registered".to_string(),
        ServiceState::Starting => "starting".to_string(),
        ServiceState::Running => "running".to_string(),
        ServiceState::Stopping => "stopping".to_string(),
        ServiceState::Stopped => "stopped".to_string(),
        ServiceState::Failed { error } => format!("failed: {}", error),
    }
}

fn service_contract(name: &str, data_root: &Path) -> (bool, String, Vec<String>) {
    match name {
        "query" => (
            false,
            "Starts QueryApiServer, the local query HTTP/API facade over fact_stream storage; does not activate cozmio_query::query_loop.".to_string(),
            paths(data_root, &["fact_stream", "cozmio.log"]),
        ),
        "screen_capture" => (
            false,
            "Starts screen capture/OCR ingestion into perception storage.".to_string(),
            paths(data_root, &["perception", "cozmio.log"]),
        ),
        "screen_retention" => (
            false,
            "Runs screen-memory retention cleanup for captured media.".to_string(),
            paths(data_root, &["perception", "cozmio.log"]),
        ),
        "fact_stream_sampler" => (
            false,
            "Samples recent activity into the fact stream while the app is running.".to_string(),
            paths(data_root, &["fact_stream", "cozmio.log"]),
        ),
        "fact_stream_compressor" => (
            false,
            "Compacts fact stream evidence into denser activity records.".to_string(),
            paths(data_root, &["fact_stream", "cozmio.log"]),
        ),
        "world_projector" => (
            false,
            "Projects current world files from captured facts.".to_string(),
            paths(data_root, &["state", "world", "cozmio.log"]),
        ),
        "world_daemon" => (
            false,
            "Runs the world daemon loop and background world maintenance.".to_string(),
            paths(data_root, &["world", "cozmio.log"]),
        ),
        "world_signal_feeder" => (
            false,
            "Feeds runtime signals into the world daemon.".to_string(),
            paths(data_root, &["world", "cozmio.log"]),
        ),
        "memory_runtime" => (
            true,
            "After Running, bootstraps memory files, starts world digestion, and starts idle memory extraction.".to_string(),
            paths(data_root, &["memory", "memory/recall/traces", "cozmio.log"]),
        ),
        "curator_trigger" => (
            false,
            "Starts the memory curator trigger loop using the memory_curator model route.".to_string(),
            paths(
                data_root,
                &[
                    "memory_curator",
                    "memory/curator_spool",
                    "memory/recall/traces",
                    "cozmio.log",
                ],
            ),
        ),
        "ollama_warmup" => (
            true,
            "After Running, probes/starts Ollama and warms the configured route.".to_string(),
            paths(data_root, &["cozmio.json", "cozmio.log"]),
        ),
        "resource_probe" => (
            false,
            "Writes startup resource/GPU facts to logs.".to_string(),
            paths(data_root, &["cozmio.log"]),
        ),
        "daily_summary" => (
            false,
            "Generates daily summary artifacts from activity and memory data.".to_string(),
            paths(data_root, &["memory", "cozmio.log"]),
        ),
        "retention" => (
            false,
            "Runs runtime retention maintenance.".to_string(),
            paths(data_root, &["cozmio.log"]),
        ),
        "perf_monitor" => (
            false,
            "Runs runtime performance monitoring.".to_string(),
            paths(data_root, &["cozmio.log"]),
        ),
        "pebble_poller" => (
            false,
            "Polls Pebble hardware connection state when the desktop app is running.".to_string(),
            paths(data_root, &["hardware", "cozmio.log"]),
        ),
        _ => (
            false,
            "Registered runtime service with no startup-report contract yet.".to_string(),
            paths(data_root, &["cozmio.log"]),
        ),
    }
}

fn paths(data_root: &Path, refs: &[&str]) -> Vec<String> {
    refs.iter()
        .map(|item| data_root.join(item).to_string_lossy().into_owned())
        .collect()
}
