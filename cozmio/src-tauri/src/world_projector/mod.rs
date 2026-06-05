//! World Projector — Materialized Views layer.
//!
//! Reads from the information-acquisition layer (`fact_stream` JSONL +
//! `screen_memory` SQLite) and projects two markdown views at 1 Hz:
//!
//! * `<data_dir>/world/current.md` — sliding 30-minute window
//! * `<data_dir>/world/days/<YYYY-MM-DD>.md` — today bucket from 0:00 local
//!
//! Anchors:
//! - `docs/superpowers/specs/2026-05-27-event-projection-and-curated-notes-spec.md`
//! - `docs/superpowers/specs/2026-05-25-bronze-silver-gold-anchor.md` (Silver)
//! - `docs/superpowers/specs/2026-05-26-mainline-wiring-anchor.md` (M1/M2/M3)
//!
//! Hard rules (semantic boundary, AGENTS.md "第一硬约束"):
//! - No `FORBIDDEN_FIELDS` in the projection (no `is_oscillating`,
//!   `task_stage`, `urgency`, etc.). The projector NEVER infers semantics.
//! - No filtering of facts. Heartbeat events also go through; the model
//!   decides what is signal.
//! - No LLM call inside the projection. Pure mechanical view.

pub mod context_provider;
pub mod paths;
pub mod project;
pub mod runner;
pub mod session;

pub use paths::WorldProjectorPaths;
pub use runner::spawn_world_projector_loop;
pub use session::{SessionEvent, WorldSessionWriter};
