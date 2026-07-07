//! Subagent compatibility surface used by the current Cozmio recall reactor.
//!
//! The translated Claude Code agent runtime lives in this directory while it is
//! being consolidated into `agent_defs`, but this module only exposes the
//! small API that is already wired into Cozmio mainline.

// Original cozmio modules (transcript, output, basic types)
pub mod output;
pub mod prompt;
pub mod transcript;
pub mod types;
