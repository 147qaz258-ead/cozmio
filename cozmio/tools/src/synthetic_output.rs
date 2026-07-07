//! `SyntheticOutput` tool module: return the final response as structured JSON.

#[path = "synthetic_output/SyntheticOutputTool.rs"]
pub mod synthetic_output_tool;

pub use synthetic_output_tool::SyntheticOutputTool;
pub use synthetic_output_tool::SYNTHETIC_OUTPUT_TOOL_NAME;
