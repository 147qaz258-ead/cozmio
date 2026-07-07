use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use cozmio_skills::evolution::SkillStore;
use cozmio_tools::{SkillInfo, SkillLookup};
use serde_yaml::Value as YamlValue;

#[derive(Debug)]
pub struct RuntimeSkillLookup {
    data_dir: PathBuf,
    project_dir: Option<PathBuf>,
}

impl RuntimeSkillLookup {
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        Self {
            data_dir: data_dir.into(),
            project_dir: std::env::current_dir().ok(),
        }
    }

    #[cfg(test)]
    fn with_project_dir(data_dir: impl Into<PathBuf>, project_dir: impl Into<PathBuf>) -> Self {
        Self {
            data_dir: data_dir.into(),
            project_dir: Some(project_dir.into()),
        }
    }

    fn find_runtime_skill(&self, name: &str) -> Option<SkillInfo> {
        let store = SkillStore::new(&self.data_dir);
        let entry = store
            .list_entries()
            .ok()?
            .into_iter()
            .find(|entry| entry.slug == name)?;
        let raw = std::fs::read_to_string(&entry.skill_path).ok()?;
        let (frontmatter_description, body) = split_frontmatter(&raw);
        let metadata_description = entry
            .metadata_path
            .as_ref()
            .and_then(|_| store.read_metadata(&entry.slug).ok().flatten())
            .and_then(|metadata| metadata.description);
        let description = metadata_description
            .or(frontmatter_description)
            .unwrap_or_else(|| description_from_body(&body, name));
        Some(SkillInfo {
            name: entry.slug,
            description,
            content: with_base_dir(&body, entry.skill_path.parent()),
        })
    }

    fn find_project_skill(&self, name: &str) -> Option<SkillInfo> {
        let project_dir = self.project_dir.as_ref()?;
        for ancestor in project_dir.ancestors() {
            let roots = [
                ancestor.join(".agents").join("skills"),
                ancestor.join(".claude").join("skills"),
            ];
            for root in roots {
                if let Some(info) = read_named_skill_from_root(&root, name) {
                    return Some(info);
                }
            }
        }
        None
    }
}

impl Default for RuntimeSkillLookup {
    fn default() -> Self {
        Self::new(std::env::temp_dir().join("cozmio"))
    }
}

impl SkillLookup for RuntimeSkillLookup {
    fn find_skill(&self, skill_name: &str) -> Option<SkillInfo> {
        let name = normalize_skill_name(skill_name)?;
        self.find_runtime_skill(&name)
            .or_else(|| self.find_project_skill(&name))
    }
}

pub fn install_recall_skill_lookup(data_dir: &Path) {
    cozmio_recall::session::set_runtime_skill_lookup(Arc::new(RuntimeSkillLookup::new(data_dir)));
}

fn normalize_skill_name(value: &str) -> Option<String> {
    let trimmed = value.trim().trim_start_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.replace('\\', "/"))
}

fn read_named_skill_from_root(root: &Path, name: &str) -> Option<SkillInfo> {
    if !root.is_dir() || !is_safe_relative_name(name) {
        return None;
    }

    let relative = PathBuf::from(name);
    let candidates = [
        root.join(&relative).join("SKILL.md"),
        root.join(&relative).with_extension("md"),
    ];
    for path in candidates {
        if !path.is_file() {
            continue;
        }
        let raw = std::fs::read_to_string(&path).ok()?;
        let (frontmatter_description, body) = split_frontmatter(&raw);
        let description =
            frontmatter_description.unwrap_or_else(|| description_from_body(&body, name));
        return Some(SkillInfo {
            name: name.to_string(),
            description,
            content: with_base_dir(&body, path.parent()),
        });
    }
    None
}

fn is_safe_relative_name(name: &str) -> bool {
    let path = Path::new(name);
    !path.is_absolute()
        && path.components().all(|component| {
            matches!(component, Component::Normal(part) if part.to_string_lossy() != ".")
        })
}

fn split_frontmatter(raw: &str) -> (Option<String>, String) {
    let trimmed = raw.trim_start();
    if !trimmed.starts_with("---") {
        return (None, raw.to_string());
    }

    let after_open = &trimmed[3..];
    let Some(first_newline) = after_open.find('\n') else {
        return (None, raw.to_string());
    };
    let body_start = &after_open[first_newline + 1..];
    let Some(closing) = body_start.find("\n---") else {
        return (None, raw.to_string());
    };

    let yaml = &body_start[..closing];
    let body = body_start[closing + 4..].trim_start().to_string();
    let description = serde_yaml::from_str::<YamlValue>(yaml)
        .ok()
        .and_then(|value| {
            value
                .get("description")
                .and_then(YamlValue::as_str)
                .map(str::to_string)
        });
    (description, body)
}

fn description_from_body(body: &str, fallback: &str) -> String {
    body.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(|line| line.trim_start_matches('#').trim().to_string())
        .filter(|line| !line.is_empty())
        .unwrap_or_else(|| format!("skill: {fallback}"))
}

fn with_base_dir(body: &str, base_dir: Option<&Path>) -> String {
    match base_dir {
        Some(base_dir) => {
            let mut normalized_dir = base_dir.display().to_string();
            if cfg!(windows) {
                normalized_dir = normalized_dir.replace('\\', "/");
            }
            let content = body
                .replace("${CLAUDE_SKILL_DIR}", &normalized_dir)
                .replace("${COZMIO_SKILL_DIR}", &normalized_dir);
            format!(
                "Base directory for this skill: {}\n\n{}",
                normalized_dir, content
            )
        }
        None => body.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_runtime_skill_from_memory_store() {
        let temp = tempfile::tempdir().unwrap();
        let store = SkillStore::new(temp.path());
        store
            .write_skill(cozmio_skills::evolution::SkillWriteRequest {
                slug: "daily-build".to_string(),
                body: "---\ndescription: Run focused build checks\n---\n# Daily Build\n\nUse ${COZMIO_SKILL_DIR}."
                    .to_string(),
                source_refs: Vec::new(),
            })
            .unwrap();

        let lookup = RuntimeSkillLookup::with_project_dir(temp.path(), temp.path().join("repo"));
        let info = lookup.find_skill("/daily-build").unwrap();

        assert_eq!(info.name, "daily-build");
        assert_eq!(info.description, "Run focused build checks");
        assert!(info.content.contains("Base directory for this skill:"));
        assert!(info.content.contains("Daily Build"));
        assert!(!info.content.contains("${COZMIO_SKILL_DIR}"));
    }

    #[test]
    fn finds_project_skill_from_ancestor_agents_dir() {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().join("repo");
        let cwd = repo.join("cozmio").join("src-tauri");
        let skill_dir = repo.join(".agents").join("skills").join("agent-bench");
        std::fs::create_dir_all(&skill_dir).unwrap();
        std::fs::create_dir_all(&cwd).unwrap();
        std::fs::write(
            skill_dir.join("SKILL.md"),
            "---\ndescription: Bench agent behavior\n---\n# Agent Bench\n\nRun it.",
        )
        .unwrap();

        let lookup = RuntimeSkillLookup::with_project_dir(temp.path().join("data"), cwd);
        let info = lookup.find_skill("agent-bench").unwrap();

        assert_eq!(info.name, "agent-bench");
        assert_eq!(info.description, "Bench agent behavior");
        assert!(info.content.contains("Agent Bench"));
    }

    #[test]
    fn rejects_path_escape_skill_names() {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().join("repo");
        let skills = repo.join(".agents").join("skills");
        std::fs::create_dir_all(&skills).unwrap();
        std::fs::write(skills.join("ok.md"), "# Ok").unwrap();

        let lookup = RuntimeSkillLookup::with_project_dir(temp.path().join("data"), repo);

        assert!(lookup.find_skill("../ok").is_none());
        assert!(lookup.find_skill("ok").is_some());
    }
}
