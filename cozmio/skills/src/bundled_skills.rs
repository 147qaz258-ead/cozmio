//! Bundled skill registration.
//!
//! Bundled skills ship with the CLI binary and are registered
//! programmatically at startup. They follow the same pattern as
//! disk-based skills but are compiled in rather than loaded from disk.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use once_cell::sync::Lazy;

use super::mcp_skill_builders::{
    ExecutionContext, HooksSettings, LoadedFrom, SkillCommand, SkillSource,
};

/// Definition for a bundled skill that ships with the CLI.
/// These are registered programmatically at startup.
#[derive(Debug, Clone)]
pub struct BundledSkillDefinition {
    pub name: String,
    pub description: String,
    pub aliases: Vec<String>,
    pub when_to_use: Option<String>,
    pub argument_hint: Option<String>,
    pub allowed_tools: Vec<String>,
    pub model: Option<String>,
    pub disable_model_invocation: bool,
    pub user_invocable: bool,
    pub is_enabled: Option<fn() -> bool>,
    pub hooks: Option<HooksSettings>,
    pub context: Option<ExecutionContext>,
    pub agent: Option<String>,
    /// Additional reference files to extract to disk on first invocation.
    /// Keys are relative paths (forward slashes, no `..`), values are content.
    pub files: HashMap<String, String>,
    /// Prompt generator. Returns the prompt content blocks for a given
    /// argument string.
    pub get_prompt_for_command: fn(&str) -> Vec<ContentBlock>,
}

/// A content block returned by a skill's prompt generator.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ContentBlock {
    Text { text: String },
}

/// Internal registry for bundled skills.
static BUNDLED_SKILLS: Lazy<RwLock<Vec<SkillCommand>>> = Lazy::new(|| RwLock::new(Vec::new()));

/// Register a bundled skill that will be available to the model.
/// Call this at module initialization or in an init function.
///
/// Bundled skills are compiled into the CLI binary and available to all users.
pub fn register_bundled_skill(definition: BundledSkillDefinition) {
    let skill_root = if !definition.files.is_empty() {
        Some(
            get_bundled_skill_extract_dir(&definition.name)
                .to_string_lossy()
                .to_string(),
        )
    } else {
        None
    };

    let command = SkillCommand {
        name: definition.name,
        description: definition.description,
        has_user_specified_description: true,
        allowed_tools: definition.allowed_tools,
        argument_hint: definition.argument_hint,
        arg_names: None,
        when_to_use: definition.when_to_use,
        version: None,
        model: definition.model,
        disable_model_invocation: definition.disable_model_invocation,
        user_invocable: definition.user_invocable,
        context: definition.context,
        agent: definition.agent,
        effort: None,
        paths: None,
        content_length: 0,
        is_hidden: !definition.user_invocable,
        progress_message: "running".to_string(),
        source: SkillSource::Bundled,
        loaded_from: LoadedFrom::Bundled,
        hooks: definition.hooks,
        skill_root,
    };

    let mut guard = BUNDLED_SKILLS
        .write()
        .expect("bundled skills lock poisoned");
    guard.push(command);
}

/// Get all registered bundled skills. Returns a clone to prevent external
/// mutation.
pub fn get_bundled_skills() -> Vec<SkillCommand> {
    let guard = BUNDLED_SKILLS.read().expect("bundled skills lock poisoned");
    guard.clone()
}

/// Clear bundled skills registry (for testing).
pub fn clear_bundled_skills() {
    let mut guard = BUNDLED_SKILLS
        .write()
        .expect("bundled skills lock poisoned");
    guard.clear();
}
/// Deterministic extraction directory for a bundled skill's reference files.
pub fn get_bundled_skill_extract_dir(skill_name: &str) -> PathBuf {
    get_bundled_skills_root().join(skill_name)
}
/// Root directory for all bundled skill extractions.
/// Uses a per-process nonce for security against pre-created symlinks.
pub fn get_bundled_skills_root() -> PathBuf {
    // In the original TypeScript, this uses a per-process nonce under
    // the system temp dir. We replicate the same pattern.
    let tmp = std::env::var("TEMP")
        .or_else(|_| std::env::var("TMP"))
        .unwrap_or_else(|_| "/tmp".to_string());
    let nonce =
        std::env::var("COZMIO_SKILL_NONCE").unwrap_or_else(|_| format!("{}", std::process::id()));
    PathBuf::from(tmp).join("cozmio-skills").join(nonce)
}

/// Extract a bundled skill's reference files to disk so the model can
/// Read/Grep them on demand. Called lazily on first skill invocation.
///
/// Returns the directory written to, or None if write failed (skill
/// continues to work, just without the base-directory prefix).
pub async fn extract_bundled_skill_files(
    skill_name: &str,
    files: &HashMap<String, String>,
) -> Option<PathBuf> {
    let dir = get_bundled_skill_extract_dir(skill_name);
    match write_skill_files(&dir, files).await {
        Ok(()) => Some(dir),
        Err(e) => {
            log::warn!(
                "Failed to extract bundled skill '{}' to {}: {}",
                skill_name,
                dir.display(),
                e
            );
            None
        }
    }
}
/// Write all skill files to disk, grouped by parent directory.
async fn write_skill_files(dir: &Path, files: &HashMap<String, String>) -> std::io::Result<()> {
    // Group by parent dir so we mkdir each subtree once, then write.
    let mut by_parent: HashMap<PathBuf, Vec<(PathBuf, String)>> = HashMap::new();
    for (rel_path, content) in files {
        let target = resolve_skill_file_path(dir, rel_path)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
        let parent = target.parent().unwrap_or(dir).to_path_buf();
        by_parent
            .entry(parent)
            .or_default()
            .push((target, content.clone()));
    }

    for (parent, entries) in by_parent {
        tokio::fs::create_dir_all(&parent).await?;
        for (path, content) in entries {
            safe_write_file(&path, &content).await?;
        }
    }
    Ok(())
}

/// Write a file safely: create new (O_EXCL), owner-only permissions.
/// On Unix: mode 0o600. On Windows: default security.
async fn safe_write_file(path: &Path, content: &str) -> std::io::Result<()> {
    // Use create_new to get O_EXCL semantics (fail if exists).
    // This prevents following existing symlinks.
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;

    file.write_all(content.as_bytes())?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }

    Ok(())
}

/// Normalize and validate a skill-relative path; returns error on traversal.
fn resolve_skill_file_path(base_dir: &Path, rel_path: &str) -> Result<PathBuf, SkillPathError> {
    let normalized = PathBuf::from(rel_path);

    // Reject absolute paths
    if normalized.is_absolute() {
        return Err(SkillPathError::Traversal(rel_path.to_string()));
    }

    // Reject path components that traverse upward
    for component in normalized.components() {
        if component == std::path::Component::ParentDir {
            return Err(SkillPathError::Traversal(rel_path.to_string()));
        }
    }

    Ok(base_dir.join(&normalized))
}

/// Prepend a base directory line to the first text content block.
pub fn prepend_base_dir(blocks: &[ContentBlock], base_dir: &Path) -> Vec<ContentBlock> {
    let prefix = format!("Base directory for this skill: {}\n\n", base_dir.display());
    if blocks.is_empty() {
        return vec![ContentBlock::Text { text: prefix }];
    }
    // Current ContentBlock only has Text variant; prepend to first block.
    let first = &blocks[0];
    let mut result = vec![ContentBlock::Text {
        text: match first {
            ContentBlock::Text { text } => format!("{}{}", prefix, text),
        },
    }];
    result.extend_from_slice(&blocks[1..]);
    result
}

/// Errors from resolving skill file paths.
#[derive(Debug, thiserror::Error)]
pub enum SkillPathError {
    #[error("bundled skill file path escapes skill dir: {0}")]
    Traversal(String),
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn resolve_rejects_parent_dir() {
        let base = PathBuf::from("/tmp/skills/test");
        assert!(resolve_skill_file_path(&base, "../etc/passwd").is_err());
    }

    #[test]
    fn resolve_rejects_absolute() {
        let base = PathBuf::from("/tmp/skills/test");
        assert!(resolve_skill_file_path(&base, "/etc/passwd").is_err());
    }

    #[test]
    fn resolve_accepts_normal_relative() {
        let base = PathBuf::from("/tmp/skills/test");
        let result = resolve_skill_file_path(&base, "resources/helper.md").unwrap();
        assert_eq!(
            result,
            PathBuf::from("/tmp/skills/test/resources/helper.md")
        );
    }

    #[test]
    fn prepend_base_dir_prepends_to_text() {
        let blocks = vec![ContentBlock::Text {
            text: "hello".to_string(),
        }];
        let base = PathBuf::from("/tmp/skill");
        let result = prepend_base_dir(&blocks, &base);
        assert!(
            matches!(&result[0], ContentBlock::Text { text } if text.starts_with("Base directory"))
        );
    }

    #[test]
    fn register_and_get_bundled_skill() {
        clear_bundled_skills();
        register_bundled_skill(BundledSkillDefinition {
            name: "test-skill".to_string(),
            description: "A test".to_string(),
            aliases: vec![],
            when_to_use: None,
            argument_hint: None,
            allowed_tools: vec![],
            model: None,
            disable_model_invocation: false,
            user_invocable: true,
            is_enabled: None,
            hooks: None,
            context: None,
            agent: None,
            files: HashMap::new(),
            get_prompt_for_command: |_| {
                vec![ContentBlock::Text {
                    text: "ok".to_string(),
                }]
            },
        });
        let skills = get_bundled_skills();
        assert_eq!(skills.len(), 1);
        assert_eq!(skills[0].name, "test-skill");
        clear_bundled_skills();
    }
}
