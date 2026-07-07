//! Daily Context Summary — Mechanical daily compression.
//!
//! Reads day/session/compact facts for a single calendar day and produces
//! a daily summary markdown. The summary is a pending-review artifact —
//! it does NOT auto-write to profile, skills, or any long-term storage.
//!
//! This module replaces the legacy `daily_dream.rs` but removes all
//! semantic judgment: no "dream" product name, no promotion semantics.
//!
//! Output layout under `<data_dir>/memory/daily/`:
//!
//! ```text
//! YYYY-MM-DD.packet.json   # input sources snapshot
//! YYYY-MM-DD.prompt.md     # model prompt
//! YYYY-MM-DD.summary.md    # model output (plain text)
//! ```
//!
//! Anchors:
//! - `docs/superpowers/plans/2026-05-31-stage1-02-biological-memory-compression-plan.md`
//! - `docs/superpowers/specs/2026-05-31-legacy-module-activation-design.md`

pub mod daily;
pub mod generator;
pub mod paths;
pub mod types;

pub use daily::{
    build_daily_packet, build_daily_prompt, collect_daily_sources, daily_summary_needed,
    run_daily_summary,
};
pub use generator::{
    daily_summary_exists, generate_daily_summary, generate_daily_summary_with_retry,
    GenerationResult,
};
pub use paths::DailyContextSummaryPaths;
pub use types::{DailySourceEntry, DailySourceKind, DailySummaryPacket, DailySummaryResult};
