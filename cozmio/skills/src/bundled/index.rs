//! Bundled skill registration.
//!
//! Initialize all bundled skills by calling each skill definition
//! function and registering with the global registry.

use super::super::bundled_skills::register_bundled_skill;
use super::batch::batch_skill;
use super::claude_api::claude_api_skill;
use super::claude_in_chrome::claude_in_chrome_skill;
use super::debug::debug_skill;
use super::keybindings::keybindings_skill;
use super::lorem_ipsum::lorem_ipsum_skill;
use super::r#loop::loop_skill;
use super::remember::remember_skill;
use super::schedule_remote_agents::schedule_remote_agents_skill;
use super::simplify::simplify_skill;
use super::skillify::skillify_skill;
use super::stuck::stuck_skill;
use super::update_config::update_config_skill;
use super::verify::verify_skill;

/// Initialize all bundled skills.
///
/// Called at startup to register skills that ship with the CLI.
///
/// To add a new bundled skill:
/// 1. Create a new file in skills/bundled/ (e.g., myskill.rs)
/// 2. Export a `myskill_skill() -> BundledSkillDefinition` function
/// 3. Add a `pub mod myskill;` to mod.rs
/// 4. Import and call that function here
pub fn init_bundled_skills() {
    // Core skills — always registered.
    register_bundled_skill(update_config_skill());
    register_bundled_skill(keybindings_skill());
    register_bundled_skill(verify_skill());
    register_bundled_skill(debug_skill());
    register_bundled_skill(lorem_ipsum_skill());
    register_bundled_skill(skillify_skill());
    register_bundled_skill(remember_skill());
    register_bundled_skill(simplify_skill());
    register_bundled_skill(batch_skill());
    register_bundled_skill(stuck_skill());

    // Feature-gated skills — registered conditionally.
    // In the original TS, these were gated by feature flags. In cozmio
    // we register them unconditionally; the skill's `is_enabled` callback
    // controls visibility at invocation time.
    register_bundled_skill(loop_skill());
    register_bundled_skill(schedule_remote_agents_skill());
    register_bundled_skill(claude_api_skill());
    register_bundled_skill(claude_in_chrome_skill());
}
