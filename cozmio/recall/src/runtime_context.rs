//! Runtime context module for the Recall Agent.
//!
//! Provides mechanical structures (roots + entries) that describe
//! what filesystem entrypoints the Recall Agent has access to,
//! and a renderer that converts them into Markdown for the system prompt.
//!
//! This module is intentionally mechanical — no semantic interpretation,
//! no content reading, no model calls. The model decides what to read
//! based on affordances.
//!
//! RP-1: Also provides `ResidentContext` and `build_resident_content` for
//! always-injected content that precedes the directory-entry ladder.

#[path = "runtime_entry.rs"]
pub mod entry;
#[path = "runtime_providers.rs"]
pub mod providers;
#[path = "runtime_render.rs"]
pub mod render;

pub use entry::{
    ContextAffordance, ContextEntry, ContextRoot, ResidentContent, ResidentContext, RuntimeState,
};
pub use providers::{
    build_recall_runtime_context, build_recall_runtime_context_parts, build_resident_content,
};
pub use render::{render_recall_runtime_context, render_resident_context, RecallRuntimeContext};
