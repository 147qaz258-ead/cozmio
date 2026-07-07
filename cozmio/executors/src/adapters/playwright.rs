use crate::probes::{merge_evidence, path_probe, version_command_probe, ProbeStatus};
use crate::types::{
    executor_action, executor_capability, ExecutorAdapterDescriptor, ExecutorProbe,
};
use crate::{action, evidence, AdapterDiscovery, AdapterStatus, DiscoveryConfig};

pub fn adapter_descriptor() -> ExecutorAdapterDescriptor {
    ExecutorAdapterDescriptor {
        id: String::from("playwright"),
        display_name: String::from("Playwright"),
        kind: String::from("browser_automation"),
        capabilities: vec![
            executor_capability(
                "runtime_probe",
                true,
                "Probe Node and Playwright runtime roots",
            ),
            executor_capability(
                "browser_action",
                false,
                "No browser action consumer is registered",
            ),
        ],
        actions: vec![executor_action(
            "install",
            true,
            "Create an audited install job",
        )],
        probes: vec![
            ExecutorProbe::VersionCommand {
                probe_id: String::from("playwright-node-version"),
                command: String::from("node"),
                args: vec![String::from("--version")],
                timeout_ms: 2_000,
            },
            ExecutorProbe::Env {
                probe_id: String::from("playwright-package-root"),
                var_name: String::from("COZMIO_PLAYWRIGHT_PACKAGE_PATH"),
                require_path_exists: true,
            },
        ],
    }
}

pub fn discover(config: &DiscoveryConfig) -> AdapterDiscovery {
    let node = version_command_probe(config, "node", &["--version"], &[]);
    let package_path = config.env.get("COZMIO_PLAYWRIGHT_PACKAGE_PATH").cloned();
    let package_present = package_path
        .as_ref()
        .map(|value| std::path::Path::new(value).exists())
        .unwrap_or(false);
    let installed = matches!(node.status, ProbeStatus::Found) && package_present;
    let status = if installed {
        AdapterStatus::Installed
    } else {
        AdapterStatus::Installable
    };
    let mut evidence_items = merge_evidence(&[node, path_probe(config, "playwright")]);
    evidence_items.push(evidence(
        "playwright_package_present",
        package_present.to_string(),
    ));
    if let Some(path) = package_path {
        evidence_items.push(evidence("configured_runtime_root", path));
    }

    AdapterDiscovery {
        adapter_id: String::from("playwright"),
        display_name: String::from("Playwright"),
        kind: String::from("browser_automation"),
        status,
        evidence: evidence_items,
        actions: vec![
            action("install", true, "Manual/dry-run install manifest only"),
            action("configure", true, "Set Node and package runtime roots"),
            action("open_logs", true, "Open adapter log artifacts when present"),
        ],
        error: None,
    }
}
