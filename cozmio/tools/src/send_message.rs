//! `SendMessage` tool module: send a message to a teammate agent.

#[path = "send_message/constants.rs"]
pub mod constants;
#[path = "send_message/prompt.rs"]
pub mod prompt;
#[path = "send_message/SendMessageTool.rs"]
pub mod send_message_tool;

pub use constants::SEND_MESSAGE_TOOL_NAME;
pub use send_message_tool::SendMessageTool;
