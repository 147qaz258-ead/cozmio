//! State management submodules.
//!
//! - `store` — generic observable store
//! - `app_state_store` — core `AppState` struct and enums
//! - `on_change` — side-effect handler for state transitions
//! - `selectors` — pure derivation functions over `AppState`
//! - `teammate_helpers` — teammate view enter/exit/dismiss logic

pub mod app_state_store;
pub mod on_change;
pub mod selectors;
pub mod store;
pub mod teammate_helpers;
