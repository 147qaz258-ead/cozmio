use crate::context_bundle::ContextBundle;

#[test]
fn recall_bundle_keeps_provider_ownership_out_of_recall() {
    let tmp = tempfile::tempdir().unwrap();
    let bundle = ContextBundle::for_recall_runtime(tmp.path());

    assert_eq!(bundle.owner_layer, "cozmio_context");
    assert!(bundle
        .entries
        .iter()
        .any(|entry| entry.display_path == "world/current.md"));
    assert!(bundle
        .entries
        .iter()
        .any(|entry| entry.display_path == "memory/MEMORY.md"));
}

#[test]
fn recall_bundle_contains_context_entrypoint_and_tool_guidance_sections() {
    let tmp = tempfile::tempdir().unwrap();
    let bundle = ContextBundle::for_recall_runtime(tmp.path());

    let section_ids: Vec<&str> = bundle
        .sections
        .iter()
        .map(|section| section.id.as_str())
        .collect();
    assert!(section_ids.contains(&"context_entrypoints"));
    assert!(section_ids.contains(&"tool_pool_guidance"));

    let tool_guidance = bundle
        .sections
        .iter()
        .find(|section| section.id == "tool_pool_guidance")
        .expect("tool guidance section");
    assert!(tool_guidance
        .metadata
        .contains(&"schema_source=runtime_registry".to_string()));
    assert!(tool_guidance.body.contains("tool registry"));
    assert!(!tool_guidance.body.contains("old_string=hello"));
    assert!(!tool_guidance.body.contains("grep pattern="));
}

#[test]
fn recall_system_prompt_does_not_embed_static_tool_parameter_examples() {
    let prompt = include_str!("../../recall/src/prompts/system.md");

    for banned in [
        "工具说明",
        "工具选择示例",
        "old_string=hello",
        "new_string=world",
        "grep pattern=",
        "file_path=memory/test.md",
        "bash command",
        "web_fetch url=",
        "https://doc.rust-lang.org",
    ] {
        assert!(
            !prompt.contains(banned),
            "system prompt still contains static tool example: {banned}"
        );
    }
}
