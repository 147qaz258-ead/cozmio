//! Mechanical entry structures for runtime context.
//!
//! These structures describe what entrypoints the Recall Agent has
//! to the world and memory layers. No semantic interpretation —
//! just paths, affordances, and read/write capabilities.
//!
//! Lives in cozmio_core to break the memory ↔ recall cyclic dependency.

/// A root directory or namespace that the Recall Agent can access.
#[derive(Debug, Clone)]
pub struct ContextRoot {
    /// Which module provides this root (e.g. "placeholder", "world_projector").
    pub provider: &'static str,
    /// Short alias for the root (e.g. "world", "memory").
    pub root_alias: String,
    /// Whether entries under this root can be read.
    pub read: bool,
    /// Whether entries under this root can be written.
    pub write: bool,
    /// Which path_validation resolver handles this root.
    pub resolver: &'static str,
}

/// A specific entrypoint file or path that the Recall Agent can access.
#[derive(Debug, Clone)]
pub struct ContextEntry {
    /// Which module provides this entry.
    pub provider: &'static str,
    /// The root this entry belongs to.
    pub root_alias: String,
    /// Human-readable relative path for display in the prompt.
    pub display_path: String,
    /// What this entry is good for — purely mechanical description.
    pub affordance: ContextAffordance,
    /// Mechanical facts from the entry header, such as counts or timestamps.
    /// This must not include file bodies or semantic interpretation.
    pub mechanical_metadata: Vec<String>,
    /// Whether this entry can be read.
    pub read: bool,
    /// Whether this entry can be written.
    pub write: bool,
}

/// Mechanical description of what a context entry is suitable for.
///
/// `text` must describe the *kind of query* this entry supports,
/// NOT facts about the entry's content. Forbidden fields:
/// exists, missing, mtime, bytes, size, contains, latest,
/// importance, user_intent, task_stage.
#[derive(Debug, Clone)]
pub struct ContextAffordance {
    pub text: String,
}

/// A single section of resident context that is always injected into
/// the system prompt, independent of the directory-entry ladder.
#[derive(Debug, Clone)]
pub struct ResidentContent {
    /// Tag name used in the rendered XML-like block.
    pub section_tag: String,
    /// The body text to inject.
    pub body: String,
}

/// Mechanical runtime state attached to every resident context.
#[derive(Debug, Clone)]
pub struct RuntimeState {
    /// Current wall-clock time in RFC3339 (seconds precision).
    pub now_rfc3339: String,
    /// Rough token estimate for the combined resident content.
    pub working_token_estimate: usize,
    /// Total non-empty lines across all resident content bodies.
    pub evidence_line_count: usize,
}

/// The full resident context bundle — always-injected content.
#[derive(Debug, Clone)]
pub struct ResidentContext {
    /// Ordered list of content sections.
    pub contents: Vec<ResidentContent>,
    /// Mechanical runtime facts.
    pub runtime_state: RuntimeState,
    /// Optional maintenance guide.
    pub maintenance_guide: Option<String>,
}
