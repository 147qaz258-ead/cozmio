//! Legacy memory v1 modules (memory_protocol / memory_compaction / daily_dream /
//! daily_dream_commands). Superseded by memory_curator 6-class md.
//!
//! Parent `archive/mod.rs` already gates this bucket behind
//! `#[cfg(feature = "legacy_popup_loop")]`.

pub mod daily_dream;
pub mod daily_dream_commands;
pub mod memory_compaction;
pub mod memory_protocol;
