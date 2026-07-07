use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeCapabilityManifest {
    pub contract_version: u32,
    pub generated_at: String,
    pub data_root: String,
    pub capabilities: Vec<RuntimeCapability>,
    pub data_probes: Vec<RuntimeDataProbe>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeCapability {
    pub id: String,
    pub label: String,
    pub provider: String,
    pub status: RuntimeCapabilityStatus,
    pub command_refs: Vec<String>,
    pub session_kind: Option<String>,
    pub event_kinds: Vec<String>,
    pub artifact_kinds: Vec<String>,
    pub action_refs: Vec<String>,
    pub data_probe_refs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeCapabilityStatus {
    Available,
    Unavailable,
    Deprecated,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeDataProbe {
    pub id: String,
    pub path: String,
    pub exists: bool,
    pub kind: String,
    pub length_bytes: Option<u64>,
    pub child_count: Option<usize>,
    pub last_write_at: Option<String>,
}

pub struct CapabilitySpec {
    pub id: &'static str,
    pub label: &'static str,
    pub provider: &'static str,
    pub command_refs: &'static [&'static str],
    pub session_kind: Option<&'static str>,
    pub event_kinds: &'static [&'static str],
    pub artifact_kinds: &'static [&'static str],
    pub action_refs: &'static [&'static str],
    pub data_probe_refs: &'static [&'static str],
}

pub fn build_runtime_manifest() -> Result<RuntimeCapabilityManifest, String> {
    let data_root = crate::runtime::config::data_root_dir()?;
    let generated_at = chrono::Utc::now().to_rfc3339();
    let data_probes = build_data_probes(&data_root);
    let capabilities = capability_specs()
        .into_iter()
        .map(capability_from_spec)
        .collect();

    Ok(RuntimeCapabilityManifest {
        contract_version: 1,
        generated_at,
        data_root: data_root.to_string_lossy().into_owned(),
        capabilities,
        data_probes,
    })
}

fn capability_from_spec(spec: CapabilitySpec) -> RuntimeCapability {
    RuntimeCapability {
        id: spec.id.to_string(),
        label: spec.label.to_string(),
        provider: spec.provider.to_string(),
        status: RuntimeCapabilityStatus::Available,
        command_refs: strings(spec.command_refs),
        session_kind: spec.session_kind.map(str::to_string),
        event_kinds: strings(spec.event_kinds),
        artifact_kinds: strings(spec.artifact_kinds),
        action_refs: strings(spec.action_refs),
        data_probe_refs: strings(spec.data_probe_refs),
    }
}

fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_string()).collect()
}

fn build_data_probes(data_root: &Path) -> Vec<RuntimeDataProbe> {
    [
        ("runtime.root", data_root, "runtime_root"),
        ("runtime.log", &data_root.join("cozmio.log"), "backend_log"),
        (
            "runtime.sessions",
            &data_root.join("sessions"),
            "session_root",
        ),
        ("runtime.output", &data_root.join("output"), "artifact_root"),
        (
            "runtime.config",
            &data_root.join("cozmio.json"),
            "config_file",
        ),
        (
            "runtime.state",
            &data_root.join("runtime_state.json"),
            "state_file",
        ),
        ("runtime.memory", &data_root.join("memory"), "memory_root"),
    ]
    .into_iter()
    .map(|(id, path, kind)| probe_path(id, path, kind))
    .collect()
}

fn probe_path(id: &str, path: &Path, kind: &str) -> RuntimeDataProbe {
    let metadata = std::fs::metadata(path).ok();
    let exists = metadata.is_some();
    let length_bytes = metadata.as_ref().and_then(|meta| {
        if meta.is_file() {
            Some(meta.len())
        } else {
            None
        }
    });
    let child_count = metadata.as_ref().and_then(|meta| {
        if !meta.is_dir() {
            return None;
        }
        std::fs::read_dir(path).ok().map(|items| items.count())
    });
    let last_write_at = metadata
        .and_then(|meta| meta.modified().ok())
        .map(chrono::DateTime::<chrono::Utc>::from)
        .map(|time| time.to_rfc3339());

    RuntimeDataProbe {
        id: id.to_string(),
        path: path.to_string_lossy().into_owned(),
        exists,
        kind: kind.to_string(),
        length_bytes,
        child_count,
        last_write_at,
    }
}

pub fn capability_specs() -> Vec<CapabilitySpec> {
    vec![
        CapabilitySpec {
            id: "runtime.session",
            label: "Runtime session registry",
            provider: "runtime_contract",
            command_refs: &[
                "runtime_list_sessions",
                "runtime_get_session",
                "runtime_list_events",
            ],
            session_kind: Some("runtime_session"),
            event_kinds: &["session_summary", "run_summary"],
            artifact_kinds: &[],
            action_refs: &["list_sessions", "read_session", "list_events"],
            data_probe_refs: &["runtime.sessions", "runtime.log"],
        },
        CapabilitySpec {
            id: "runtime.artifact",
            label: "Runtime artifact registry",
            provider: "runtime_contract",
            command_refs: &["runtime_list_artifacts", "runtime_read_artifact"],
            session_kind: None,
            event_kinds: &["artifact_summary"],
            artifact_kinds: &["runtime_artifact"],
            action_refs: &["list_artifacts", "read_artifact"],
            data_probe_refs: &["runtime.sessions", "runtime.output", "runtime.log"],
        },
        CapabilitySpec {
            id: "assistant.recall",
            label: "Recall assistant session",
            provider: "cozmio_recall",
            command_refs: &[
                "recall_start_session",
                "recall_send_message",
                "recall_stop_generation",
                "recall_close_session",
                "recall_read_agent_artifact",
                "runtime_list_events",
            ],
            session_kind: Some("recall_session"),
            event_kinds: &["message", "tool_call", "artifact", "error"],
            artifact_kinds: &["agent_artifact"],
            action_refs: &[
                "start_session",
                "send_message",
                "stop_generation",
                "close_session",
                "read_artifact",
                "list_events",
            ],
            data_probe_refs: &["runtime.sessions", "runtime.log", "runtime.output"],
        },
        CapabilitySpec {
            id: "executor.session",
            label: "Executor sessions and events",
            provider: "cozmio_executors",
            command_refs: &[
                "read_executor_events",
                "get_execution_sessions",
                "get_session_progress",
                "list_executor_adapters",
                "refresh_executor_adapters",
            ],
            session_kind: Some("executor_session"),
            event_kinds: &["executor_event", "progress", "install_job", "error"],
            artifact_kinds: &["executor_artifact", "uia_snapshot"],
            action_refs: &["list_sessions", "read_events", "refresh_adapters"],
            data_probe_refs: &["runtime.sessions", "runtime.log"],
        },
        CapabilitySpec {
            id: "integration.registry",
            label: "Integration registry",
            provider: "src_tauri_integration_registry",
            command_refs: &[
                "integration_list",
                "integration_get_status",
                "integration_activate",
                "integration_deactivate",
                "integration_configure",
            ],
            session_kind: None,
            event_kinds: &["integration_status_changed"],
            artifact_kinds: &[],
            action_refs: &["list", "get_status", "activate", "deactivate", "configure"],
            data_probe_refs: &["runtime.config", "runtime.log"],
        },
        CapabilitySpec {
            id: "settings.model",
            label: "Model and route settings",
            provider: "runtime_config",
            command_refs: &[
                "get_config",
                "save_config",
                "get_runtime_config",
                "save_runtime_config",
                "get_agent_route_snapshot",
            ],
            session_kind: None,
            event_kinds: &["config_saved", "route_snapshot"],
            artifact_kinds: &["config_file"],
            action_refs: &["read_config", "save_config", "read_route_snapshot"],
            data_probe_refs: &["runtime.config", "runtime.state", "runtime.log"],
        },
        CapabilitySpec {
            id: "hardware.pebble",
            label: "Pebble hardware sessions",
            provider: "hardware_pebble",
            command_refs: &[
                "sync_pebble_session_from_file",
                "sync_pebble_session_from_device",
                "import_pebble_audio",
                "list_pebble_audio",
                "get_device_connection_state",
                "disconnect_device",
                "list_pebble_sessions",
                "read_pebble_timeline",
            ],
            session_kind: Some("pebble_session"),
            event_kinds: &["hardware_session", "audio_import", "device_status"],
            artifact_kinds: &["audio", "timeline"],
            action_refs: &["sync_file", "sync_device", "read_timeline"],
            data_probe_refs: &["runtime.sessions", "runtime.log"],
        },
        CapabilitySpec {
            id: "worldbench.artifact",
            label: "Worldbench artifacts",
            provider: "cozmio_world",
            command_refs: &[
                "worldbench_status",
                "open_worldbench_lab",
                "worldbench_latest_artifact_root",
            ],
            session_kind: None,
            event_kinds: &["worldbench_status"],
            artifact_kinds: &["worldbench_artifact_root"],
            action_refs: &["read_status", "open_lab", "latest_artifact_root"],
            data_probe_refs: &["runtime.state", "runtime.log"],
        },
    ]
}

#[cfg(test)]
#[path = "capability_manifest_tests.rs"]
mod tests;
