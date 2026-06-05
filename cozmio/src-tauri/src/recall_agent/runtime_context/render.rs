//! Renderer for runtime context into Markdown for the system prompt.

use super::entry::{ContextEntry, ContextRoot};

/// Assembled runtime context ready for rendering.
pub struct RecallRuntimeContext {
    pub roots: Vec<ContextRoot>,
    pub entries: Vec<ContextEntry>,
}

/// Render a `RecallRuntimeContext` into a Markdown string for the system prompt.
///
/// Groups entries by root_alias (world / memory / other) and renders
/// each section with capability annotations.
pub fn render_recall_runtime_context(ctx: &RecallRuntimeContext) -> String {
    let mut parts = Vec::new();

    // Render roots
    if !ctx.roots.is_empty() {
        let mut root_lines = vec!["## Capability Roots".to_string(), String::new()];
        for root in &ctx.roots {
            let caps = match (root.read, root.write) {
                (true, true) => "read/write",
                (true, false) => "read-only",
                (false, true) => "write-only",
                (false, false) => "none",
            };
            root_lines.push(format!("- `{}/` \u{2014} {}", root.root_alias, caps));
        }
        parts.push(root_lines.join("\n"));
    }

    // Render entries grouped by root_alias
    let mut world_entries: Vec<&ContextEntry> = Vec::new();
    let mut memory_entries: Vec<&ContextEntry> = Vec::new();
    let mut other_entries: Vec<&ContextEntry> = Vec::new();

    for entry in &ctx.entries {
        match entry.root_alias.as_str() {
            "world" => world_entries.push(entry),
            "memory" => memory_entries.push(entry),
            _ => other_entries.push(entry),
        }
    }

    if !world_entries.is_empty() {
        let mut lines = vec!["## World Entrypoints".to_string(), String::new()];
        lines.push(
            "- Use `read`, `grep`, or `glob` to load evidence before answering questions about past activity."
                .to_string(),
        );
        for e in &world_entries {
            lines.push(format!("- `{}` \u{2014} {}", e.display_path, e.affordance.text));
        }
        parts.push(lines.join("\n"));
    }

    if !memory_entries.is_empty() {
        let mut lines = vec!["## Memory Entrypoints".to_string(), String::new()];
        lines.push(
            "- Memory files are not injected by default. Read them only when the user's question needs that scope."
                .to_string(),
        );
        for e in &memory_entries {
            lines.push(format!("- `{}` \u{2014} {}", e.display_path, e.affordance.text));
        }
        parts.push(lines.join("\n"));
    }

    if !other_entries.is_empty() {
        let mut lines = vec!["## Other Entrypoints".to_string(), String::new()];
        for e in &other_entries {
            lines.push(format!("- `{}` \u{2014} {}", e.display_path, e.affordance.text));
        }
        parts.push(lines.join("\n"));
    }

    parts.push(
        "Use read / grep / glob to inspect content before answering.".to_string(),
    );

    parts.join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recall_agent::runtime_context::providers::build_recall_runtime_context;

    #[test]
    fn rendered_context_does_not_contain_absolute_data_dir() {
        let data_dir = std::path::Path::new("/tmp/test-cozmio-data");
        let (roots, entries) = build_recall_runtime_context(data_dir, "test-session");
        let ctx = RecallRuntimeContext { roots, entries };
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
        let (roots, entries) = build_recall_runtime_context(data_dir, "s1");
        let ctx = RecallRuntimeContext { roots, entries };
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
        let (roots, entries) = build_recall_runtime_context(data_dir, "s1");
        let ctx = RecallRuntimeContext { roots, entries };
        let rendered = render_recall_runtime_context(&ctx);

        let expected_paths = [
            "world/current.md",
            "world/days/",
            "memory/MEMORY.md",
            "memory/user.md",
            "memory/world.md",
            "memory/workflow.md",
        ];
        for path in &expected_paths {
            assert!(
                rendered.contains(path),
                "Rendered context missing expected path '{}':\n{}",
                path,
                rendered,
            );
        }
    }
}
