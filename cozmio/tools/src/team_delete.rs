//! `TeamDelete` tool module: delete a teammate agent.

#[path = "team_delete/TeamDeleteTool.rs"]
pub mod team_delete_tool;

pub use team_delete_tool::constants::TEAM_DELETE_TOOL_NAME;
pub use team_delete_tool::TeamDeleteTool;
