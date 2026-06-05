//! Runtime context module for the Recall Agent.
//!
//! Provides mechanical structures (roots + entries) that describe
//! what filesystem entrypoints the Recall Agent has access to,
//! and a renderer that converts them into Markdown for the system prompt.
//!
//! This module is intentionally mechanical — no semantic interpretation,
//! no content reading, no model calls. The model decides what to read
//! based on affordances.

pub mod entry;
pub mod providers;
pub mod render;

pub use entry::{ContextAffordance, ContextEntry, ContextRoot};
pub use providers::build_recall_runtime_context;
pub use render::{render_recall_runtime_context, RecallRuntimeContext};
