//! `Config` tool module: inspect or update supported app settings.

#[path = "config_tool/ConfigTool.rs"]
pub mod config_tool;
#[path = "config_tool/constants.rs"]
pub mod constants;
#[path = "config_tool/prompt.rs"]
pub mod prompt;
#[path = "config_tool/supportedSettings.rs"]
pub mod supportedSettings;

pub use config_tool::ConfigTool;
