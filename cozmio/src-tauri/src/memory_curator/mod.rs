//! Layer C: Memory Curator Agent.
//!
//! Independent background agent that evolves user long-term memory md files
//! by consuming Recall Agent traces. Triggered by trace token accumulation,
//! negative feedback, or oversized memory files. Spec:
//! docs/superpowers/specs/2026-05-21-memory-curator-design.md

pub mod schema;
pub mod paths;
pub mod evidence_ref;
pub mod storage;
pub mod ledger;
pub mod tools;
pub mod system_prompt;
pub mod reactor;
pub mod trigger_monitor;
pub mod git_commit;
pub mod http_handlers;

#[cfg(test)]
mod integration_tests;
