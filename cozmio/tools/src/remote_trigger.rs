//! `RemoteTrigger` tool module: manage remote agent triggers.

#[path = "remote_trigger/prompt.rs"]
pub mod prompt;
#[path = "remote_trigger/RemoteTriggerTool.rs"]
pub mod remote_trigger_tool;

pub use remote_trigger_tool::{RemoteTriggerOutput, RemoteTriggerTool, TriggerAction};
