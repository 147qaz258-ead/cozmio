//! Legacy popup modules (popup_tool / prompt_context / context_compiler).
//! Superseded by recall_agent's own system prompt + tool routing.
//!
//! Parent `archive/mod.rs` already gates this bucket behind
//! `#[cfg(feature = "legacy_popup_loop")]`.

pub mod context_compiler;
pub mod popup_tool;
pub mod prompt_context;
