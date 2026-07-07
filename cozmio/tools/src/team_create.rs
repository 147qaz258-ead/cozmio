//! `TeamCreate` tool module: create a new teammate agent.

#[path = "team_create/TeamCreateTool.rs"]
pub mod team_create_tool;

pub use team_create_tool::constants::TEAM_CREATE_TOOL_NAME;
pub use team_create_tool::TeamCreateTool;
