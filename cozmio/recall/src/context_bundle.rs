//! Context Bundle Builder — entrypoint assembly for the Recall Agent.
//!
//! Assembles a small Markdown entrypoint map for the Recall Agent's
//! system prompt.
//!
//! The bundle replaces the `<world-snapshot>` placeholder in `system.md`
//! with runtime context entries so the model knows what world facts exist
//! and can use `read` / `grep` / `glob` to drill deeper.
//!
//! RP-1: The bundle now consists of two parts:
//! 1. Resident context — always-injected content (identity, working memory,
//!    today evidence, runtime state). Rendered first.
//! 2. Directory-entry ladder — capability roots and entrypoint descriptions.
//!    Rendered second.
//!
//! Rendering is delegated to `runtime_context::render`.
//!
//! Hard rules:
//! - No `FORBIDDEN_FIELDS` in output.
//! - No semantic interpretation — just entrypoints and mechanical facts.
//! - No model call — pure mechanical assembly.

use std::path::Path;

use crate::context_spine;
use crate::runtime_context;

/// Build a Markdown context bundle following the Consumption Ladder.
///
/// The bundle lists entrypoints; it does not inject world/memory file
/// bodies. Concrete evidence must be loaded by tools.
pub fn build_context_bundle(data_dir: &Path) -> String {
    build_context_bundle_for_session(data_dir, "default", None)
}

/// Build a context bundle with a specific session ID.
///
/// RP-1: Assembles resident context (identity, working memory, today evidence,
/// runtime state) first, then the directory-entry ladder (capability roots and
/// entrypoint descriptions).
///
/// RP-2: `user_message` is passed to `build_resident_content` for dynamic
/// token budget allocation (pure mechanical keyword matching).
pub fn build_context_bundle_for_session(
    data_dir: &Path,
    session_id: &str,
    user_message: Option<&str>,
) -> String {
    // RP-1: Resident content first (always-injected)
    // RP-2: Pass user_message for budget adjustment
    let resident_ctx = runtime_context::build_resident_content(data_dir, user_message);
    let resident_rendered = runtime_context::render_resident_context(&resident_ctx);

    // RP-3: Context spine (exploration entrypoint + grounding guide)
    let spine = context_spine::build_context_spine(data_dir, session_id);

    // Directory-entry ladder second (capability pointers)
    let ladder_ctx = runtime_context::build_recall_runtime_context(data_dir, session_id);
    let ladder_rendered = runtime_context::render_recall_runtime_context(&ladder_ctx);

    // Combine: resident content first, then spine, then directory entries
    format!("{}\n\n{}\n\n{}", resident_rendered, spine, ladder_rendered)
}

/// Replace the `<world-snapshot>` placeholder in the system prompt
/// with the actual context bundle content.
pub fn inject_context_bundle(prompt: &str, bundle: &str) -> String {
    let start_tag = "<world-snapshot>";
    let end_tag = "</world-snapshot>";

    let start = prompt.find(start_tag);
    let end = prompt.find(end_tag);

    match (start, end) {
        (Some(s), Some(e)) if s < e => {
            let before = &prompt[..s];
            let after = &prompt[e + end_tag.len()..];
            format!(
                "{}<world-snapshot>\n{}\n</world-snapshot>{}",
                before, bundle, after
            )
        }
        _ => {
            log::warn!("[context_bundle] <world-snapshot> placeholder not found in system prompt");
            prompt.to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inject_context_bundle_replaces_placeholder() {
        let prompt = "Hello\n<world-snapshot>\n（保留位）\n</world-snapshot>\nWorld";
        let bundle = "## 世界快照\n\nactual content";
        let result = inject_context_bundle(prompt, bundle);
        assert!(result.contains("actual content"));
        assert!(!result.contains("保留位"));
        assert!(result.contains("<world-snapshot>"));
        assert!(result.contains("</world-snapshot>"));
    }

    #[test]
    fn inject_context_bundle_noop_when_placeholder_missing() {
        let prompt = "No placeholder here";
        let bundle = "content";
        let result = inject_context_bundle(prompt, bundle);
        assert_eq!(result, "No placeholder here");
    }

    #[test]
    fn build_context_bundle_output_has_no_forbidden_metadata() {
        let tmp = tempfile::tempdir().unwrap();
        let world = tmp.path().join("state").join("world");
        let memory = tmp.path().join("memory");
        std::fs::create_dir_all(&world).unwrap();
        std::fs::create_dir_all(&memory).unwrap();
        std::fs::write(world.join("current.md"), "event_count: 5\n").unwrap();

        let bundle = build_context_bundle(tmp.path());

        let forbidden = [
            "exists",
            "missing",
            "bytes",
            "mtime",
            "KB",
            "refs",
            "%LOCALAPPDATA%",
            "C:\\Users",
            "~/.cozmio/",
            // FORBIDDEN_FIELDS from AGENTS.md
            "is_oscillating",
            "just_arrived",
            "last_switch_direction",
            "stuck",
            "task_stage",
            "user_intent",
            "workspace_hint",
            "urgency",
            "importance",
            "is_focused",
            "auto_remember_model_output",
        ];
        for bad in &forbidden {
            assert!(
                !bundle.contains(bad),
                "Rendered context must not contain forbidden metadata '{}', got:\n{}",
                bad,
                bundle,
            );
        }
        assert!(
            bundle.contains("event_count=5"),
            "Rendered context should include mechanical header facts, got:\n{}",
            bundle
        );
    }

    #[test]
    fn build_context_bundle_delegates_to_runtime_context() {
        let tmp = tempfile::tempdir().unwrap();
        let bundle = build_context_bundle(tmp.path());

        // The rendered context should contain sections from runtime_context::render
        assert!(
            bundle.contains("## Capability Roots"),
            "Missing Capability Roots section:\n{}",
            bundle,
        );
        assert!(
            bundle.contains("## World Entrypoints") || bundle.contains("## Memory Entrypoints"),
            "Missing expected entrypoint sections:\n{}",
            bundle,
        );
    }

    #[test]
    fn build_context_bundle_includes_runtime_context_sections() {
        let tmp = tempfile::tempdir().unwrap();
        let bundle = build_context_bundle(tmp.path());

        assert!(
            bundle.contains("section_id: `context_entrypoints`"),
            "Bundle missing context_entrypoints section:\n{}",
            bundle,
        );
        assert!(
            bundle.contains("section_id: `tool_pool_guidance`"),
            "Bundle missing tool_pool_guidance section:\n{}",
            bundle,
        );
    }

    #[test]
    fn build_context_bundle_for_session_works() {
        let tmp = tempfile::tempdir().unwrap();
        let bundle = build_context_bundle_for_session(tmp.path(), "test-session", None);
        // Should not panic, should produce output
        assert!(!bundle.is_empty());
    }

    // ---- RP-1: Resident context in bundle tests ----

    #[test]
    fn build_context_bundle_contains_identity_and_working_memory() {
        let tmp = tempfile::tempdir().unwrap();
        let bundle = build_context_bundle(tmp.path());

        // RP-1: bundle must contain resident context tags
        assert!(
            bundle.contains("<identity>"),
            "Bundle must contain <identity> tag, got:\n{}",
            bundle,
        );
        assert!(
            bundle.contains("</identity>"),
            "Bundle must contain </identity> tag, got:\n{}",
            bundle,
        );
        assert!(
            bundle.contains("<working-memory>"),
            "Bundle must contain <working-memory> tag, got:\n{}",
            bundle,
        );
        assert!(
            bundle.contains("</working-memory>"),
            "Bundle must contain </working-memory> tag, got:\n{}",
            bundle,
        );
    }

    #[test]
    fn build_context_bundle_resident_precedes_ladder() {
        let tmp = tempfile::tempdir().unwrap();
        let bundle = build_context_bundle(tmp.path());

        // RP-1: resident context (## Resident Context) should come before
        // directory-entry ladder (## Capability Roots)
        let resident_pos = bundle.find("## Resident Context");
        let ladder_pos = bundle.find("## Capability Roots");
        assert!(
            resident_pos.is_some(),
            "Missing ## Resident Context section"
        );
        assert!(ladder_pos.is_some(), "Missing ## Capability Roots section");
        assert!(
            resident_pos.unwrap() < ladder_pos.unwrap(),
            "Resident context should precede directory-entry ladder"
        );
    }

    #[test]
    fn build_context_bundle_contains_runtime_state() {
        let tmp = tempfile::tempdir().unwrap();
        let bundle = build_context_bundle(tmp.path());

        assert!(
            bundle.contains("<runtime-state>"),
            "Bundle must contain <runtime-state> tag, got:\n{}",
            bundle,
        );
        assert!(
            bundle.contains("working_token_estimate:"),
            "Bundle must contain working_token_estimate, got:\n{}",
            bundle,
        );
    }
}
