//! Trace ledger — append-only factual event log.
//!
//! This module provides the trace ledger for recording factual events
//! (timestamps, session IDs, event types) without semantic interpretation.
//! All entries are mechanically derived facts.

pub mod ledger;
