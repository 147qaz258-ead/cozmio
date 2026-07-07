//! Skill system: load, register, and invoke skills.
//!
//! Skills are Markdown files with YAML frontmatter that define reusable
//! prompts, tool access, and invocation parameters. They are loaded from:
//!
//! 1. **Bundled** — compiled into the binary at build time
//! 2. **Disk** — `.claude/skills/` directories (project and user)
//! 3. **MCP** — dynamically discovered from MCP servers at runtime
//!
//! Precedence: project skills > user skills > bundled skills.

pub mod bundled_skills;
pub mod evolution;
pub mod load_skills_dir;
pub mod mcp_skill_builders;
pub mod profile_store;
pub mod review;

// Re-export primary public API at module level.
pub use bundled_skills::{
    extract_bundled_skill_files, get_bundled_skill_extract_dir, get_bundled_skills,
    register_bundled_skill, BundledSkillDefinition, ContentBlock, SkillPathError,
};
pub use load_skills_dir::{
    create_skill_command, load_all_skills, load_skills_dir, LoadedSkill, SkillKey,
    SkillLoadError,
};
pub use mcp_skill_builders::{
    clear_mcp_skill_builders, is_mcp_skill_builders_registered, register_mcp_skill_builders,
    with_mcp_skill_builders, CreateSkillCommandParams, DescriptionFallback, EffortValue,
    ExecutionContext, FrontmatterData, FrontmatterShell, HookCommand, HookEntry, HooksSettings,
    LoadedFrom, MCPSkillBuilders, ParsedSkillFields, SkillCommand, SkillSource,
};
