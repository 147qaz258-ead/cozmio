//! Legacy ledger module. Confirmed dead code (0 record_event call sites at HEAD 6c38ca43).
//!
//! Parent `archive/mod.rs` already gates this bucket behind
//! `#[cfg(feature = "legacy_popup_loop")]`.

pub mod ledger;
