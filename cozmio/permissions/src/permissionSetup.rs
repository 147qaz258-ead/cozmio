//! DEPRECATED: This file has been replaced by the `permission_setup` module.
//!
//! The original 1500+ line TypeScript file (`permissionSetup.ts`) was split
//! into focused Rust submodules during translation:
//!
//! - `permission_setup.rs`       — hub: declares submodules and re-exports
//! - `permission_setup_modes.rs` — dangerous-permission predicates & rule helpers
//! - `permission_setup_strip.rs` — strip / restore dangerous permissions
//! - `permission_setup_config.rs — CLI parsing, auto-mode gating, mode transitions
//! - `permission_setup_init.rs`  — context initialization & symlink check
//!
//! This file is kept only for historical reference. Do not add new code here.
//! All public items are re-exported through `permission_setup.rs`.
