//! Load skills from .claude/skills/ directories (project and user).
//!
//! This module scans disk-based skill definitions — Markdown files with YAML
//! frontmatter — and converts them into SkillCommand objects the model can
//! invoke. It also registers itself as the MCP skill builder at init time.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use walkdir::WalkDir;

use super::bundled_skills::get_bundled_skills;
use super::mcp_skill_builders::{
    CreateSkillCommandParams, DescriptionFallback, EffortValue, ExecutionContext, FrontmatterData,
    FrontmatterShell, HooksSettings, LoadedFrom, MCPSkillBuilders, ParsedSkillFields, SkillCommand,
    SkillSource,
};

/// Path-based key for deduplicating skills that share a file location.
#[derive(Debug, Clone, Hash, PartialEq, Eq)]
pub struct SkillKey {
    pub name: String,
    pub path: Option<PathBuf>,
}

impl SkillKey {
    pub fn from_name(name: &str) -> Self {
        SkillKey {
            name: name.to_string(),
            path: None,
        }
    }
}

/// A single loaded skill (file path + parsed command).
#[derive(Debug, Clone)]
pub struct LoadedSkill {
    pub key: SkillKey,
    pub command: SkillCommand,
}

/// Load all skills: bundled, project-level, and user-level.
///
/// Project skills take precedence over user skills; user skills over bundled.
/// Skills with the same name from different sources are deduped: the first
/// registration wins.
pub async fn load_all_skills(
    project_dir: Option<&Path>,
    user_skills_dir: Option<&Path>,
) -> Vec<LoadedSkill> {
    // Register self as MCP skill builder so MCP skills can call into our
    // parsing logic.
    register_mcp_builders_once();

    let mut skills: Vec<LoadedSkill> = Vec::new();
    let mut seen: HashMap<String, SkillSource> = HashMap::new();

    // 1. Bundled skills (lowest priority)
    for cmd in get_bundled_skills() {
        if !seen.contains_key(&cmd.name) {
            seen.insert(cmd.name.clone(), cmd.source);
            skills.push(LoadedSkill {
                key: SkillKey::from_name(&cmd.name),
                command: cmd,
            });
        }
    }

    // 2. User skills
    if let Some(dir) = user_skills_dir {
        let user_skills = load_skills_dir(dir, SkillSource::UserSettings).await;
        for skill in user_skills {
            if !seen.contains_key(&skill.command.name) {
                seen.insert(skill.command.name.clone(), skill.command.source);
                skills.push(skill);
            }
        }
    }

    // 3. Project skills (highest priority)
    if let Some(dir) = project_dir {
        let project_skills_dir = dir
            .join(cozmio_core::paths::cozmio_dir_name())
            .join("skills");
        if project_skills_dir.is_dir() {
            let project_skills =
                load_skills_dir(&project_skills_dir, SkillSource::ProjectSettings).await;
            for skill in project_skills {
                if !seen.contains_key(&skill.command.name) {
                    seen.insert(skill.command.name.clone(), skill.command.source);
                    skills.push(skill);
                }
            }
        }
    }

    skills
}

/// Load skills from a specific directory.
///
/// Scans for `.md` files recursively. Each file is expected to have YAML
/// frontmatter delimited by `---`.
pub async fn load_skills_dir(dir: &Path, source: SkillSource) -> Vec<LoadedSkill> {
    let mut skills = Vec::new();

    if !dir.is_dir() {
        return skills;
    }

    let entries = collect_skill_files(dir);
    for entry in entries {
        match load_single_skill(&entry, dir, source).await {
            Ok(skill) => skills.push(skill),
            Err(e) => {
                log::warn!("Failed to load skill from {}: {}", entry.display(), e);
            }
        }
    }

    skills
}

/// Collect all .md files under a directory, sorted for determinism.
fn collect_skill_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = WalkDir::new(dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.file_type().is_file() && e.path().extension().map_or(false, |ext| ext == "md")
        })
        .map(|e| e.into_path())
        .collect();

    files.sort();
    files
}

/// Load a single skill from a Markdown file with YAML frontmatter.
async fn load_single_skill(
    path: &Path,
    base_dir: &Path,
    source: SkillSource,
) -> Result<LoadedSkill, SkillLoadError> {
    let content = tokio::fs::read_to_string(path)
        .await
        .map_err(|e| SkillLoadError::Io {
            path: path.to_path_buf(),
            source: e,
        })?;

    let (frontmatter, markdown_body) = parse_frontmatter(&content)?;

    let resolved_name = derive_skill_name(path, base_dir)?;
    let description_fallback = if source == SkillSource::Builtin {
        DescriptionFallback::CustomCommand
    } else {
        DescriptionFallback::Skill
    };

    let fields = parse_skill_frontmatter_fields(
        &frontmatter,
        &markdown_body,
        &resolved_name,
        description_fallback,
    );

    let loaded_from = match source {
        SkillSource::ProjectSettings => LoadedFrom::Skills,
        SkillSource::UserSettings => LoadedFrom::Skills,
        SkillSource::PolicySettings => LoadedFrom::CommandsDeprecated,
        SkillSource::Builtin => LoadedFrom::CommandsDeprecated,
        _ => LoadedFrom::Skills,
    };

    let skill_root = path.parent().map(|p| p.to_path_buf());

    let command = SkillCommand {
        name: resolved_name.clone(),
        description: fields.description,
        has_user_specified_description: fields.has_user_specified_description,
        allowed_tools: fields.allowed_tools,
        argument_hint: fields.argument_hint,
        arg_names: if fields.argument_names.is_empty() {
            None
        } else {
            Some(fields.argument_names)
        },
        when_to_use: fields.when_to_use,
        version: fields.version,
        model: fields.model,
        disable_model_invocation: fields.disable_model_invocation,
        user_invocable: fields.user_invocable,
        context: fields.execution_context,
        agent: fields.agent,
        effort: fields.effort,
        paths: None,
        content_length: markdown_body.len(),
        is_hidden: !fields.user_invocable,
        progress_message: "running".to_string(),
        source,
        loaded_from,
        hooks: fields.hooks,
        skill_root: skill_root.map(|p| p.to_string_lossy().to_string()),
    };

    Ok(LoadedSkill {
        key: SkillKey {
            name: resolved_name,
            path: Some(path.to_path_buf()),
        },
        command,
    })
}

/// Parse YAML frontmatter from a Markdown string.
///
/// Expects the file to start with `---\n`, end the frontmatter with `---\n`,
/// and contain valid YAML between those delimiters.
fn parse_frontmatter(content: &str) -> Result<(FrontmatterData, String), SkillLoadError> {
    let trimmed = content.trim_start();
    if !trimmed.starts_with("---") {
        return Ok((FrontmatterData::default(), content.to_string()));
    }

    // Skip opening ---
    let after_opening = &trimmed[3..];
    let newline_pos = after_opening
        .find('\n')
        .ok_or_else(|| SkillLoadError::Frontmatter("no newline after opening ---".to_string()))?;
    let body_start = &after_opening[newline_pos + 1..];

    // Find closing ---
    let closing_pos = body_start
        .find("\n---")
        .ok_or_else(|| SkillLoadError::Frontmatter("no closing --- found".to_string()))?;

    let yaml_str = &body_start[..closing_pos];
    let markdown_body = body_start[closing_pos + 4..].trim_start().to_string();

    let data: FrontmatterData =
        serde_yaml::from_str(yaml_str).map_err(|e| SkillLoadError::Yaml(e.to_string()))?;

    Ok((data, markdown_body))
}

/// Derive a skill name from its file path relative to the skills root.
///
/// Examples:
///   `skills/foo.md` -> `foo`
///   `skills/sub/bar.md` -> `sub/bar`
///   `skills/SKILL.md` -> `skill`
fn derive_skill_name(path: &Path, base_dir: &Path) -> Result<String, SkillLoadError> {
    let relative = path
        .strip_prefix(base_dir)
        .map_err(|_| SkillLoadError::PathPrefix {
            path: path.to_path_buf(),
            base: base_dir.to_path_buf(),
        })?;

    let relative_str = relative.with_extension("").to_string_lossy().to_string();
    let normalized = relative_str.replace('\\', "/");
    let parts: Vec<&str> = normalized.split('/').collect();

    if parts.is_empty() {
        return Err(SkillLoadError::PathPrefix {
            path: path.to_path_buf(),
            base: base_dir.to_path_buf(),
        });
    }

    // Lowercase only the filename portion
    let filename = parts.last().unwrap().to_lowercase();
    let mut result = parts[..parts.len() - 1].join("/");
    if !result.is_empty() {
        result.push('/');
    }
    result.push_str(&filename);

    Ok(result)
}

/// Parse skill frontmatter fields shared between file-based and MCP loading.
fn parse_skill_frontmatter_fields(
    frontmatter: &FrontmatterData,
    _markdown_content: &str,
    resolved_name: &str,
    description_fallback: DescriptionFallback,
) -> ParsedSkillFields {
    use serde_yaml::Value;

    let get_str = |key: &str| -> Option<String> {
        frontmatter
            .get(&Value::String(key.to_string()))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
    };

    let get_bool = |key: &str, default: bool| -> bool {
        frontmatter
            .get(&Value::String(key.to_string()))
            .and_then(|v| v.as_bool())
            .unwrap_or(default)
    };

    let get_vec = |key: &str| -> Vec<String> {
        frontmatter
            .get(&Value::String(key.to_string()))
            .and_then(|v| v.as_sequence())
            .map(|seq| {
                seq.iter()
                    .filter_map(|item| item.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default()
    };

    let description = get_str("description").unwrap_or_else(|| {
        let label = match description_fallback {
            DescriptionFallback::Skill => "skill",
            DescriptionFallback::CustomCommand => "custom command",
        };
        format!("{}: {}", label, resolved_name)
    });

    let has_user_specified_description = get_str("description").is_some();

    // Parse argument_hint from frontmatter or infer from argument_names
    let argument_names: Vec<String> = get_vec("arguments");
    let argument_hint = get_str("argument_hint").or_else(|| {
        if argument_names.is_empty() {
            None
        } else {
            Some(format!("<{}>", argument_names.join("> <")))
        }
    });

    // Parse hooks
    let hooks: Option<HooksSettings> = frontmatter
        .get(&Value::String("hooks".to_string()))
        .and_then(|v| serde_yaml::from_value(v.clone()).ok());

    // Parse execution context
    let execution_context = get_str("context").and_then(|s| match s.as_str() {
        "fork" => Some(ExecutionContext::Fork),
        "inline" => Some(ExecutionContext::Inline),
        _ => None,
    });

    // Parse effort
    let effort = get_str("effort").and_then(|s| match s.as_str() {
        "low" => Some(EffortValue::Low),
        "medium" => Some(EffortValue::Medium),
        "high" => Some(EffortValue::High),
        other => other.parse::<u8>().ok().map(EffortValue::Custom),
    });

    // Parse shell
    let shell: Option<FrontmatterShell> = frontmatter
        .get(&Value::String("shell".to_string()))
        .and_then(|v| serde_yaml::from_value(v.clone()).ok());

    ParsedSkillFields {
        display_name: get_str("display_name"),
        description,
        has_user_specified_description,
        allowed_tools: get_vec("allowed_tools"),
        argument_hint,
        argument_names,
        when_to_use: get_str("when_to_use"),
        version: get_str("version"),
        model: get_str("model"),
        disable_model_invocation: get_bool("disable_model_invocation", false),
        user_invocable: get_bool("user_invocable", true),
        hooks,
        execution_context,
        agent: get_str("agent"),
        effort,
        shell,
    }
}

// ---- MCP Skill Builder Registration ----

/// Implementation of MCPSkillBuilders that delegates to our parse functions.
struct LoadSkillsDirBuilders;

impl MCPSkillBuilders for LoadSkillsDirBuilders {
    fn create_skill_command(&self, params: CreateSkillCommandParams) -> SkillCommand {
        let is_hidden = !params.user_invocable;
        SkillCommand {
            name: params.skill_name,
            description: params.description,
            has_user_specified_description: params.has_user_specified_description,
            allowed_tools: params.allowed_tools,
            argument_hint: params.argument_hint,
            arg_names: if params.argument_names.is_empty() {
                None
            } else {
                Some(params.argument_names)
            },
            when_to_use: params.when_to_use,
            version: params.version,
            model: params.model,
            disable_model_invocation: params.disable_model_invocation,
            user_invocable: params.user_invocable,
            context: params.execution_context,
            agent: params.agent,
            effort: params.effort,
            paths: params.paths,
            content_length: params.markdown_content.len(),
            is_hidden,
            progress_message: "running".to_string(),
            source: params.source,
            loaded_from: params.loaded_from,
            hooks: params.hooks,
            skill_root: params.base_dir,
        }
    }

    fn parse_skill_frontmatter_fields(
        &self,
        frontmatter: &FrontmatterData,
        markdown_content: &str,
        resolved_name: &str,
        description_fallback: DescriptionFallback,
    ) -> ParsedSkillFields {
        parse_skill_frontmatter_fields(
            frontmatter,
            markdown_content,
            resolved_name,
            description_fallback,
        )
    }
}

/// Ensure MCP builders are registered exactly once.
static MCP_BUILDERS_REGISTERED: std::sync::OnceLock<()> = std::sync::OnceLock::new();

fn register_mcp_builders_once() {
    MCP_BUILDERS_REGISTERED.get_or_init(|| {
        super::mcp_skill_builders::register_mcp_skill_builders(Box::new(LoadSkillsDirBuilders));
    });
}

/// Create a skill command from pre-parsed params (used by MCP skill loading).
pub fn create_skill_command(params: CreateSkillCommandParams) -> SkillCommand {
    let builders = LoadSkillsDirBuilders;
    builders.create_skill_command(params)
}

// ---- Errors ----

/// Errors that can occur loading skills from disk.
#[derive(Debug, thiserror::Error)]
pub enum SkillLoadError {
    #[error("I/O error reading {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("frontmatter parse error: {0}")]
    Frontmatter(String),

    #[error("YAML parse error: {0}")]
    Yaml(String),

    #[error("path {path} is not under {base}")]
    PathPrefix { path: PathBuf, base: PathBuf },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_frontmatter_empty_file() {
        let (fm, body) = parse_frontmatter("").unwrap();
        assert!(fm.is_empty());
        assert!(body.is_empty());
    }

    #[test]
    fn parse_frontmatter_no_frontmatter() {
        let (fm, body) = parse_frontmatter("Just some markdown").unwrap();
        assert!(fm.is_empty());
        assert_eq!(body, "Just some markdown");
    }

    #[test]
    fn parse_frontmatter_valid() {
        let input = "---\nname: test\ndescription: A test skill\n---\nBody content";
        let (fm, body) = parse_frontmatter(input).unwrap();
        assert!(!fm.is_empty());
        assert!(body.starts_with("Body content"));
    }

    #[test]
    fn derive_skill_name_simple() {
        let base = PathBuf::from(format!(
            "/project/{}/skills",
            cozmio_core::paths::cozmio_dir_name()
        ));
        let path = base.join("foo.md");
        let name = derive_skill_name(&path, &base).unwrap();
        assert_eq!(name, "foo");
    }

    #[test]
    fn derive_skill_name_nested() {
        let base = PathBuf::from(format!(
            "/project/{}/skills",
            cozmio_core::paths::cozmio_dir_name()
        ));
        let path = base.join("sub").join("bar.md");
        let name = derive_skill_name(&path, &base).unwrap();
        assert_eq!(name, "sub/bar");
    }

    #[test]
    fn derive_skill_name_uppercase_normalized() {
        let base = PathBuf::from(format!(
            "/project/{}/skills",
            cozmio_core::paths::cozmio_dir_name()
        ));
        let path = base.join("MY_SKILL.md");
        let name = derive_skill_name(&path, &base).unwrap();
        assert_eq!(name, "my_skill");
    }
}
