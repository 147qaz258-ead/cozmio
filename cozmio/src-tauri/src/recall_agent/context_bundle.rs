//! Context Bundle Builder — entrypoint assembly for the Recall Agent.
//!
//! Assembles a small Markdown entrypoint map for the Recall Agent's
//! system prompt.
//!
//! The bundle replaces the `<world-snapshot>` placeholder in `system.md`
//! with runtime context entries so the model knows what world facts exist
//! and can use `read` / `grep` / `glob` to drill deeper.
//!
//! Rendering is delegated to `runtime_context::render`.
//!
//! Hard rules:
//! - No `FORBIDDEN_FIELDS` in output.
//! - No semantic interpretation — just entrypoints and mechanical facts.
//! - No model call — pure mechanical assembly.

use std::path::Path;

use crate::recall_agent::runtime_context;

/// Build a Markdown context bundle following the Consumption Ladder.
///
/// The bundle lists entrypoints; it does not inject world/memory file
/// bodies. Concrete evidence must be loaded by tools.
pub fn build_context_bundle(data_dir: &Path) -> String {
    build_context_bundle_for_session(data_dir, "default")
}

/// Build a context bundle with a specific session ID.
///
/// Delegates to `runtime_context` for root and entry assembly plus rendering.
pub fn build_context_bundle_for_session(data_dir: &Path, session_id: &str) -> String {
    let (roots, entries) = runtime_context::build_recall_runtime_context(data_dir, session_id);
    let ctx = runtime_context::RecallRuntimeContext { roots, entries };
    runtime_context::render_recall_runtime_context(&ctx)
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
            log::warn!(
                "[context_bundle] <world-snapshot> placeholder not found in system prompt"
            );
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
        let world = tmp.path().join("world");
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
            "event_count",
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
    fn build_context_bundle_for_session_works() {
        let tmp = tempfile::tempdir().unwrap();
        let bundle = build_context_bundle_for_session(tmp.path(), "test-session");
        // Should not panic, should produce output
        assert!(!bundle.is_empty());
    }
}
