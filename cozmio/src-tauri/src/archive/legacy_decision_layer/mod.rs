//! Legacy decision layer (shadow_mode / decision_queue / recovery / self_iteration /
//! task_context_protocol / task_proposal_commands / autonomy). Superseded by
//! memory_curator + recall_agent.
//!
//! Anchor: docs/superpowers/plans/2026-05-27-deprecation-of-old-active-and-decision-modules-plan.md
//!
//! Parent `archive/mod.rs` already gates the entire bucket behind
//! `#[cfg(feature = "legacy_popup_loop")]`, so individual `pub mod` lines
//! here do not need their own cfg guard.

pub mod autonomy;
pub mod dashboard_commands;
pub mod decision_queue;
pub mod recovery;
pub mod self_iteration;
pub mod shadow_mode;
pub mod task_context_protocol;
pub mod task_proposal_commands;
