use crate::probes::{merge_evidence, path_probe, version_command_probe, ProbeStatus};
use crate::{action, evidence, AdapterDiscovery, AdapterStatus, DiscoveryConfig};

pub fn discover(config: &DiscoveryConfig) -> AdapterDiscovery {
    let observer_connected = config
        .env
        .get("COZMIO_CLAUDE_CODE_OBSERVER_CONNECTED")
        .map(|value: &String| value == "1" || value.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let last_hook = config.env.get("COZMIO_CLAUDE_CODE_LAST_HOOK_AT").cloned();
    let transcript_path_present = config
        .env
        .get("COZMIO_CLAUDE_CODE_TRANSCRIPT_PATH")
        .map(|value: &String| !value.trim().is_empty())
        .unwrap_or(false);
    let path = path_probe(config, "claude");
    let version = version_command_probe(config, "claude", &["--version"], &["claude"]);
    let installed = observer_connected
        || transcript_path_present
        || matches!(path.status, ProbeStatus::Found)
        || matches!(version.status, ProbeStatus::Found);
    let status = if observer_connected {
        AdapterStatus::Running
    } else if installed {
        AdapterStatus::Installed
    } else {
        AdapterStatus::Installable
    };
    let mut evidence_items = merge_evidence(&[path, version]);
    evidence_items.push(evidence(
        "observer_connected",
        observer_connected.to_string(),
    ));
    if let Some(value) = last_hook {
        evidence_items.push(evidence("last_hook_event", value));
    }
    evidence_items.push(evidence(
        "transcript_path_present",
        transcript_path_present.to_string(),
    ));

    AdapterDiscovery {
        adapter_id: String::from("claude-code"),
        display_name: String::from("Claude Code"),
        kind: String::from("coding_agent"),
        status,
        evidence: evidence_items,
        actions: vec![
            action("install", true, "Manual/dry-run install manifest only"),
            action("configure", true, "Set observer and executable settings"),
            action("open_logs", true, "Open adapter log artifacts when present"),
        ],
        error: None,
    }
}
