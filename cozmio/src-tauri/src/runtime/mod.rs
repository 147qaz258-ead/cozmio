//! Runtime mechanical parts extracted from the legacy main_loop.
//!
//! These modules provide reusable runtime infrastructure without any
//! semantic decision logic. They track model health, queue outputs,
//! and detect iteration hangs — all purely mechanical concerns.

pub mod action_facade;
pub mod app_running;
pub mod artifact_manifest;
pub mod capability_manifest;
pub mod commands;
pub mod config;
pub mod contract;
pub mod data;
pub mod event_manifest;
pub mod lifecycle;
pub mod mini_window;
pub mod model_health;
pub mod output_inbox;
pub mod pet_window;
mod pet_window_config;
pub mod protocol_handler;
pub mod session_manifest;
pub mod skill_lookup;
pub mod skill_usage;
pub mod startup;
pub mod startup_report;
mod startup_report_catalog;
#[cfg(test)]
mod startup_report_catalog_tests;
mod startup_report_services;
pub mod state;
pub mod state_commands;
pub mod tray;
pub mod ui_state;
pub mod wake_monitor;
pub mod watchdog;
