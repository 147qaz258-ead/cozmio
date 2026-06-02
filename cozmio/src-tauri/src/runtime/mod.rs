//! Runtime mechanical parts extracted from the legacy main_loop.
//!
//! These modules provide reusable runtime infrastructure without any
//! semantic decision logic. They track model health, queue outputs,
//! and detect iteration hangs — all purely mechanical concerns.

pub mod model_health;
pub mod output_inbox;
pub mod watchdog;
