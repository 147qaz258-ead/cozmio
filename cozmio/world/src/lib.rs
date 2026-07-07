//! World Projector — Materialized Views layer.
//!
//! Reads from the `window_activities` table (Silver aggregation layer)
//! and projects two markdown views:
//!
//! * `<data_dir>/world/current.md` — sliding 30-minute window
//! * `<data_dir>/state/world/days/<YYYY-MM-DD>.md` — today bucket from 0:00 local
//!
//! The projector is event-driven: it polls `window_activities` every 5
//! seconds for new records and incrementally appends to the day file.
//! A 5-minute heartbeat ensures duration fields stay current even when
//! no window changes occur.
//!
//! Hard rules (semantic boundary, AGENTS.md):
//! - No `FORBIDDEN_FIELDS` in the projection. The projector NEVER infers semantics.
//! - No filtering of facts. The model decides what is signal.
//! - No LLM call inside the projection. Pure mechanical view.

pub mod bench_commands;
pub mod context_provider;
pub mod daemon;
pub mod day_file_ops;
pub mod paths;
pub mod project;
pub mod runner;
pub mod runtime;
pub mod signal_gate;

pub use daemon::{
    read_terrain_metadata, read_terrain_packet, read_terrain_text, write_reconsolidation_signal,
};
pub use runner::{check_day_file_integrity, recover_day_file, spawn_world_projector_loop};
