//! Legacy executor layer (executor_adapter / executor_suggestion_commands /
//! session_episode). Superseded by event-projection CLI surface.
//!
//! Parent `archive/mod.rs` already gates this bucket behind
//! `#[cfg(feature = "legacy_popup_loop")]`.

pub mod executor_adapter;
pub mod executor_suggestion_commands;
pub mod session_episode;
