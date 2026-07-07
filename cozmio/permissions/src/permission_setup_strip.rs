//! Re-exports for strip / restore dangerous-permission functions.
//!
//! The actual implementations live in `permission_setup_modes.rs`; this module
//! exists solely so that `permission_setup.rs` can declare a `strip` submodule
//! and re-export the three functions under a stable path.

pub use super::permission_setup_modes::{
    remove_dangerous_permissions, restore_dangerous_permissions,
    strip_dangerous_permissions_for_auto_mode,
};
