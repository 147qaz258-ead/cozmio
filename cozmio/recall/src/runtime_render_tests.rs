use super::*;
mod tests {
    use super::*;
    use crate::runtime_context::entry::RuntimeState;
    use crate::runtime_context::providers::{
        build_recall_runtime_context, build_recall_runtime_context_parts, build_resident_content,
    };

    // ---- Resident context rendering tests (RP-1) ----

    #[test]
    fn render_resident_context_contains_identity_and_working_memory_tags() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = build_resident_content(tmp.path(), None);
        let rendered = render_resident_context(&ctx);

        assert!(
            rendered.contains("<identity>"),
            "Missing <identity> tag:\n{}",
            rendered,
        );
        assert!(
            rendered.contains("</identity>"),
            "Missing </identity> tag:\n{}",
            rendered,
        );
        assert!(
            rendered.contains("<working-memory>"),
            "Missing <working-memory> tag:\n{}",
            rendered,
        );
        assert!(
            rendered.contains("</working-memory>"),
            "Missing </working-memory> tag:\n{}",
            rendered,
        );
    }

    #[test]
    fn render_resident_context_contains_runtime_state() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = build_resident_content(tmp.path(), None);
        let rendered = render_resident_context(&ctx);

        assert!(
            rendered.contains("<runtime-state>"),
            "Missing <runtime-state> tag:\n{}",
            rendered,
        );
        assert!(
            rendered.contains("working_token_estimate:"),
            "Missing working_token_estimate:\n{}",
            rendered,
        );
        assert!(
            rendered.contains("evidence_line_count:"),
            "Missing evidence_line_count:\n{}",
            rendered,
        );
    }

    #[test]
    fn render_resident_context_includes_maintenance_when_over_threshold() {
        let tmp = tempfile::tempdir().unwrap();
        let memory = tmp.path().join("memory");
        std::fs::create_dir_all(&memory).unwrap();
        // Write large content to push tokens over 900
        std::fs::write(memory.join("working.md"), "x".repeat(4000)).unwrap();

        let ctx = build_resident_content(tmp.path(), None);
        let rendered = render_resident_context(&ctx);

        assert!(
            rendered.contains("<maintenance-opportunity>"),
            "Missing <maintenance-opportunity> when over threshold:\n{}",
            rendered,
        );
    }

    #[test]
    fn render_resident_context_no_maintenance_when_under_threshold() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = build_resident_content(tmp.path(), None);
        let rendered = render_resident_context(&ctx);

        assert!(
            !rendered.contains("<maintenance-opportunity>"),
            "Should not have <maintenance-opportunity> when under threshold:\n{}",
            rendered,
        );
    }

    #[test]
    fn render_resident_context_today_evidence_conditional() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = build_resident_content(tmp.path(), None);
        let rendered = render_resident_context(&ctx);

        // Without a today file, there should be no <today-evidence>
        assert!(
            !rendered.contains("<today-evidence>"),
            "Should not have <today-evidence> when no today file:\n{}",
            rendered,
        );

        // Create today file
        let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
        let days = tmp.path().join("state").join("world").join("days");
        std::fs::create_dir_all(&days).unwrap();
        std::fs::write(days.join(format!("{}.md", today)), "Something happened.\n").unwrap();

        let ctx2 = build_resident_content(tmp.path(), None);
        let rendered2 = render_resident_context(&ctx2);
        assert!(
            rendered2.contains("<today-evidence>"),
            "Should have <today-evidence> when today file exists:\n{}",
            rendered2,
        );
    }

    #[test]
    fn render_runtime_state_formats_correctly() {
        let state = RuntimeState {
            now_rfc3339: "2026-06-20T12:00:00Z".to_string(),
            working_token_estimate: 42,
            evidence_line_count: 7,
        };
        let rendered = render_runtime_state(&state);
        assert!(rendered.contains("<runtime-state>"));
        assert!(rendered.contains("now: 2026-06-20T12:00:00Z"));
        assert!(rendered.contains("working_token_estimate: 42"));
        assert!(rendered.contains("evidence_line_count: 7"));
        assert!(rendered.contains("</runtime-state>"));
    }

    // ---- Directory-entry ladder rendering tests (existing) ----

    #[test]
    fn rendered_context_does_not_contain_absolute_data_dir() {
        let data_dir = std::path::Path::new("/tmp/test-cozmio-data");
        let ctx = build_recall_runtime_context(data_dir, "test-session");
        let rendered = render_recall_runtime_context(&ctx);

        assert!(
            !rendered.contains("/tmp/test-cozmio-data"),
            "Rendered context should not contain absolute data_dir path, got:\n{}",
            rendered,
        );
    }

    #[test]
    fn rendered_context_has_capability_roots_section() {
        let data_dir = std::path::Path::new("/tmp/test");
        let ctx = build_recall_runtime_context(data_dir, "s1");
        let rendered = render_recall_runtime_context(&ctx);

        assert!(
            rendered.contains("## Capability Roots"),
            "Missing Capability Roots section:\n{}",
            rendered,
        );
        assert!(
            rendered.contains("## World Entrypoints"),
            "Missing World Entrypoints section:\n{}",
            rendered,
        );
        assert!(
            rendered.contains("## Memory Entrypoints"),
            "Missing Memory Entrypoints section:\n{}",
            rendered,
        );
    }

    #[test]
    fn rendered_context_mentions_expected_entry_paths() {
        let data_dir = std::path::Path::new("/tmp/test");
        let ctx = build_recall_runtime_context(data_dir, "s1");
        let rendered = render_recall_runtime_context(&ctx);

        let expected_paths = [
            "world/current.md",
            "world/days/",
            "memory/MEMORY.md",
            "memory/USER.md",
            "memory/world.md",
            "memory/workflow.md",
            "memory/project.md",
        ];
        for path in &expected_paths {
            assert!(
                rendered.contains(path),
                "Rendered context missing expected path '{}':\n{}",
                path,
                rendered,
            );
        }
        assert!(
            !rendered.contains("state/world/current.md"),
            "Rendered context must use model-callable world/ paths:\n{}",
            rendered,
        );
        assert!(!rendered.contains("memory/user.md"));
        assert!(!rendered.contains("memory/profile.md"));
    }

    #[test]
    fn rendered_context_includes_context_bundle_sections() {
        let data_dir = std::path::Path::new("/tmp/test");
        let ctx = build_recall_runtime_context(data_dir, "s1");
        let rendered = render_recall_runtime_context(&ctx);

        assert!(
            rendered.contains("## Context Bundle Sections"),
            "Missing context bundle sections:\n{}",
            rendered,
        );
        assert!(
            rendered.contains("section_id: `context_entrypoints`"),
            "Missing context_entrypoints section id:\n{}",
            rendered,
        );
        assert!(
            rendered.contains("section_id: `tool_pool_guidance`"),
            "Missing tool_pool_guidance section id:\n{}",
            rendered,
        );
        assert!(
            rendered.contains(
                "Use the structured entries/roots as the active context entrypoint list."
            ),
            "Missing context_entrypoints body:\n{}",
            rendered,
        );
        assert!(
            rendered.contains("Model-visible tools, parameter schemas, and executable names come from the runtime tool registry."),
            "Missing tool_pool_guidance body:\n{}",
            rendered,
        );
        assert!(
            rendered.contains("schema_source=runtime_registry"),
            "Missing registry provenance metadata:\n{}",
            rendered,
        );
    }

    #[test]
    fn legacy_context_parts_helper_preserves_roots_and_entries() {
        let data_dir = std::path::Path::new("/tmp/test");
        let (roots, entries) = build_recall_runtime_context_parts(data_dir, "s1");

        assert!(!roots.is_empty());
        assert!(!entries.is_empty());
    }
}
