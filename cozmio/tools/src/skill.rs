//! `Skill` tool module: invoke a slash-command skill by name.
//!
//! The skill tool dispatches to named skills (slash commands) at
//! runtime. The execute path requires a skill registry and runtime
//! state that are not yet available in the Rust codebase.

#[path = "skill/constants.rs"]
pub mod constants;
#[path = "skill/prompt.rs"]
pub mod prompt;
#[path = "skill/SkillTool.rs"]
pub mod skill_tool;
#[cfg(test)]
#[path = "skill/SkillTool_tests.rs"]
mod skill_tool_tests;

pub use constants::SKILL_TOOL_NAME;
pub use skill_tool::SkillTool;
