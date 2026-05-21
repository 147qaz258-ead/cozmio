use std::fs;
use std::path::PathBuf;

fn crate_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read_file(relative: &str) -> String {
    let path = crate_root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!("failed to read {}: {error}", path.display());
    })
}

/// Strip #[cfg(test)] blocks so we only inspect runtime code.
fn runtime_region(content: &str) -> String {
    let mut output = String::new();
    let mut skip_cfg_item = false;
    let mut brace_depth: i32 = 0;
    let mut saw_brace = false;

    for line in content.lines() {
        if line.trim() == "#[cfg(test)]" {
            skip_cfg_item = true;
            brace_depth = 0;
            saw_brace = false;
            continue;
        }

        if skip_cfg_item {
            for ch in line.chars() {
                match ch {
                    '{' => {
                        brace_depth += 1;
                        saw_brace = true;
                    }
                    '}' => brace_depth -= 1,
                    _ => {}
                }
            }
            if (!saw_brace && line.trim_end().ends_with(';')) || (saw_brace && brace_depth <= 0) {
                skip_cfg_item = false;
            }
            continue;
        }

        output.push_str(line);
        output.push('\n');
    }

    output
}

#[test]
fn no_forbidden_fields_in_fact_stream_schema() {
    let schema = read_file("src/fact_stream/schema.rs");
    let scene = read_file("src/scene_packet.rs");

    let forbidden = [
        "stay_duration",
        "stay_duration_seconds",
        "switches_in_last_minute",
        "rapid_switch_intervals",
        "rapid_switch_intervals_under_5s",
        "foreground_changed_within_5s",
        "is_oscillating",
        "stuck",
        "task_stage",
        "user_intent",
        "intent_label",
        "intent_confidence",
        "recommended_action",
        "value_judgment",
        "rescue_decision",
    ];

    // Check fact_stream WindowSnapshot struct fields (skip FORBIDDEN_FIELDS const definition and doc comments)
    let schema_struct_region: String = schema
        .lines()
        .take_while(|line| !line.contains("FORBIDDEN_FIELDS"))
        .filter(|line| !line.trim_start().starts_with("///"))
        .collect::<Vec<_>>()
        .join("\n");

    for field in &forbidden {
        assert!(
            !schema_struct_region.contains(field),
            "fact_stream::schema WindowSnapshot contains forbidden field: {field}"
        );
    }

    // Check ScenePacket struct fields (skip doc comments which may mention forbidden terms as documentation)
    let scene_struct_region: String = scene
        .lines()
        .take_while(|line| !line.contains("FORBIDDEN_FIELD_NAMES"))
        .filter(|line| !line.trim_start().starts_with("///"))
        .collect::<Vec<_>>()
        .join("\n");

    for field in &forbidden {
        assert!(
            !scene_struct_region.contains(field),
            "ScenePacket contains forbidden field: {field}"
        );
    }
}

#[test]
fn no_process_context_imports() {
    let files = [
        "src/main_loop.rs",
        "src/scene_packet.rs",
        "src/model_client.rs",
        "src/prompt_context/builder.rs",
        "src/prompt_context/formatters.rs",
        "src/prompt_context/tests.rs",
    ];

    for file in &files {
        let content = read_file(file);
        let runtime = runtime_region(&content);
        assert!(
            !runtime.contains("ProcessContext"),
            "{file} still references ProcessContext in runtime code"
        );
        assert!(
            !runtime.contains("compute_context"),
            "{file} still references compute_context in runtime code"
        );
    }
}

#[test]
fn no_rapid_switch_or_stay_duration_in_prompt_path() {
    let files = [
        "src/model_client.rs",
        "src/prompt_context/formatters.rs",
        "src/prompt_context/builder.rs",
    ];

    let forbidden_terms = [
        "rapid_switch",
        "stay_duration",
        "foreground_changed_within_5s",
        "switches_in_last_minute",
    ];

    for file in &files {
        let content = read_file(file);
        let runtime = runtime_region(&content);
        for term in &forbidden_terms {
            assert!(
                !runtime.to_ascii_lowercase().contains(term),
                "{file} contains forbidden old term in prompt path: {term}"
            );
        }
    }
}
