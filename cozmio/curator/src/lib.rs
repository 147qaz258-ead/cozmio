//! Layer C: Memory Curator Agent.
//!
//! Independent background agent that evolves user long-term memory md files
//! by consuming Recall Agent traces. Triggered by trace token accumulation,
//! negative feedback, or oversized memory files. Spec:
//! docs/superpowers/specs/2026-05-21-memory-curator-design.md

pub mod agent_contract;
pub mod evidence_ref;
pub mod generic_tools;
pub mod git_commit;
pub mod http_handlers;
pub mod inbox;
pub mod ledger;
pub mod paths;
pub mod reactor;
pub mod runtime;
pub mod schema;
pub mod spool;
pub mod storage;
pub mod system_prompt;
pub mod tools;
pub mod trigger_monitor;
pub mod world_reader;

#[cfg(test)]
mod integration_tests;
