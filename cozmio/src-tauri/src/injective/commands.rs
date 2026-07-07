//! Injective integration — sidecar helper for the registry adapter.
//!
//! The old Tauri commands (`injective_activate`, etc.) have been removed.
//! The `InjectiveAdapter` in `injective_adapter.rs` now owns the lifecycle.
//! This module is kept only if other code still imports it directly.

// All functionality is now accessed via `InjectiveAdapter` and the
// `integration_*` Tauri commands. This file is a placeholder to avoid
// breaking the `mod injective` declaration in main.rs until we clean up.
