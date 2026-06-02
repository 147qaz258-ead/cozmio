//! Context Compactor — Mechanical context compression.
//!
//! Reads chat history + tool results + world session facts and compresses
//! them into a compact summary when budget thresholds are exceeded.
//!
//! This module replaces the legacy `memory_compaction.rs` but removes all
//! semantic judgment: no run-guide promotion, no topic notes, no proposal
//! semantics. Only mechanical budget triggers produce compaction.
//!
//! Output layout under `<data_dir>/memory/compact/<session-id>/`:
//!
//! ```text
//! <compact-id>.packet.json   # input sources snapshot
//! <compact-id>.prompt.md     # model prompt
//! <compact-id>.summary.md    # model output (plain text)
//! ```
//!
//! Anchors:
//! - `docs/superpowers/plans/2026-05-31-stage1-02-biological-memory-compression-plan.md`
//! - `docs/superpowers/specs/2026-05-31-stage1-context-compression-and-world-agent-design.md`

pub mod compact;
pub mod paths;
pub mod runtime_handoff;
pub mod types;

pub use compact::{build_compaction_packet, build_compaction_prompt, run_compaction};
pub use paths::ContextCompactorPaths;
pub use runtime_handoff::{HandoffPaths, HandoffResult, HandoffTriggerConfig};
pub use types::{
    CompactionSourceRef, CompactionSourceKind, CompactionTrigger, CompactionTriggerReason,
    ContextCompactionPacket, ContextCompactionPacketEntry, ContextCompactionResult,
    ContextCompactionRun,
};
