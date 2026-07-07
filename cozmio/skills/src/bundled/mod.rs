//! Bundled skill definitions.
//!
//! Each submodule provides a function returning a `BundledSkillDefinition`
//! that is registered at startup via `init_bundled_skills()`.

pub mod index;

pub mod batch;
pub mod claude_api;
pub mod claude_api_content;
pub mod claude_in_chrome;
pub mod debug;
pub mod keybindings;
pub mod lorem_ipsum;
pub mod r#loop;
pub mod remember;
pub mod schedule_remote_agents;
pub mod simplify;
pub mod skillify;
pub mod stuck;
pub mod update_config;
pub mod update_config_prompts;
pub mod verify;
pub mod verify_content;

pub use index::init_bundled_skills;
