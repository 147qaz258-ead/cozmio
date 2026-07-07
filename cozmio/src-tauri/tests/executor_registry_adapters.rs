use cozmio::infra::executor_registry::adapters::{claude_code, codex, ollama, playwright};
use cozmio::infra::executor_registry::catalog::{built_in_catalog, validate_catalog};
use cozmio::infra::executor_registry::install::{
    cancel_install_job, clear_memory_cache_for_tests as clear_install_cache, confirm_install_job,
    create_install_job, read_install_job,
};
use cozmio::infra::executor_registry::probes::{version_command_probe, ProbeStatus};
use cozmio::infra::executor_registry::{AdapterStatus, DiscoveryConfig};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;
use tempfile::TempDir;

#[test]
fn catalog_has_install_manifests_without_auto_execution() {
    let catalog = built_in_catalog();
    validate_catalog(&catalog).unwrap();
    let ids: Vec<_> = catalog
        .iter()
        .map(|entry| entry.adapter_id.as_str())
        .collect();
    assert!(ids.contains(&"codex"));
    assert!(ids.contains(&"claude-code"));
    assert!(ids.contains(&"playwright"));
    assert!(ids.contains(&"ollama"));
    assert!(catalog
        .iter()
        .flat_map(|entry| entry.install_methods.iter())
        .all(|method| !method.executes_automatically));
}

#[test]
fn registry_descriptors_include_first_live_adapter_batch() {
    let codex_desc = codex::adapter_descriptor();
    let playwright_desc = playwright::adapter_descriptor();
    let ollama_desc = ollama::adapter_descriptor();
    let ids = [
        "relay",
        "claude-code",
        codex_desc.id.as_str(),
        playwright_desc.id.as_str(),
        ollama_desc.id.as_str(),
    ];
    assert!(ids.contains(&"codex"));
    assert!(ids.contains(&"playwright"));
    assert!(ids.contains(&"ollama"));
}

#[test]
fn catalog_only_install_job_create_read_cancel_confirm_policy_block() {
    let temp = TempDir::new().unwrap();
    std::env::set_var("COZMIO_EXECUTOR_REGISTRY_ROOT", temp.path());
    clear_install_cache();
    cozmio::infra::executor_registry::events::clear_memory_cache_for_tests();

    let job = create_install_job("openhands").unwrap();
    assert_eq!(job.phase, "awaiting_user_confirm");
    assert!(job
        .job_log_ref
        .as_deref()
        .unwrap_or_default()
        .ends_with("job.json"));
    assert!(temp
        .path()
        .join("install_jobs")
        .join(&job.job_id)
        .join("job.json")
        .exists());

    let read = read_install_job(&job.job_id).unwrap().unwrap();
    assert_eq!(read.adapter_id, "openhands");

    let confirmed = confirm_install_job(&job.job_id).unwrap();
    assert_eq!(confirmed.phase, "blocked_by_policy");
    assert_eq!(confirmed.policy_status, "blocked_by_policy");
    assert!(confirmed.user_confirmation.is_some());

    let cancelled = cancel_install_job(&job.job_id).unwrap();
    assert_eq!(cancelled.phase, "cancelled");
    std::env::remove_var("COZMIO_EXECUTOR_REGISTRY_ROOT");
}

#[test]
fn codex_fake_path_returns_installed_and_missing_returns_installable() {
    let temp = TempDir::new().unwrap();
    let codex_path = write_fake_command(temp.path(), "codex", "codex 1.2.3", 0);
    let config = config_with_command("codex", codex_path);

    let found = codex::discover(&config);
    assert_eq!(found.status, AdapterStatus::Installed);
    assert!(found
        .evidence
        .iter()
        .any(|item| item.key == "version" && item.value.contains("1.2.3")));

    let missing = codex::discover(&DiscoveryConfig {
        timeout: Duration::from_millis(100),
        ..DiscoveryConfig::default()
    });
    assert_eq!(missing.status, AdapterStatus::Installable);
}

#[test]
fn wrong_codex_binary_is_not_accepted_by_version_probe() {
    let temp = TempDir::new().unwrap();
    let path = write_fake_command(temp.path(), "codex", "not-the-adapter 9.9.9", 0);
    let config = config_with_command("codex", path);
    let result = version_command_probe(&config, "codex", &["--version"], &["codex"]);
    assert_eq!(result.status, ProbeStatus::Rejected);
}

#[test]
fn version_probe_times_out() {
    let temp = TempDir::new().unwrap();
    let path = write_sleep_command(temp.path(), "codex");
    let config = DiscoveryConfig {
        command_paths: BTreeMap::from([(String::from("codex"), path)]),
        timeout: Duration::from_millis(100),
        ..DiscoveryConfig::default()
    };
    let result = version_command_probe(&config, "codex", &["--version"], &["codex"]);
    assert_eq!(result.status, ProbeStatus::Timeout);
}

#[test]
fn claude_code_observer_facts_map_to_running_without_controls() {
    let config = DiscoveryConfig {
        env: BTreeMap::from([
            (
                String::from("COZMIO_CLAUDE_CODE_OBSERVER_CONNECTED"),
                String::from("true"),
            ),
            (
                String::from("COZMIO_CLAUDE_CODE_LAST_HOOK_AT"),
                String::from("1781340000000"),
            ),
            (
                String::from("COZMIO_CLAUDE_CODE_TRANSCRIPT_PATH"),
                String::from("present"),
            ),
        ]),
        timeout: Duration::from_millis(100),
        ..DiscoveryConfig::default()
    };
    let result = claude_code::discover(&config);
    assert_eq!(result.status, AdapterStatus::Running);
    assert!(!result.actions.iter().any(|action| action.name == "summon"));
}

#[test]
fn playwright_requires_node_and_configured_package_root() {
    let temp = TempDir::new().unwrap();
    let node_path = write_fake_command(temp.path(), "node", "v20.0.0", 0);
    let package = temp.path().join("node_modules").join("playwright");
    std::fs::create_dir_all(&package).unwrap();
    let config = DiscoveryConfig {
        env: BTreeMap::from([(
            String::from("COZMIO_PLAYWRIGHT_PACKAGE_PATH"),
            package.display().to_string(),
        )]),
        command_paths: BTreeMap::from([(String::from("node"), node_path)]),
        timeout: Duration::from_millis(500),
        ..DiscoveryConfig::default()
    };
    assert_eq!(
        playwright::discover(&config).status,
        AdapterStatus::Installed
    );

    let missing_node = DiscoveryConfig {
        env: config.env,
        timeout: Duration::from_millis(100),
        ..DiscoveryConfig::default()
    };
    assert_eq!(
        playwright::discover(&missing_node).status,
        AdapterStatus::Installable
    );
}

#[test]
fn ollama_loopback_endpoint_returns_running_and_non_loopback_fails() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buffer = [0_u8; 256];
            let _ = stream.read(&mut buffer);
            let _ = stream.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n{\"models\":[]}",
            );
        }
    });
    let config = DiscoveryConfig {
        ollama_endpoint: format!("http://127.0.0.1:{}/api/tags", addr.port()),
        timeout: Duration::from_millis(500),
        ..DiscoveryConfig::default()
    };
    assert_eq!(ollama::discover(&config).status, AdapterStatus::Running);
    handle.join().unwrap();

    let rejected = DiscoveryConfig {
        ollama_endpoint: String::from("http://192.168.1.2:11434/api/tags"),
        timeout: Duration::from_millis(100),
        ..DiscoveryConfig::default()
    };
    assert_eq!(ollama::discover(&rejected).status, AdapterStatus::Failed);
}

fn config_with_command(command: &str, path: PathBuf) -> DiscoveryConfig {
    DiscoveryConfig {
        command_paths: BTreeMap::from([(command.to_string(), path)]),
        timeout: Duration::from_millis(500),
        ..DiscoveryConfig::default()
    }
}

fn write_fake_command(dir: &Path, name: &str, output: &str, exit_code: i32) -> PathBuf {
    let path = command_path(dir, name);
    if cfg!(windows) {
        std::fs::write(
            &path,
            format!("@echo off\r\necho {output}\r\nexit /B {exit_code}\r\n"),
        )
        .unwrap();
    } else {
        std::fs::write(
            &path,
            format!("#!/bin/sh\necho '{output}'\nexit {exit_code}\n"),
        )
        .unwrap();
        make_executable(&path);
    }
    path
}

fn write_sleep_command(dir: &Path, name: &str) -> PathBuf {
    let path = command_path(dir, name);
    if cfg!(windows) {
        std::fs::write(
            &path,
            "@echo off\r\nping 127.0.0.1 -n 5 > nul\r\necho codex 1.0\r\n",
        )
        .unwrap();
    } else {
        std::fs::write(&path, "#!/bin/sh\nsleep 5\necho codex 1.0\n").unwrap();
        make_executable(&path);
    }
    path
}

fn command_path(dir: &Path, name: &str) -> PathBuf {
    if cfg!(windows) {
        dir.join(format!("{name}.cmd"))
    } else {
        dir.join(name)
    }
}

#[cfg(unix)]
fn make_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let mut permissions = std::fs::metadata(path).unwrap().permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(path, permissions).unwrap();
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) {}
