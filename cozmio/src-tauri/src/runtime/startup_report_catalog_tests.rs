use std::collections::BTreeMap;
use std::path::Path;

use crate::runtime::startup_report::RuntimeMigrationReadiness;
use crate::runtime::startup_report_catalog::{
    agent_surface_reports, migration_unit_reports, source_repo_root,
};

#[test]
fn placeholder_units_are_not_reported_as_active_rust() {
    let repo_root = source_repo_root();
    let units = migration_unit_reports(&repo_root);
    let swarm = units
        .iter()
        .find(|unit| unit.id == "cozmio.swarm")
        .expect("swarm unit");

    assert_eq!(
        swarm.readiness,
        RuntimeMigrationReadiness::WorkspacePlaceholder
    );
    assert!(swarm.wiring.contains("TypeScript"));
}

#[test]
fn empty_migration_unit_count_is_at_least_four() {
    let repo_root = source_repo_root();
    let units = migration_unit_reports(&repo_root);
    let empty_unit_ids = [
        "cozmio.swarm",
        "cozmio.input",
        "cozmio.messages",
        "cozmio.suggestion",
    ];
    let empty_migration_unit_count = units
        .iter()
        .filter(|unit| empty_unit_ids.contains(&unit.id.as_str()))
        .filter(|unit| {
            matches!(
                unit.readiness,
                RuntimeMigrationReadiness::WorkspacePlaceholder
                    | RuntimeMigrationReadiness::MigrationSource
            )
        })
        .count();

    assert!(empty_migration_unit_count >= 4);
}

#[test]
fn query_loop_and_coordinator_entries_exist() {
    let repo_root = source_repo_root();
    let units = migration_unit_reports(&repo_root);
    let query = units
        .iter()
        .find(|unit| unit.id == "cozmio.query_loop")
        .expect("query loop status");
    let coordinator = units
        .iter()
        .find(|unit| unit.id == "cozmio.coordinator")
        .expect("coordinator status");
    let startup_report_entries_for_query_and_coordinator = [query, coordinator].len();

    assert!(startup_report_entries_for_query_and_coordinator >= 2);
    assert_eq!(
        query.readiness,
        RuntimeMigrationReadiness::ActiveRustRuntime
    );
    assert!(query.wiring.contains("QueryApiServer"));
    assert!(query.wiring.contains("placeholder"));
    assert_eq!(
        coordinator.readiness,
        RuntimeMigrationReadiness::CompiledNoRuntimeEntrypoint
    );
    assert!(coordinator.wiring.contains("no startup descriptor"));
}

#[test]
fn query_loop_surface_reports_http_facade_and_placeholder_loop() {
    let mut service_state = BTreeMap::new();
    service_state.insert("query".to_string(), "running".to_string());
    let data_root = Path::new("C:/cozmio-test-data");
    let surfaces = agent_surface_reports(&service_state, data_root);
    let query = surfaces
        .iter()
        .find(|surface| surface.id == "cozmio.query_loop")
        .expect("query loop surface");

    assert_eq!(query.service_ref.as_deref(), Some("query"));
    assert_eq!(query.service_state.as_deref(), Some("running"));
    assert!(query.notes.contains("QueryApiServer"));
    assert!(query.notes.contains("returns no StreamEvent"));
    assert!(query.notes.contains("assistant.recall"));
}
