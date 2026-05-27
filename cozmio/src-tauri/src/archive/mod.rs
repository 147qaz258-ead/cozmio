//! Archived modules — old forms superseded by world_projector / memory_curator
//! / recall_agent. Kept under `legacy_popup_loop` feature for regression /
//! historical access. Not built by default.
//!
//! Anchor: docs/superpowers/plans/2026-05-27-deprecation-of-old-active-and-decision-modules-plan.md

#[cfg(feature = "legacy_popup_loop")]
pub mod legacy_decision_layer;

#[cfg(feature = "legacy_popup_loop")]
pub mod legacy_popup;

#[cfg(feature = "legacy_popup_loop")]
pub mod legacy_memory_v1;

#[cfg(feature = "legacy_popup_loop")]
pub mod legacy_executor_layer;

#[cfg(feature = "legacy_popup_loop")]
pub mod legacy_ledger;
