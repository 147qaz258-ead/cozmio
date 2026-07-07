use super::discovery::{now_ms, DiscoveryEngine};
use super::types::{
    executor_action, executor_capability, ExecutorAction, ExecutorAdapterDescriptor,
    ExecutorAdapterInfo, ExecutorAdapterSnapshot, ExecutorConnectionStatus, ExecutorPresenceState,
    ExecutorProbe, ExecutorProbeResult, ExecutorProbeStatus, ExecutorRegistryAggregate,
};
use super::{catalog, install};

#[derive(Debug, Clone)]
pub struct ExecutorRuntimeFacts {
    pub relay: RelayRuntimeFacts,
    pub claude: ClaudeRuntimeFacts,
}

#[derive(Debug, Clone, Default)]
pub struct RelayRuntimeFacts {
    pub present: bool,
    pub status: Option<String>,
    pub error_message: Option<String>,
    pub session_id: Option<String>,
    pub updated_at: Option<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct ClaudeRuntimeFacts {
    pub connected: bool,
    pub detail: Option<String>,
    pub transcript_path_present: bool,
    pub session_id: Option<String>,
    pub received_at: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct ExecutorRegistry {
    descriptors: Vec<ExecutorAdapterDescriptor>,
    discovery_engine: DiscoveryEngine,
}

impl ExecutorRegistry {
    pub fn default_registry() -> Self {
        Self {
            descriptors: default_descriptors(),
            discovery_engine: DiscoveryEngine::new(),
        }
    }

    pub fn from_descriptors(descriptors: Vec<ExecutorAdapterDescriptor>) -> Self {
        Self {
            descriptors,
            discovery_engine: DiscoveryEngine::new(),
        }
    }

    pub fn descriptors(&self) -> &[ExecutorAdapterDescriptor] {
        &self.descriptors
    }

    pub fn snapshot(&self, facts: ExecutorRuntimeFacts) -> ExecutorAdapterSnapshot {
        let checked_at_ms = now_ms();
        let adapters = self
            .descriptors
            .iter()
            .map(|descriptor| self.adapter_info(descriptor, &facts))
            .collect::<Vec<_>>();
        let aggregate = aggregate(&adapters);
        ExecutorAdapterSnapshot {
            source_class: String::from("live"),
            command: String::from("list_executor_adapters"),
            checked_at_ms,
            adapters,
            descriptors: self.descriptors.clone(),
            catalog: catalog::built_in_catalog(),
            install_jobs: install::list_install_jobs(),
            aggregate,
        }
    }

    fn adapter_info(
        &self,
        descriptor: &ExecutorAdapterDescriptor,
        facts: &ExecutorRuntimeFacts,
    ) -> ExecutorAdapterInfo {
        let discovery = self.discovery_engine.run_all(&descriptor.probes);
        match descriptor.id.as_str() {
            "relay" => relay_adapter_info(descriptor, &facts.relay, discovery),
            "claude-code" => claude_code_adapter_info(descriptor, &facts.claude, discovery),
            "windows-uia" => windows_uia_adapter_info(descriptor, discovery),
            _ => generic_adapter_info(descriptor, discovery),
        }
    }
}

fn default_descriptors() -> Vec<ExecutorAdapterDescriptor> {
    vec![
        ExecutorAdapterDescriptor {
            id: String::from("relay"),
            display_name: String::from("Relay"),
            kind: String::from("execution_dispatch"),
            capabilities: vec![
                executor_capability(
                    "dispatch_session",
                    true,
                    "Existing relay dispatch commands are available",
                ),
                executor_capability(
                    "interrupt_session",
                    false,
                    "Availability depends on an active relay session",
                ),
                executor_capability(
                    "stream_progress",
                    false,
                    "Relay progress appears when a relay execution is active",
                ),
            ],
            actions: vec![executor_action(
                "cancel",
                true,
                "Relay interrupt uses the existing interrupt command",
            )],
            probes: Vec::new(),
        },
        ExecutorAdapterDescriptor {
            id: String::from("claude-code"),
            display_name: String::from("Claude Code"),
            kind: String::from("coding_agent"),
            capabilities: vec![
                executor_capability(
                    "hook_events",
                    false,
                    "Availability depends on Claude Code hook events",
                ),
                executor_capability(
                    "transcript_path",
                    false,
                    "Latest hook can include a transcript path",
                ),
                executor_capability(
                    "interrupt",
                    false,
                    "No Claude Code interrupt runtime consumer is registered",
                ),
            ],
            actions: Vec::new(),
            probes: vec![
                ExecutorProbe::VersionCommand {
                    probe_id: String::from("claude-code-version"),
                    command: String::from("claude"),
                    args: vec![String::from("--version")],
                    timeout_ms: 2_000,
                },
                ExecutorProbe::Process {
                    probe_id: String::from("claude-code-process"),
                    process_name: String::from("claude.exe"),
                },
            ],
        },
        crate::adapters::codex::adapter_descriptor(),
        crate::adapters::windows_uia::adapter_descriptor(),
        crate::adapters::playwright::adapter_descriptor(),
        crate::adapters::ollama::adapter_descriptor(),
    ]
}

fn relay_adapter_info(
    descriptor: &ExecutorAdapterDescriptor,
    relay: &RelayRuntimeFacts,
    discovery: Vec<ExecutorProbeResult>,
) -> ExecutorAdapterInfo {
    let relay_status = relay.status.as_deref().unwrap_or("idle");
    let session_id = relay.session_id.clone();
    let can_cancel = session_id.is_some()
        && matches!(
            relay_status,
            "connecting" | "dispatching" | "running" | "interrupting"
        );
    ExecutorAdapterInfo {
        id: descriptor.id.clone(),
        adapter_id: descriptor.id.clone(),
        display_name: descriptor.display_name.clone(),
        kind: descriptor.kind.clone(),
        connection_status: ExecutorConnectionStatus {
            status: relay_status.to_string(),
            detail: relay
                .error_message
                .clone()
                .or_else(|| Some(String::from("Manual execution dispatcher"))),
        },
        capabilities: vec![
            executor_capability(
                "dispatch_session",
                true,
                "Existing relay dispatch commands are available",
            ),
            executor_capability(
                "interrupt_session",
                can_cancel,
                if can_cancel {
                    "An active relay session can be interrupted"
                } else {
                    "No active relay session is available to interrupt"
                },
            ),
            executor_capability(
                "stream_progress",
                relay.present,
                "Relay progress appears when a relay execution is active",
            ),
        ],
        last_event_at: relay.updated_at,
        active_provider_session_id: session_id,
        unavailable: false,
        presence_state: if relay.present {
            ExecutorPresenceState::Running
        } else {
            ExecutorPresenceState::Available
        },
        presence: if relay.present {
            String::from("running")
        } else {
            String::from("available")
        },
        actions: vec![executor_action(
            "cancel",
            can_cancel,
            if can_cancel {
                "Active relay session can be interrupted"
            } else {
                "No active relay session is available"
            },
        )],
        supported_actions: if can_cancel {
            vec![String::from("cancel")]
        } else {
            Vec::new()
        },
        evidence: discovery.clone(),
        install_manifest: install::manifest_for_adapter(&descriptor.id),
        install_job: install::latest_install_job_for_adapter(&descriptor.id),
        discovery,
    }
}

fn claude_code_adapter_info(
    descriptor: &ExecutorAdapterDescriptor,
    claude: &ClaudeRuntimeFacts,
    discovery: Vec<ExecutorProbeResult>,
) -> ExecutorAdapterInfo {
    ExecutorAdapterInfo {
        id: descriptor.id.clone(),
        adapter_id: descriptor.id.clone(),
        display_name: descriptor.display_name.clone(),
        kind: descriptor.kind.clone(),
        connection_status: ExecutorConnectionStatus {
            status: if claude.connected {
                String::from("connected")
            } else {
                String::from("not_connected")
            },
            detail: claude
                .detail
                .clone()
                .or_else(|| discovery_detail(&discovery)),
        },
        capabilities: vec![
            executor_capability(
                "hook_events",
                claude.connected,
                "Claude Code hook event stream",
            ),
            executor_capability(
                "transcript_path",
                claude.transcript_path_present,
                "Latest hook includes a transcript path",
            ),
            executor_capability(
                "interrupt",
                false,
                "No Claude Code interrupt runtime consumer is registered",
            ),
        ],
        last_event_at: claude.received_at,
        active_provider_session_id: claude.session_id.clone(),
        unavailable: false,
        presence_state: if claude.connected {
            ExecutorPresenceState::Running
        } else {
            presence_from_probe_results(&discovery)
        },
        presence: if claude.connected {
            String::from("running")
        } else {
            presence_from_probe_results(&discovery)
                .as_status()
                .to_string()
        },
        actions: Vec::new(),
        supported_actions: Vec::new(),
        evidence: discovery.clone(),
        install_manifest: install::manifest_for_adapter(&descriptor.id),
        install_job: install::latest_install_job_for_adapter(&descriptor.id),
        discovery,
    }
}

fn generic_adapter_info(
    descriptor: &ExecutorAdapterDescriptor,
    discovery: Vec<ExecutorProbeResult>,
) -> ExecutorAdapterInfo {
    let presence_state = presence_from_probe_results(&discovery);
    let presence = presence_state.as_status().to_string();
    ExecutorAdapterInfo {
        id: descriptor.id.clone(),
        adapter_id: descriptor.id.clone(),
        display_name: descriptor.display_name.clone(),
        kind: descriptor.kind.clone(),
        connection_status: ExecutorConnectionStatus {
            status: presence_state.as_status().to_string(),
            detail: discovery_detail(&discovery),
        },
        capabilities: descriptor.capabilities.clone(),
        last_event_at: None,
        active_provider_session_id: None,
        unavailable: presence_state == ExecutorPresenceState::NotFound,
        presence_state,
        presence,
        actions: available_actions(&descriptor.actions),
        supported_actions: available_action_names(&descriptor.actions),
        evidence: discovery.clone(),
        install_manifest: install::manifest_for_adapter(&descriptor.id),
        install_job: install::latest_install_job_for_adapter(&descriptor.id),
        discovery,
    }
}

fn windows_uia_adapter_info(
    descriptor: &ExecutorAdapterDescriptor,
    discovery: Vec<ExecutorProbeResult>,
) -> ExecutorAdapterInfo {
    let status = crate::adapters::windows_uia::adapter_status();
    let presence_state = match status.status.as_str() {
        "available" => ExecutorPresenceState::Available,
        "installed" => ExecutorPresenceState::Installed,
        "running" => ExecutorPresenceState::Running,
        "unsupported_platform" => ExecutorPresenceState::UnsupportedPlatform,
        "failed" => ExecutorPresenceState::Failed,
        _ => presence_from_probe_results(&discovery),
    };
    let presence = presence_state.as_status().to_string();
    ExecutorAdapterInfo {
        id: descriptor.id.clone(),
        adapter_id: descriptor.id.clone(),
        display_name: descriptor.display_name.clone(),
        kind: descriptor.kind.clone(),
        connection_status: ExecutorConnectionStatus {
            status: presence_state.as_status().to_string(),
            detail: Some(format!(
                "{}; dependency_failures={}",
                status.detail,
                status.dependency_failures.len()
            )),
        },
        capabilities: status
            .capabilities
            .into_iter()
            .filter(|capability| capability.name != "gui_actions")
            .map(|capability| {
                executor_capability(&capability.name, capability.available, &capability.detail)
            })
            .collect(),
        last_event_at: Some(status.checked_at_ms / 1000),
        active_provider_session_id: None,
        unavailable: presence_state == ExecutorPresenceState::Failed,
        presence_state,
        presence,
        actions: Vec::new(),
        supported_actions: Vec::new(),
        evidence: discovery.clone(),
        install_manifest: install::manifest_for_adapter(&descriptor.id),
        install_job: install::latest_install_job_for_adapter(&descriptor.id),
        discovery,
    }
}

fn presence_from_probe_results(results: &[ExecutorProbeResult]) -> ExecutorPresenceState {
    if results.is_empty() {
        return ExecutorPresenceState::Available;
    }
    if results.iter().any(|result| {
        matches!(result.probe_kind.as_str(), "process" | "port")
            && result.status == ExecutorProbeStatus::Found
    }) {
        return ExecutorPresenceState::Running;
    }
    if results.iter().any(|result| {
        result.probe_kind == "version_command" && result.status == ExecutorProbeStatus::Found
    }) {
        return ExecutorPresenceState::Installed;
    }
    if results.iter().any(|result| {
        matches!(result.probe_kind.as_str(), "path" | "env")
            && result.status == ExecutorProbeStatus::Found
    }) {
        return ExecutorPresenceState::Available;
    }
    if results.iter().any(|result| {
        matches!(
            result.status,
            ExecutorProbeStatus::Failed | ExecutorProbeStatus::Timeout
        )
    }) {
        return ExecutorPresenceState::Failed;
    }
    ExecutorPresenceState::NotFound
}

fn discovery_detail(results: &[ExecutorProbeResult]) -> Option<String> {
    results
        .iter()
        .find(|result| result.status == ExecutorProbeStatus::Found)
        .map(|result| format!("{} probe found", result.probe_kind))
        .or_else(|| {
            results
                .iter()
                .find_map(|result| result.error.as_ref().map(|error| error.to_string()))
        })
}

fn available_actions(actions: &[ExecutorAction]) -> Vec<ExecutorAction> {
    actions
        .iter()
        .filter(|action| action.available)
        .cloned()
        .collect()
}

fn available_action_names(actions: &[ExecutorAction]) -> Vec<String> {
    actions
        .iter()
        .filter(|action| action.available)
        .map(|action| action.name.clone())
        .collect()
}

fn aggregate(adapters: &[ExecutorAdapterInfo]) -> ExecutorRegistryAggregate {
    let mut aggregate = ExecutorRegistryAggregate {
        total_count: adapters.len(),
        ..ExecutorRegistryAggregate::default()
    };
    for adapter in adapters {
        match adapter.presence_state {
            ExecutorPresenceState::Installed => aggregate.installed_count += 1,
            ExecutorPresenceState::Available => aggregate.available_count += 1,
            ExecutorPresenceState::Running => aggregate.running_count += 1,
            ExecutorPresenceState::NotFound => aggregate.not_found_count += 1,
            ExecutorPresenceState::Installable => aggregate.installable_count += 1,
            ExecutorPresenceState::Installing => aggregate.installing_count += 1,
            ExecutorPresenceState::Failed => aggregate.failed_count += 1,
            ExecutorPresenceState::Disabled | ExecutorPresenceState::UnsupportedPlatform => {
                aggregate.failed_count += 1
            }
        }
    }
    aggregate
}

pub fn supported_actions_for_adapter(
    adapter_id: &str,
    snapshot: &ExecutorAdapterSnapshot,
) -> Vec<String> {
    snapshot
        .adapters
        .iter()
        .find(|adapter| adapter.id == adapter_id)
        .map(|adapter| {
            adapter
                .actions
                .iter()
                .filter(|action| action.available)
                .map(|action| action.name.clone())
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> ExecutorRuntimeFacts {
        ExecutorRuntimeFacts {
            relay: RelayRuntimeFacts::default(),
            claude: ClaudeRuntimeFacts::default(),
        }
    }

    #[test]
    fn default_registry_returns_relay_and_claude_descriptors() {
        let registry = ExecutorRegistry::default_registry();
        let ids = registry
            .descriptors()
            .iter()
            .map(|descriptor| descriptor.id.as_str())
            .collect::<Vec<_>>();
        assert!(ids.contains(&"relay"));
        assert!(ids.contains(&"claude-code"));
        assert!(ids.contains(&"codex"));
        assert!(ids.contains(&"playwright"));
        assert!(ids.contains(&"ollama"));
    }

    #[test]
    fn snapshot_contains_registry_aggregate() {
        let registry = ExecutorRegistry::default_registry();
        let snapshot = registry.snapshot(facts());
        assert_eq!(snapshot.aggregate.total_count, snapshot.adapters.len());
        assert!(snapshot
            .adapters
            .iter()
            .any(|adapter| adapter.id == "relay"));
        assert!(snapshot
            .adapters
            .iter()
            .any(|adapter| adapter.id == "claude-code"));
    }

    #[test]
    fn missing_probe_does_not_become_installed() {
        let registry = ExecutorRegistry::from_descriptors(vec![ExecutorAdapterDescriptor {
            id: String::from("missing"),
            display_name: String::from("Missing"),
            kind: String::from("fixture"),
            capabilities: Vec::new(),
            actions: Vec::new(),
            probes: vec![ExecutorProbe::Path {
                probe_id: String::from("missing-path"),
                path: String::from("Z:\\cozmio-missing-executor-fixture.exe"),
                require_file: true,
            }],
        }]);
        let snapshot = registry.snapshot(facts());
        assert_eq!(
            snapshot.adapters[0].presence_state,
            ExecutorPresenceState::NotFound
        );
    }
}
