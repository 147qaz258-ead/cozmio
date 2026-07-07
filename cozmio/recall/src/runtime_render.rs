//! Renderer for runtime context into Markdown for the system prompt.

use super::entry::{ContextEntry, ContextRoot, ResidentContext};
use cozmio_context::ContextSection;

/// Assembled runtime context ready for rendering.
pub struct RecallRuntimeContext {
    pub roots: Vec<ContextRoot>,
    pub entries: Vec<ContextEntry>,
    pub sections: Vec<ContextSection>,
}

// ---------------------------------------------------------------------------
// Resident context renderer (RP-1)
// ---------------------------------------------------------------------------

/// Render a `ResidentContext` into a Markdown string for the system prompt.
///
/// Output structure:
/// ```markdown
/// ## Resident Context
///
/// <identity>
/// ...identity body...
/// </identity>
///
/// <working-memory>
/// ...working memory body...
/// </working-memory>
///
/// <today-evidence>
/// ...today evidence body (if present)...
/// </today-evidence>
///
/// <runtime-state>
/// now: <RFC3339 timestamp>
/// working_token_estimate: <N>
/// evidence_line_count: <N>
/// </runtime-state>
///
/// <maintenance-opportunity>
/// ...maintenance guide (if present)...
/// </maintenance-opportunity>
/// ```
pub fn render_resident_context(ctx: &ResidentContext) -> String {
    let mut parts = Vec::new();
    parts.push("## Resident Context".to_string());
    parts.push(String::new());

    // Content sections
    for content in &ctx.contents {
        parts.push(format!("<{}>", content.section_tag));
        parts.push(content.body.clone());
        parts.push(format!("</{}>", content.section_tag));
        parts.push(String::new());
    }

    // Runtime state
    parts.push(render_runtime_state(&ctx.runtime_state));
    parts.push(String::new());

    // Maintenance guide (conditional)
    if let Some(ref guide) = ctx.maintenance_guide {
        parts.push("<maintenance-opportunity>".to_string());
        parts.push(guide.clone());
        parts.push("</maintenance-opportunity>".to_string());
    }

    parts.join("\n")
}

/// Render the runtime state block.
fn render_runtime_state(state: &super::entry::RuntimeState) -> String {
    let mut parts = Vec::new();
    parts.push("<runtime-state>".to_string());
    parts.push(format!("now: {}", state.now_rfc3339));
    parts.push(format!(
        "working_token_estimate: {}",
        state.working_token_estimate
    ));
    parts.push(format!(
        "evidence_line_count: {}",
        state.evidence_line_count
    ));
    parts.push("</runtime-state>".to_string());
    parts.join("\n")
}

// ---------------------------------------------------------------------------
// Directory-entry ladder renderer (existing)
// ---------------------------------------------------------------------------

/// Render a `RecallRuntimeContext` into a Markdown string for the system prompt.
///
/// Groups entries by root_alias (world / memory / other) and renders
/// each section with capability annotations.
pub fn render_recall_runtime_context(ctx: &RecallRuntimeContext) -> String {
    let mut parts = Vec::new();

    if !ctx.sections.is_empty() {
        parts.push(render_context_sections(&ctx.sections));
    }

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
            "world" | "state/world" => world_entries.push(entry),
            "memory" => memory_entries.push(entry),
            _ => other_entries.push(entry),
        }
    }

    if !world_entries.is_empty() {
        let mut lines = vec!["## World Entrypoints".to_string(), String::new()];
        lines.push("- Read or search these paths with model-visible generic tools.".to_string());
        for e in &world_entries {
            let metadata = render_metadata(e);
            lines.push(format!(
                "- `{}` \u{2014} {}{}",
                e.display_path, e.affordance.text, metadata
            ));
        }
        parts.push(lines.join("\n"));
    }

    if !memory_entries.is_empty() {
        let mut lines = vec!["## Memory Entrypoints".to_string(), String::new()];
        lines.push("- Read or search these paths only when the user's question needs long-term background.".to_string());
        for e in &memory_entries {
            let metadata = render_metadata(e);
            lines.push(format!(
                "- `{}` \u{2014} {}{}",
                e.display_path, e.affordance.text, metadata
            ));
        }
        parts.push(lines.join("\n"));
    }

    if !other_entries.is_empty() {
        let mut lines = vec!["## Other Entrypoints".to_string(), String::new()];
        for e in &other_entries {
            let metadata = render_metadata(e);
            lines.push(format!(
                "- `{}` \u{2014} {}{}",
                e.display_path, e.affordance.text, metadata
            ));
        }
        parts.push(lines.join("\n"));
    }

    parts.push(
        "Use model-visible generic tools from the registry to inspect evidence before answering."
            .to_string(),
    );

    parts.join("\n\n")
}

fn render_context_sections(sections: &[ContextSection]) -> String {
    let mut lines = vec!["## Context Bundle Sections".to_string(), String::new()];

    for section in sections {
        lines.push(format!("### {}", section.title));
        lines.push(format!("section_id: `{}`", section.id));
        if !section.metadata.is_empty() {
            lines.push(format!("provenance: {}", section.metadata.join(", ")));
        }
        lines.push(section.body.clone());
        lines.push(String::new());
    }

    lines.join("\n").trim_end().to_string()
}

fn render_metadata(entry: &ContextEntry) -> String {
    if entry.mechanical_metadata.is_empty() {
        String::new()
    } else {
        format!(" ({})", entry.mechanical_metadata.join(", "))
    }
}

#[cfg(test)]
#[path = "runtime_render_tests.rs"]
mod runtime_render_tests;
