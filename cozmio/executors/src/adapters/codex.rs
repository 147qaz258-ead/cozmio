use crate::probes::{
    env_path_probe, find_command, merge_evidence, path_probe, version_command_probe, ProbeStatus,
};
use crate::types::{
    executor_action, executor_capability, ExecutorAdapterDescriptor, ExecutorEvent, ExecutorProbe,
};
use crate::{action, events, AdapterDiscovery, AdapterStatus, DiscoveryConfig};
use std::path::PathBuf;
use std::process::{Command, Stdio};

pub fn adapter_descriptor() -> ExecutorAdapterDescriptor {
    ExecutorAdapterDescriptor {
        id: String::from("codex"),
        display_name: String::from("Codex"),
        kind: String::from("coding_agent"),
        capabilities: vec![
            executor_capability(
                "shell_launch",
                true,
                "Launch a configured local Codex executable",
            ),
            executor_capability(
                "task_prompt",
                false,
                "Summon never supplies task prompt arguments",
            ),
        ],
        actions: vec![
            executor_action(
                "summon",
                true,
                "Launch local executable without task prompt",
            ),
            executor_action("install", true, "Create an audited install job"),
        ],
        probes: vec![
            ExecutorProbe::Env {
                probe_id: String::from("codex-configured-executable"),
                var_name: String::from("COZMIO_CODEX_EXECUTABLE"),
                require_path_exists: true,
            },
            ExecutorProbe::VersionCommand {
                probe_id: String::from("codex-version"),
                command: String::from("codex"),
                args: vec![String::from("--version")],
                timeout_ms: 2_000,
            },
        ],
    }
}

pub fn discover(config: &DiscoveryConfig) -> AdapterDiscovery {
    let env = env_path_probe(config, "CODEX_HOME");
    let path = path_probe(config, "codex");
    let version = version_command_probe(config, "codex", &["--version"], &["codex"]);
    let installed = matches!(env.status, ProbeStatus::Found)
        || matches!(path.status, ProbeStatus::Found)
        || matches!(version.status, ProbeStatus::Found);
    let status = if installed {
        AdapterStatus::Installed
    } else {
        AdapterStatus::Installable
    };

    AdapterDiscovery {
        adapter_id: String::from("codex"),
        display_name: String::from("Codex"),
        kind: String::from("coding_agent"),
        status,
        evidence: merge_evidence(&[env, path, version]),
        actions: vec![
            action(
                "summon",
                installed,
                "Launch without task prompt when executable is configured",
            ),
            action("install", true, "Manual/dry-run install manifest only"),
            action("configure", true, "Set executable path or CODEX_HOME"),
            action("open_logs", true, "Open adapter log artifacts when present"),
        ],
        error: None,
    }
}

pub fn summon(config: &DiscoveryConfig) -> Result<ExecutorEvent, String> {
    let executable = configured_executable(config)
        .or_else(|| find_command(config, "codex"))
        .ok_or_else(|| String::from("codex executable was not configured or found on PATH"))?;
    let child = Command::new(&executable)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("failed to spawn codex executable: {error}"))?;
    let process_ref = format!("process:{}", child.id());
    Ok(events::record_event(ExecutorEvent {
        event_id: String::new(),
        adapter_id: String::from("codex"),
        event_kind: String::from("summon"),
        timestamp_ms: 0,
        process_ref: Some(process_ref),
        session_id: Some(format!("executor-session:codex:{}", child.id())),
        status: String::from("started"),
        detail: Some(format!(
            "spawned configured/located executable: {}",
            executable.display()
        )),
        artifact_ref: None,
    }))
}

fn configured_executable(config: &DiscoveryConfig) -> Option<PathBuf> {
    config
        .env
        .get("COZMIO_CODEX_EXECUTABLE")
        .map(PathBuf::from)
        .filter(|path: &PathBuf| path.exists())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn fake_executable_summon_writes_event_without_prompt_args() {
        let root = tempfile::tempdir().expect("temp dir");
        std::env::set_var("COZMIO_EXECUTOR_REGISTRY_ROOT", root.path());
        crate::events::clear_memory_cache_for_tests();

        let exe = root.path().join("fake-codex.cmd");
        let args_file = root.path().join("args.txt");
        fs::write(
            &exe,
            format!("@echo off\r\necho %* > \"{}\"\r\n", args_file.display()),
        )
        .expect("write fake exe");

        let mut config = DiscoveryConfig::default();
        config.env.insert(
            String::from("COZMIO_CODEX_EXECUTABLE"),
            exe.display().to_string(),
        );
        let event = summon(&config).expect("summon");
        assert_eq!(event.adapter_id, "codex");
        assert_eq!(event.status, "started");
        std::thread::sleep(std::time::Duration::from_millis(200));
        let args = fs::read_to_string(args_file).unwrap_or_default();
        assert!(!args.to_ascii_lowercase().contains("task"));
        assert!(!args.to_ascii_lowercase().contains("prompt"));
        let events = crate::events::read_events(Some("codex"), Some(1));
        assert_eq!(events.len(), 1);

        std::env::remove_var("COZMIO_EXECUTOR_REGISTRY_ROOT");
    }
}
