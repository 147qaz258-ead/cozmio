use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ExecutorPresenceState {
    Installed,
    Available,
    Running,
    NotFound,
    Installable,
    Installing,
    Failed,
    Disabled,
    UnsupportedPlatform,
}

impl ExecutorPresenceState {
    pub fn as_status(&self) -> &'static str {
        match self {
            Self::Installed => "installed",
            Self::Available => "available",
            Self::Running => "running",
            Self::NotFound => "not_found",
            Self::Installable => "installable",
            Self::Installing => "installing",
            Self::Failed => "failed",
            Self::Disabled => "disabled",
            Self::UnsupportedPlatform => "unsupported_platform",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExecutorCapability {
    pub name: String,
    pub available: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExecutorAction {
    pub name: String,
    pub available: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExecutorConnectionStatus {
    pub status: String,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExecutorAdapterInfo {
    pub id: String,
    pub adapter_id: String,
    pub display_name: String,
    pub kind: String,
    pub connection_status: ExecutorConnectionStatus,
    pub capabilities: Vec<ExecutorCapability>,
    pub last_event_at: Option<i64>,
    pub active_provider_session_id: Option<String>,
    pub unavailable: bool,
    pub presence_state: ExecutorPresenceState,
    pub presence: String,
    pub actions: Vec<ExecutorAction>,
    pub supported_actions: Vec<String>,
    pub discovery: Vec<ExecutorProbeResult>,
    pub evidence: Vec<ExecutorProbeResult>,
    pub install_manifest: Option<ExecutorInstallManifest>,
    pub install_job: Option<ExecutorInstallJob>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExecutorAdapterDescriptor {
    pub id: String,
    pub display_name: String,
    pub kind: String,
    pub capabilities: Vec<ExecutorCapability>,
    pub actions: Vec<ExecutorAction>,
    pub probes: Vec<ExecutorProbe>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExecutorAdapterSnapshot {
    pub source_class: String,
    pub command: String,
    pub checked_at_ms: i64,
    pub adapters: Vec<ExecutorAdapterInfo>,
    pub descriptors: Vec<ExecutorAdapterDescriptor>,
    pub catalog: Vec<crate::catalog::CatalogEntry>,
    pub install_jobs: Vec<ExecutorInstallJob>,
    pub aggregate: ExecutorRegistryAggregate,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct ExecutorRegistryAggregate {
    pub total_count: usize,
    pub installed_count: usize,
    pub available_count: usize,
    pub running_count: usize,
    pub not_found_count: usize,
    pub installable_count: usize,
    pub installing_count: usize,
    pub failed_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExecutorControlResult {
    pub adapter_id: String,
    pub action: String,
    pub accepted: bool,
    pub status: String,
    pub detail: String,
    pub session_id: Option<String>,
    pub event_ref: Option<String>,
    pub process_ref: Option<String>,
    pub supported_actions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ExecutorProbe {
    Path {
        probe_id: String,
        path: String,
        require_file: bool,
    },
    Env {
        probe_id: String,
        var_name: String,
        require_path_exists: bool,
    },
    Process {
        probe_id: String,
        process_name: String,
    },
    VersionCommand {
        probe_id: String,
        command: String,
        args: Vec<String>,
        timeout_ms: u64,
    },
    Port {
        probe_id: String,
        host: String,
        port: u16,
        timeout_ms: u64,
    },
}

impl ExecutorProbe {
    pub fn probe_id(&self) -> &str {
        match self {
            Self::Path { probe_id, .. }
            | Self::Env { probe_id, .. }
            | Self::Process { probe_id, .. }
            | Self::VersionCommand { probe_id, .. }
            | Self::Port { probe_id, .. } => probe_id,
        }
    }

    pub fn probe_kind(&self) -> &'static str {
        match self {
            Self::Path { .. } => "path",
            Self::Env { .. } => "env",
            Self::Process { .. } => "process",
            Self::VersionCommand { .. } => "version_command",
            Self::Port { .. } => "port",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ExecutorProbeStatus {
    Found,
    Missing,
    Failed,
    Timeout,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct ExecutorProbeEvidence {
    pub resolved_path: Option<String>,
    pub version: Option<String>,
    pub exit_code: Option<i32>,
    pub stdout_excerpt: Option<String>,
    pub stderr_excerpt: Option<String>,
    pub endpoint: Option<String>,
    pub process_name: Option<String>,
    pub env_var: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExecutorProbeResult {
    pub probe_id: String,
    pub probe_kind: String,
    pub status: ExecutorProbeStatus,
    pub evidence: ExecutorProbeEvidence,
    pub error: Option<String>,
    pub checked_at_ms: i64,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExecutorInstallManifest {
    pub adapter_id: String,
    pub source_kind: String,
    pub source_url: Option<String>,
    pub publisher: Option<String>,
    pub license: Option<String>,
    pub version: Option<String>,
    pub expected_hash: Option<String>,
    pub execution_policy: String,
    pub command_preview: Option<String>,
    pub requires_admin: bool,
    pub install_root: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExecutorInstallJob {
    pub job_id: String,
    pub adapter_id: String,
    pub phase: String,
    pub source_kind: String,
    pub source_url: Option<String>,
    pub publisher: Option<String>,
    pub license: Option<String>,
    pub version: Option<String>,
    pub expected_hash: Option<String>,
    pub command_preview: Option<String>,
    pub requires_admin: bool,
    pub install_root: Option<String>,
    pub user_confirmation: Option<ExecutorInstallUserConfirmation>,
    pub logs: Vec<String>,
    pub policy_status: String,
    pub policy_reason: Option<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub manifest: ExecutorInstallManifest,
    pub job_log_ref: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExecutorInstallUserConfirmation {
    pub confirmed_at_ms: i64,
    pub confirmation_kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExecutorEvent {
    pub event_id: String,
    pub adapter_id: String,
    pub event_kind: String,
    pub timestamp_ms: i64,
    pub process_ref: Option<String>,
    pub session_id: Option<String>,
    pub status: String,
    pub detail: Option<String>,
    pub artifact_ref: Option<String>,
}

pub fn executor_capability(name: &str, available: bool, detail: &str) -> ExecutorCapability {
    ExecutorCapability {
        name: name.to_string(),
        available,
        detail: detail.to_string(),
    }
}

pub fn executor_action(name: &str, available: bool, detail: &str) -> ExecutorAction {
    ExecutorAction {
        name: name.to_string(),
        available,
        detail: detail.to_string(),
    }
}
