//! Minimal runtime module for the standalone curator crate.
//!
//! In the full app, these modules live in src-tauri's runtime. The curator
//! crate only needs a small subset: app_running (for the trigger loop) and
//! config (for nightly hour defaults).

pub mod app_running;
pub mod config;
