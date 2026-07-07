pub mod adapters;
pub mod catalog;
pub mod commands;
pub mod discovery;
pub mod events;
pub mod install;
pub mod probes;
pub mod registry;
pub mod team_runner;
pub mod team_types;
pub mod types;

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

pub use registry::{
    supported_actions_for_adapter, ClaudeRuntimeFacts, ExecutorRegistry, ExecutorRuntimeFacts,
    RelayRuntimeFacts,
};
pub use team_runner::run_team;
pub use team_types::{
    AgentRoutesConfig, ModelRouteConfig, TeamDiagnostic, TeamMemberRef, TeamProfile, TeamRunResult,
    TeamStartMode,
};
pub use types::{
    executor_action, executor_capability, ExecutorAction, ExecutorAdapterDescriptor,
    ExecutorAdapterInfo, ExecutorAdapterSnapshot, ExecutorCapability, ExecutorConnectionStatus,
    ExecutorControlResult, ExecutorEvent, ExecutorInstallJob, ExecutorInstallManifest,
    ExecutorInstallUserConfirmation, ExecutorPresenceState, ExecutorProbe, ExecutorProbeEvidence,
    ExecutorProbeResult, ExecutorProbeStatus, ExecutorRegistryAggregate,
};

pub const DEFAULT_PROBE_TIMEOUT_MS: u64 = 1_500;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AdapterStatus {
    Running,
    Installed,
    Installable,
    NotFound,
    Failed,
    UnsupportedPlatform,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdapterAction {
    pub name: String,
    pub enabled: bool,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveryEvidence {
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdapterDiscovery {
    pub adapter_id: String,
    pub display_name: String,
    pub kind: String,
    pub status: AdapterStatus,
    pub evidence: Vec<DiscoveryEvidence>,
    pub actions: Vec<AdapterAction>,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DiscoveryConfig {
    pub env: BTreeMap<String, String>,
    pub path_dirs: Vec<PathBuf>,
    pub command_paths: BTreeMap<String, PathBuf>,
    pub timeout: Duration,
    pub ollama_endpoint: String,
}

impl Default for DiscoveryConfig {
    fn default() -> Self {
        let env: BTreeMap<String, String> = std::env::vars().collect();
        let path_dirs = std::env::var_os("PATH")
            .map(|paths| std::env::split_paths(&paths).collect())
            .unwrap_or_default();
        let ollama_endpoint = env
            .get("COZMIO_OLLAMA_ENDPOINT")
            .cloned()
            .unwrap_or_else(|| String::from("http://127.0.0.1:11434/api/tags"));
        Self {
            env,
            path_dirs,
            command_paths: BTreeMap::new(),
            timeout: Duration::from_millis(DEFAULT_PROBE_TIMEOUT_MS),
            ollama_endpoint,
        }
    }
}

pub fn action(name: &str, enabled: bool, detail: &str) -> AdapterAction {
    AdapterAction {
        name: name.to_string(),
        enabled,
        detail: detail.to_string(),
    }
}

pub fn evidence(key: &str, value: impl Into<String>) -> DiscoveryEvidence {
    DiscoveryEvidence {
        key: key.to_string(),
        value: value.into(),
    }
}
