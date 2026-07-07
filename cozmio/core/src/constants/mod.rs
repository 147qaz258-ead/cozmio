//! Constants module — application-wide constant definitions.
//!
//! Each submodule corresponds to a domain of constants migrated from
//! Claude Code's TypeScript sources and adapted for Cozmio.
//! Submodules that are placeholders (tools, turn_completion_verbs, xml)
//! will be populated as their TypeScript originals are migrated.

pub mod api_limits;
pub mod betas;
pub mod common;
pub mod cyber_risk_instruction;
pub mod error_ids;
pub mod figures;
pub mod files;
pub mod keys;
pub mod messages;
pub mod oauth;
pub mod output_styles;
pub mod product;
pub mod spinner_verbs;
pub mod system;
pub mod system_prompt_sections;
pub mod tool_limits;
pub mod tools;
pub mod turn_completion_verbs;
pub mod xml;
