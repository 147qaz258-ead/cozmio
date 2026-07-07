use super::*;

#[test]
fn manifest_contains_core_capabilities() {
    let specs = capability_specs();
    let ids: Vec<&str> = specs.iter().map(|spec| spec.id).collect();
    assert!(ids.contains(&"assistant.recall"));
    assert!(ids.contains(&"executor.session"));
    assert!(ids.contains(&"integration.registry"));
    assert!(ids.contains(&"settings.model"));
}

#[test]
fn capability_fields_are_mechanical() {
    let spec = capability_specs()
        .into_iter()
        .find(|item| item.id == "assistant.recall")
        .expect("assistant.recall spec");
    let capability = capability_from_spec(spec);
    assert_eq!(capability.status, RuntimeCapabilityStatus::Available);
    assert!(capability
        .command_refs
        .contains(&"recall_send_message".to_string()));
    assert!(capability
        .data_probe_refs
        .contains(&"runtime.log".to_string()));
}
