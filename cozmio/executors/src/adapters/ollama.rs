use crate::probes::{
    find_command, loopback_http_probe, merge_evidence, path_probe, version_command_probe,
    ProbeStatus,
};
use crate::types::{
    executor_action, executor_capability, ExecutorAdapterDescriptor, ExecutorEvent, ExecutorProbe,
};
use crate::{action, events, AdapterDiscovery, AdapterStatus, DiscoveryConfig};
use std::path::PathBuf;
use std::process::{Command, Stdio};

pub fn adapter_descriptor() -> ExecutorAdapterDescriptor {
    ExecutorAdapterDescriptor {
        id: String::from("ollama"),
        display_name: String::from("Ollama"),
        kind: String::from("model_worker"),
        capabilities: vec![
            executor_capability("loopback_endpoint", true, "Ping a local Ollama endpoint"),
            executor_capability("model_pull", false, "Summon never pulls models"),
        ],
        actions: vec![
            executor_action(
                "summon",
                true,
                "Ping loopback endpoint or start local executable",
            ),
            executor_action("install", true, "Create an audited install job"),
        ],
        probes: vec![
            ExecutorProbe::Port {
                probe_id: String::from("ollama-loopback"),
                host: String::from("127.0.0.1"),
                port: 11434,
                timeout_ms: 1_000,
            },
            ExecutorProbe::VersionCommand {
                probe_id: String::from("ollama-version"),
                command: String::from("ollama"),
                args: vec![String::from("--version")],
                timeout_ms: 2_000,
            },
        ],
    }
}

pub fn discover(config: &DiscoveryConfig) -> AdapterDiscovery {
    let endpoint = loopback_http_probe(&config.ollama_endpoint, config.timeout);
    let path = path_probe(config, "ollama");
    let version = version_command_probe(config, "ollama", &["--version"], &["ollama"]);
    let running = matches!(endpoint.status, ProbeStatus::Found);
    let installed = running
        || matches!(path.status, ProbeStatus::Found)
        || matches!(version.status, ProbeStatus::Found);
    let status = if running {
        AdapterStatus::Running
    } else if installed {
        AdapterStatus::Installed
    } else if matches!(endpoint.status, ProbeStatus::Rejected) {
        AdapterStatus::Failed
    } else {
        AdapterStatus::Installable
    };
    let summon_enabled = matches!(path.status, ProbeStatus::Found);

    AdapterDiscovery {
        adapter_id: String::from("ollama"),
        display_name: String::from("Ollama"),
        kind: String::from("model_worker"),
        status,
        evidence: merge_evidence(&[endpoint, path, version]),
        actions: vec![
            action(
                "summon",
                summon_enabled,
                "Start configured local executable; no model pull",
            ),
            action("install", true, "Manual/dry-run install manifest only"),
            action(
                "configure",
                true,
                "Set loopback endpoint or executable path",
            ),
            action("open_logs", true, "Open adapter log artifacts when present"),
        ],
        error: None,
    }
}

pub fn summon(config: &DiscoveryConfig) -> Result<ExecutorEvent, String> {
    let endpoint = configured_endpoint(config);
    if !is_loopback_http_endpoint(&endpoint) {
        let event = events::record_event(ExecutorEvent {
            event_id: String::new(),
            adapter_id: String::from("ollama"),
            event_kind: String::from("summon"),
            timestamp_ms: 0,
            process_ref: None,
            session_id: None,
            status: String::from("rejected"),
            detail: Some(String::from("ollama endpoint must be http loopback")),
            artifact_ref: None,
        });
        return Err(event
            .detail
            .unwrap_or_else(|| String::from("endpoint rejected")));
    }

    let ping = loopback_http_probe(&endpoint, config.timeout);
    if matches!(ping.status, ProbeStatus::Found) {
        return Ok(events::record_event(ExecutorEvent {
            event_id: String::new(),
            adapter_id: String::from("ollama"),
            event_kind: String::from("summon"),
            timestamp_ms: 0,
            process_ref: None,
            session_id: Some(String::from("executor-session:ollama:loopback")),
            status: String::from("connected"),
            detail: Some(format!("connected to loopback endpoint {endpoint}")),
            artifact_ref: None,
        }));
    }

    let executable = configured_executable(config).or_else(|| find_command(config, "ollama"));
    let executable = executable
        .ok_or_else(|| String::from("ollama endpoint inactive and executable missing"))?;
    let child = Command::new(&executable)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("failed to spawn ollama executable: {error}"))?;
    Ok(events::record_event(ExecutorEvent {
        event_id: String::new(),
        adapter_id: String::from("ollama"),
        event_kind: String::from("summon"),
        timestamp_ms: 0,
        process_ref: Some(format!("process:{}", child.id())),
        session_id: Some(format!("executor-session:ollama:{}", child.id())),
        status: String::from("started"),
        detail: Some(format!(
            "spawned local executable: {}",
            executable.display()
        )),
        artifact_ref: None,
    }))
}

fn configured_endpoint(config: &DiscoveryConfig) -> String {
    config
        .env
        .get("COZMIO_OLLAMA_ENDPOINT")
        .cloned()
        .unwrap_or_else(|| config.ollama_endpoint.clone())
}

fn configured_executable(config: &DiscoveryConfig) -> Option<PathBuf> {
    config
        .env
        .get("COZMIO_OLLAMA_EXECUTABLE")
        .map(PathBuf::from)
        .filter(|path: &PathBuf| path.exists())
}

fn is_loopback_http_endpoint(endpoint: &str) -> bool {
    let without_scheme = match endpoint.strip_prefix("http://") {
        Some(value) => value,
        None => return false,
    };
    let host_port = without_scheme.split('/').next().unwrap_or_default();
    let host = host_port.split(':').next().unwrap_or_default();
    host == "127.0.0.1" || host == "localhost"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_loopback_ollama_endpoint_is_rejected() {
        let root = tempfile::tempdir().expect("temp dir");
        std::env::set_var("COZMIO_EXECUTOR_REGISTRY_ROOT", root.path());
        crate::events::clear_memory_cache_for_tests();
        let mut config = DiscoveryConfig::default();
        config.env.insert(
            String::from("COZMIO_OLLAMA_ENDPOINT"),
            String::from("http://192.168.0.2:11434/api/tags"),
        );
        let error = summon(&config).expect_err("non-loopback endpoint should reject");
        assert!(error.contains("loopback"));
        let events = crate::events::read_events(Some("ollama"), Some(1));
        assert_eq!(events[0].status, "rejected");
        std::env::remove_var("COZMIO_EXECUTOR_REGISTRY_ROOT");
    }
}
