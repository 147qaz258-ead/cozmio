//! Subagent module — isolated agent execution with transcript recording.
//!
//! Provides the `agent` tool for the recall agent to spawn subagents
//! with isolated contexts. Each subagent writes its own JSONL transcript
//! under `agents/subagents/<parent-session-id>/agent-<agent-id>.jsonl`.
//!
//! Long-running tasks can write output to `agents/tasks/<task-id>.output.md`.
//!
//! Anchors:
//! - `docs/superpowers/plans/2026-05-31-stage1-03-subagent-task-runtime-plan.md`
//! - `docs/superpowers/specs/2026-05-31-stage1-context-compression-and-world-agent-design.md` §2.1

pub mod output;
pub mod prompt;
pub mod transcript;
pub mod types;
