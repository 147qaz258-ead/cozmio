use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{executor_capability, ExecutorAdapterDescriptor, ExecutorProbe};

const ADAPTER_ID: &str = "windows-uia";
const ADAPTER_NAME: &str = "Windows UIA";
const MAX_WINDOW_FACTS: usize = 40;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowsUiaCapability {
    pub name: String,
    pub available: bool,
    pub detail: String,
    pub provenance: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowsUiaDependencyFailure {
    pub dependency: String,
    pub status: String,
    pub detail: String,
    pub provenance: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowsUiaProbe {
    pub name: String,
    pub status: String,
    pub detail: String,
    pub provenance: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowsUiaAdapterStatus {
    pub adapter_id: String,
    pub display_name: String,
    pub kind: String,
    pub status: String,
    pub detail: String,
    pub checked_at_ms: i64,
    pub capabilities: Vec<WindowsUiaCapability>,
    pub dependency_failures: Vec<WindowsUiaDependencyFailure>,
    pub provenance: Vec<String>,
    pub probes: Vec<WindowsUiaProbe>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowsUiaWindowFact {
    pub process_name: String,
    pub pid_hash: String,
    pub window_handle_hash: String,
    pub executable_path_present: bool,
    pub title_present: bool,
    pub title_len: usize,
    pub title_sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowsUiaSnapshotResult {
    pub adapter_id: String,
    pub snapshot_id: String,
    pub status: String,
    pub detail: String,
    pub artifact_root: String,
    pub manifest_path: String,
    pub focused_window_path: String,
    pub provider_coverage_path: String,
    pub alignment_report_path: String,
    pub dependency_failures: Vec<WindowsUiaDependencyFailure>,
    pub capabilities: Vec<WindowsUiaCapability>,
    pub provenance: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SnapshotManifest {
    adapter_id: String,
    snapshot_id: String,
    created_at_ms: i64,
    status: String,
    detail: String,
    read_only: bool,
    artifacts: SnapshotArtifacts,
    dependency_failures: Vec<WindowsUiaDependencyFailure>,
    capabilities: Vec<WindowsUiaCapability>,
    provenance: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SnapshotArtifacts {
    focused_window: String,
    provider_coverage: String,
    alignment_report: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RawWindowRow {
    #[serde(rename = "ProcessName")]
    process_name: Option<String>,
    #[serde(rename = "Id")]
    id: Option<i64>,
    #[serde(rename = "Path")]
    path: Option<String>,
    #[serde(rename = "MainWindowTitle")]
    main_window_title: Option<String>,
    #[serde(rename = "MainWindowHandle")]
    main_window_handle: Option<i64>,
}

pub fn adapter_status() -> WindowsUiaAdapterStatus {
    let checked_at_ms = now_ms();
    let mut provenance = vec![
        String::from("source:executor_registry/adapters/windows_uia"),
        String::from("mode:read_only"),
    ];
    let mut probes = Vec::new();
    let mut dependency_failures = Vec::new();

    if !cfg!(target_os = "windows") {
        let detail = String::from("Windows UI Automation is only available on Windows");
        dependency_failures.push(WindowsUiaDependencyFailure {
            dependency: String::from("windows"),
            status: String::from("unsupported_platform"),
            detail: detail.clone(),
            provenance: vec![String::from("cfg:target_os")],
        });
        return WindowsUiaAdapterStatus {
            adapter_id: String::from(ADAPTER_ID),
            display_name: String::from(ADAPTER_NAME),
            kind: String::from("gui_observer"),
            status: String::from("unsupported_platform"),
            detail,
            checked_at_ms,
            capabilities: readonly_capabilities(false, false),
            dependency_failures,
            provenance,
            probes,
        };
    }

    let automation_core = windows_system32_path("UIAutomationCore.dll");
    let automation_core_available = automation_core.exists();
    probes.push(WindowsUiaProbe {
        name: String::from("uia_core_dll"),
        status: if automation_core_available {
            String::from("available")
        } else {
            String::from("not_found")
        },
        detail: automation_core.display().to_string(),
        provenance: vec![String::from("filesystem:windows_system32")],
    });
    if !automation_core_available {
        dependency_failures.push(WindowsUiaDependencyFailure {
            dependency: String::from("UIAutomationCore.dll"),
            status: String::from("not_found"),
            detail: automation_core.display().to_string(),
            provenance: vec![String::from("filesystem:windows_system32")],
        });
    }

    let dotnet_available = probe_dotnet_uia_assemblies();
    probes.push(WindowsUiaProbe {
        name: String::from("dotnet_uia_assemblies"),
        status: if dotnet_available {
            String::from("available")
        } else {
            String::from("not_found")
        },
        detail: String::from("PowerShell Add-Type UIAutomationClient/UIAutomationTypes"),
        provenance: vec![String::from("powershell:Add-Type -AssemblyName")],
    });
    if !dotnet_available {
        dependency_failures.push(WindowsUiaDependencyFailure {
            dependency: String::from(".NET UIAutomation assemblies"),
            status: String::from("not_found"),
            detail: String::from("UIAutomationClient or UIAutomationTypes could not be loaded"),
            provenance: vec![String::from("powershell:Add-Type -AssemblyName")],
        });
    }

    let sidecar = discover_sidecar();
    probes.push(WindowsUiaProbe {
        name: String::from("flaui_sidecar"),
        status: if sidecar.is_some() {
            String::from("available")
        } else {
            String::from("not_found")
        },
        detail: sidecar
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| String::from("No bundled or PATH FlaUI sidecar executable found")),
        provenance: vec![
            String::from("filesystem:app_resources"),
            String::from("path:Get-Command"),
        ],
    });
    if sidecar.is_none() {
        dependency_failures.push(WindowsUiaDependencyFailure {
            dependency: String::from("flaui_sidecar"),
            status: String::from("not_found"),
            detail: String::from("Read-only UIA snapshot sidecar is not installed"),
            provenance: vec![
                String::from("filesystem:app_resources"),
                String::from("path:Get-Command"),
            ],
        });
    }

    let process_probe_available = count_visible_windows().is_ok();
    probes.push(WindowsUiaProbe {
        name: String::from("visible_window_process_probe"),
        status: if process_probe_available {
            String::from("available")
        } else {
            String::from("failed")
        },
        detail: String::from("Get-Process visible main-window metadata; titles are hashed"),
        provenance: vec![String::from("powershell:Get-Process")],
    });
    provenance.push(String::from("privacy:window_titles_are_hashed_not_stored"));

    let status = if automation_core_available || dotnet_available {
        "available"
    } else {
        "not_found"
    };
    let detail = if sidecar.is_some() {
        "Read-only UIA sidecar boundary is available"
    } else {
        "Read-only discovery is available; FlaUI sidecar capture is missing"
    };

    WindowsUiaAdapterStatus {
        adapter_id: String::from(ADAPTER_ID),
        display_name: String::from(ADAPTER_NAME),
        kind: String::from("gui_observer"),
        status: String::from(status),
        detail: String::from(detail),
        checked_at_ms,
        capabilities: readonly_capabilities(true, sidecar.is_some()),
        dependency_failures,
        provenance,
        probes,
    }
}

pub fn adapter_descriptor() -> ExecutorAdapterDescriptor {
    ExecutorAdapterDescriptor {
        id: String::from(ADAPTER_ID),
        display_name: String::from(ADAPTER_NAME),
        kind: String::from("gui_observer"),
        capabilities: vec![
            executor_capability(
                "discover_gui_observer_dependencies",
                true,
                "Detects UIA-related runtime dependencies and provenance",
            ),
            executor_capability(
                "capture_uia_snapshot",
                true,
                "Writes a read-only UIA artifact or dependency failure artifact",
            ),
            executor_capability(
                "gui_actions",
                false,
                "GUI click/input/scroll actions are intentionally not registered",
            ),
        ],
        actions: Vec::new(),
        probes: vec![ExecutorProbe::Path {
            probe_id: String::from("uia-core-dll"),
            path: windows_system32_path("UIAutomationCore.dll")
                .display()
                .to_string(),
            require_file: true,
        }],
    }
}

pub fn capture_snapshot() -> Result<WindowsUiaSnapshotResult, String> {
    let status = adapter_status();
    let snapshot_id = new_snapshot_id();
    let root = artifact_root(&snapshot_id);
    let snapshots_dir = root.join("snapshots");
    fs::create_dir_all(&snapshots_dir)
        .map_err(|error| format!("create UIA snapshot artifact dir: {error}"))?;

    let focused_window_path = snapshots_dir.join("focused_window.json");
    let provider_coverage_path = root.join("provider_coverage.json");
    let alignment_report_path = root.join("alignment_report.json");
    let manifest_path = root.join("manifest.json");

    let window_facts = collect_window_facts();
    write_json(
        &focused_window_path,
        &json!({
            "snapshot_id": snapshot_id,
            "captured_at_ms": now_ms(),
            "read_only": true,
            "privacy": {
                "raw_window_titles_stored": false,
                "window_title_representation": "sha256,length,present"
            },
            "windows": window_facts,
            "provenance": ["powershell:Get-Process"]
        }),
    )?;

    write_json(
        &provider_coverage_path,
        &json!({
            "snapshot_id": snapshot_id,
            "adapter_id": ADAPTER_ID,
            "status": status.status,
            "probes": status.probes,
            "dependency_failures": status.dependency_failures,
            "capabilities": status.capabilities,
            "provenance": status.provenance
        }),
    )?;

    write_json(
        &alignment_report_path,
        &json!({
            "snapshot_id": snapshot_id,
            "status": "not_run",
            "detail": "No screenshot/OCR alignment is performed by the first read-only UIA adapter slice",
            "read_only": true,
            "provenance": ["executor_registry:windows_uia:first_slice"]
        }),
    )?;

    let has_sidecar_failure = status
        .dependency_failures
        .iter()
        .any(|failure| failure.dependency == "flaui_sidecar");
    let snapshot_status = if has_sidecar_failure {
        "dependency_failed"
    } else {
        "captured"
    };
    let detail = if has_sidecar_failure {
        "Wrote read-only dependency/provenance artifact; FlaUI sidecar snapshot is not installed"
    } else {
        "Wrote read-only UIA discovery artifact"
    };

    let manifest = SnapshotManifest {
        adapter_id: String::from(ADAPTER_ID),
        snapshot_id: snapshot_id.clone(),
        created_at_ms: now_ms(),
        status: String::from(snapshot_status),
        detail: String::from(detail),
        read_only: true,
        artifacts: SnapshotArtifacts {
            focused_window: focused_window_path.display().to_string(),
            provider_coverage: provider_coverage_path.display().to_string(),
            alignment_report: alignment_report_path.display().to_string(),
        },
        dependency_failures: status.dependency_failures.clone(),
        capabilities: status.capabilities.clone(),
        provenance: status.provenance.clone(),
    };
    write_json(&manifest_path, &manifest)?;

    Ok(WindowsUiaSnapshotResult {
        adapter_id: String::from(ADAPTER_ID),
        snapshot_id,
        status: String::from(snapshot_status),
        detail: String::from(detail),
        artifact_root: root.display().to_string(),
        manifest_path: manifest_path.display().to_string(),
        focused_window_path: focused_window_path.display().to_string(),
        provider_coverage_path: provider_coverage_path.display().to_string(),
        alignment_report_path: alignment_report_path.display().to_string(),
        dependency_failures: manifest.dependency_failures,
        capabilities: manifest.capabilities,
        provenance: manifest.provenance,
    })
}

pub fn read_snapshot(snapshot_id: &str) -> Result<serde_json::Value, String> {
    validate_snapshot_id(snapshot_id)?;
    let path = artifact_root(snapshot_id).join("manifest.json");
    let text = fs::read_to_string(&path)
        .map_err(|error| format!("read UIA snapshot manifest {}: {error}", path.display()))?;
    serde_json::from_str(&text)
        .map_err(|error| format!("parse UIA snapshot manifest {}: {error}", path.display()))
}

pub fn collect_window_facts() -> Vec<WindowsUiaWindowFact> {
    let rows = query_visible_windows().unwrap_or_default();
    rows.into_iter()
        .take(MAX_WINDOW_FACTS)
        .map(window_fact_from_raw)
        .collect()
}

fn readonly_capabilities(
    discovery_available: bool,
    sidecar_available: bool,
) -> Vec<WindowsUiaCapability> {
    vec![
        WindowsUiaCapability {
            name: String::from("discover_gui_observer_dependencies"),
            available: discovery_available,
            detail: String::from("Detects UIA-related runtime dependencies and provenance"),
            provenance: vec![String::from("executor_registry:windows_uia")],
        },
        WindowsUiaCapability {
            name: String::from("capture_uia_snapshot"),
            available: true,
            detail: if sidecar_available {
                String::from("Captures a read-only UIA snapshot artifact")
            } else {
                String::from("Returns a read-only dependency failure artifact until sidecar exists")
            },
            provenance: vec![String::from("tauri_command:capture_uia_snapshot")],
        },
        WindowsUiaCapability {
            name: String::from("gui_actions"),
            available: false,
            detail: String::from("GUI click/input/scroll actions are intentionally not registered"),
            provenance: vec![String::from("rp9:read_only_boundary")],
        },
    ]
}

fn window_fact_from_raw(row: RawWindowRow) -> WindowsUiaWindowFact {
    let title = row.main_window_title.unwrap_or_default();
    let process_name = row
        .process_name
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| String::from("unknown"));
    WindowsUiaWindowFact {
        process_name,
        pid_hash: hash_text(&row.id.map(|value| value.to_string()).unwrap_or_default()),
        window_handle_hash: hash_text(
            &row.main_window_handle
                .map(|value| value.to_string())
                .unwrap_or_default(),
        ),
        executable_path_present: row
            .path
            .map(|value| !value.trim().is_empty())
            .unwrap_or(false),
        title_present: !title.trim().is_empty(),
        title_len: title.chars().count(),
        title_sha256: if title.trim().is_empty() {
            None
        } else {
            Some(hash_text(&title))
        },
    }
}

fn query_visible_windows() -> Result<Vec<RawWindowRow>, String> {
    let script = r#"
$rows = Get-Process | Where-Object { $_.MainWindowHandle -ne 0 } |
  Select-Object -First 40 `
    @{Name='ProcessName';Expression={$_.ProcessName}},
    @{Name='Id';Expression={$_.Id}},
    @{Name='Path';Expression={$_.Path}},
    @{Name='MainWindowTitle';Expression={$_.MainWindowTitle}},
    @{Name='MainWindowHandle';Expression={$_.MainWindowHandle.ToInt64()}}
$rows | ConvertTo-Json -Depth 3 -Compress
"#;
    let output = run_powershell(script)?;
    parse_powershell_json_rows(&output)
}

fn parse_powershell_json_rows(output: &str) -> Result<Vec<RawWindowRow>, String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let value: serde_json::Value =
        serde_json::from_str(trimmed).map_err(|error| format!("parse window JSON: {error}"))?;
    if value.is_array() {
        serde_json::from_value(value).map_err(|error| format!("decode window rows: {error}"))
    } else {
        serde_json::from_value(value)
            .map(|row| vec![row])
            .map_err(|error| format!("decode window row: {error}"))
    }
}

fn count_visible_windows() -> Result<usize, String> {
    query_visible_windows().map(|rows| rows.len())
}

fn probe_dotnet_uia_assemblies() -> bool {
    let script = r#"
try {
  Add-Type -AssemblyName UIAutomationClient -ErrorAction Stop
  Add-Type -AssemblyName UIAutomationTypes -ErrorAction Stop
  'true'
} catch {
  'false'
}
"#;
    run_powershell(script)
        .map(|output| output.trim().eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

fn discover_sidecar() -> Option<PathBuf> {
    let candidates = [
        PathBuf::from("resources").join("windows-uia-sidecar.exe"),
        PathBuf::from("resources").join("flaui-sidecar.exe"),
    ];
    for candidate in candidates {
        if candidate.exists() {
            return Some(candidate);
        }
    }

    let script = r#"
$cmd = Get-Command flaui-sidecar.exe -ErrorAction SilentlyContinue
if ($cmd) { $cmd.Source }
"#;
    run_powershell(script)
        .ok()
        .map(|output| output.trim().to_string())
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
}

fn run_powershell(script: &str) -> Result<String, String> {
    let output = Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ])
        .output()
        .map_err(|error| format!("run powershell probe: {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "powershell probe exited {:?}: {}",
            output.status.code(),
            bounded_excerpt(&stderr)
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

fn windows_system32_path(file_name: &str) -> PathBuf {
    std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
        .join("System32")
        .join(file_name)
}

fn artifact_root(snapshot_id: &str) -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("cozmio")
        .join("perception")
        .join("interaction")
        .join(snapshot_id)
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            format!(
                "create UIA artifact parent directory {}: {error}",
                parent.display()
            )
        })?;
    }
    let body = serde_json::to_string_pretty(value)
        .map_err(|error| format!("serialize UIA artifact {}: {error}", path.display()))?;
    fs::write(path, body).map_err(|error| format!("write UIA artifact {}: {error}", path.display()))
}

fn validate_snapshot_id(snapshot_id: &str) -> Result<(), String> {
    let valid = snapshot_id.starts_with("uia-")
        && snapshot_id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-');
    if valid {
        Ok(())
    } else {
        Err(String::from("invalid UIA snapshot id"))
    }
}

fn new_snapshot_id() -> String {
    let random = uuid::Uuid::new_v4().to_string().replace('-', "");
    let suffix: String = random.chars().take(8).collect();
    format!("uia-{}-{}", now_ms(), suffix)
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn hash_text(value: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"cozmio-windows-uia:");
    hasher.update(value.as_bytes());
    hex::encode(hasher.finalize())
}

fn bounded_excerpt(value: &str) -> String {
    value.chars().take(240).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_fact_hashes_title_without_storing_raw_title() {
        let row = RawWindowRow {
            process_name: Some(String::from("notepad")),
            id: Some(1234),
            path: Some(String::from(r"C:\Windows\notepad.exe")),
            main_window_title: Some(String::from("private notes.txt - Notepad")),
            main_window_handle: Some(5678),
        };

        let fact = window_fact_from_raw(row);

        assert_eq!(fact.process_name, "notepad");
        assert!(fact.title_present);
        assert_eq!(
            fact.title_len,
            "private notes.txt - Notepad".chars().count()
        );
        assert!(fact.title_sha256.is_some());
        assert_ne!(
            fact.title_sha256.unwrap(),
            "private notes.txt - Notepad".to_string()
        );
        assert!(fact.executable_path_present);
    }

    #[test]
    fn parses_single_powershell_window_row() {
        let rows = parse_powershell_json_rows(
            r#"{"ProcessName":"app","Id":7,"Path":null,"MainWindowTitle":"","MainWindowHandle":9}"#,
        )
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].process_name.as_deref(), Some("app"));
    }

    #[test]
    fn rejects_path_traversal_snapshot_ids() {
        assert!(validate_snapshot_id("uia-1234-abcd").is_ok());
        assert!(validate_snapshot_id("uia-../secret").is_err());
        assert!(validate_snapshot_id("other-1234").is_err());
    }

    #[test]
    fn capture_snapshot_writes_manifest_artifact() {
        let result = capture_snapshot().unwrap();
        let manifest = std::fs::read_to_string(&result.manifest_path).unwrap();
        assert!(manifest.contains("\"adapter_id\": \"windows-uia\""));
        assert!(manifest.contains("\"read_only\": true"));
        assert!(std::path::Path::new(&result.focused_window_path).exists());
        assert!(std::path::Path::new(&result.provider_coverage_path).exists());
        assert!(std::path::Path::new(&result.alignment_report_path).exists());
    }
}
