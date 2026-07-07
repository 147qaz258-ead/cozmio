use crate::runtime::lifecycle::{ServiceHealth, ServiceState};
use crate::runtime::startup_report_catalog::{
    agent_surface_reports, migration_unit_reports, source_repo_root,
};
use crate::runtime::startup_report_services::{service_report, service_state_label};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeStartupReport {
    pub contract_version: u32,
    pub generated_at: String,
    pub app_running_state: String,
    pub data_root: String,
    pub services: Vec<RuntimeServiceReport>,
    pub agent_surfaces: Vec<RuntimeAgentSurfaceReport>,
    pub migration_units: Vec<RuntimeMigrationUnitReport>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeServiceReport {
    pub name: String,
    pub critical: bool,
    pub state: String,
    pub waits_for_running: bool,
    pub effect: String,
    pub data_refs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeAgentSurfaceReport {
    pub id: String,
    pub label: String,
    pub start_mode: String,
    pub service_ref: Option<String>,
    pub service_state: Option<String>,
    pub context_entry: String,
    pub tool_entry: String,
    pub data_refs: Vec<String>,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeMigrationReadiness {
    ActiveRust,
    ActiveRustRuntime,
    CompiledNoRuntimeEntrypoint,
    MigrationSource,
    ReferenceOnly,
    WorkspacePlaceholder,
    DeprecatedSourcePath,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeMigrationUnitReport {
    pub id: String,
    pub path: String,
    pub exists_in_source_tree: bool,
    pub readiness: RuntimeMigrationReadiness,
    pub wiring: String,
    pub next_action: String,
}

pub fn build_runtime_startup_report(
    service_health: Vec<ServiceHealth>,
) -> Result<RuntimeStartupReport, String> {
    let data_root = crate::runtime::config::data_root_dir()?;
    let generated_at = chrono::Utc::now().to_rfc3339();
    let service_state = service_state_map(&service_health);
    let repo_root = source_repo_root();

    Ok(RuntimeStartupReport {
        contract_version: 1,
        generated_at,
        app_running_state: if crate::runtime::app_running::is_running() {
            "Running".to_string()
        } else {
            "Stopped".to_string()
        },
        data_root: data_root.to_string_lossy().into_owned(),
        services: service_health
            .into_iter()
            .map(|health| service_report(health, &data_root))
            .collect(),
        agent_surfaces: agent_surface_reports(&service_state, &data_root),
        migration_units: migration_unit_reports(&repo_root),
    })
}

#[tauri::command]
pub fn runtime_get_startup_report(
    service_manager: tauri::State<std::sync::Mutex<crate::runtime::lifecycle::ServiceManager>>,
) -> Result<RuntimeStartupReport, String> {
    let service_health = match service_manager.lock() {
        Ok(manager) => manager.health_check(),
        Err(poisoned) => {
            log::error!("[LOCK_POISON] service manager lock poisoned, recovering");
            poisoned.into_inner().health_check()
        }
    };
    build_runtime_startup_report(service_health)
}

fn service_state_map(services: &[ServiceHealth]) -> BTreeMap<String, String> {
    services
        .iter()
        .map(|health| (health.name.clone(), service_state_label(&health.state)))
        .collect()
}
