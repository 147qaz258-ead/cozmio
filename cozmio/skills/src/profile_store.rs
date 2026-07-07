//! Skill & Profile Store — Tauri commands for `memory/skills/*.md` and the
//! canonical user memory entrypoint `memory/USER.md`.
//!
//! Runtime layout under `<data_dir>/memory/`:
//!   USER.md                 — canonical user memory file (plain Markdown)
//!   profile.md              — legacy compatibility source only
//!   skills/<slug>.md        — reusable skill files (plain Markdown)
//!
//! Anchors:
//! - `docs/superpowers/plans/2026-05-31-stage1-04-markdown-skill-and-profile-plan.md`
//!
//! Hard rules:
//! - Code only validates path, extension, size, and write permission.
//! - Code does NOT parse Markdown headings, paragraphs, or lists.
//! - Code does NOT generate profile or skill content — that comes from
//!   the model or the user.
//! - All writes require explicit user confirmation (caller responsibility).

use std::path::{Path, PathBuf};

use serde::Serialize;

// ---- Constants ----

/// Maximum bytes for a single skill or profile file (64 KB).
const MAX_FILE_BYTES: usize = 64 * 1024;
const CANONICAL_PROFILE_FILE: &str = "USER.md";
const LEGACY_PROFILE_FILE: &str = "profile.md";

/// Allowed characters for skill slug: alphanumeric, hyphen, underscore.
fn is_valid_slug_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '-' || c == '_'
}

/// Validate and sanitize a skill slug. Returns the cleaned slug or an error.
fn validate_slug(slug: &str) -> Result<String, String> {
    if slug.is_empty() {
        return Err("slug must not be empty".to_string());
    }
    if slug.len() > 128 {
        return Err("slug too long (max 128 chars)".to_string());
    }
    let cleaned: String = slug.chars().filter(|c| is_valid_slug_char(*c)).collect();
    if cleaned != slug {
        return Err(format!(
            "slug contains invalid characters (only alphanumeric, '-', '_' allowed): {}",
            slug
        ));
    }
    Ok(slug.to_string())
}

/// Validate Markdown content. Returns Ok(()) or an error.
fn validate_content(content: &str) -> Result<(), String> {
    if content.trim().is_empty() {
        return Err("content must not be empty".to_string());
    }
    if content.len() > MAX_FILE_BYTES {
        return Err(format!(
            "content too large ({} bytes, max {})",
            content.len(),
            MAX_FILE_BYTES
        ));
    }
    Ok(())
}

/// Resolve the skills directory path.
fn skills_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("memory").join("skills")
}

/// Resolve a skill file path by slug.
fn skill_path(data_dir: &Path, slug: &str) -> PathBuf {
    skills_dir(data_dir).join(format!("{}.md", slug))
}

/// Resolve the canonical user memory path.
fn profile_path(data_dir: &Path) -> PathBuf {
    data_dir.join("memory").join(CANONICAL_PROFILE_FILE)
}

/// Resolve the legacy profile compatibility path.
fn legacy_profile_path(data_dir: &Path) -> PathBuf {
    data_dir.join("memory").join(LEGACY_PROFILE_FILE)
}

/// Copy legacy `memory/profile.md` into canonical `memory/USER.md` when
/// the canonical entrypoint has not been materialized yet.
fn migrate_legacy_profile_to_user(data_dir: &Path) -> Result<bool, String> {
    let profile = profile_path(data_dir);
    if profile.exists() {
        return Ok(false);
    }

    let legacy = legacy_profile_path(data_dir);
    if !legacy.exists() {
        return Ok(false);
    }

    let content = std::fs::read_to_string(&legacy)
        .map_err(|e| format!("failed to read legacy profile.md: {}", e))?;
    if content.trim().is_empty() {
        return Ok(false);
    }

    if let Some(parent) = profile.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create memory dir: {}", e))?;
    }

    std::fs::write(&profile, &content)
        .map_err(|e| format!("failed to write canonical USER.md: {}", e))?;

    log::info!(
        "[skill_profile_store] migrated legacy memory/profile.md -> memory/USER.md ({} bytes)",
        content.len()
    );

    Ok(true)
}

/// Get the canonical data_dir for the application.
fn get_data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("cozmio")
}

// ---- DTOs ----

#[derive(Debug, Clone, Serialize)]
pub struct SkillInfo {
    pub slug: String,
    pub path: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProfileStatus {
    pub exists: bool,
    pub path: String,
    pub size_bytes: Option<u64>,
}

// ---- Tauri Commands ----

/// Save a skill Markdown file. Creates `memory/skills/` if needed.
/// The slug is sanitized; content is written as-is (plain Markdown).
pub fn save_skill(slug: String, content: String) -> Result<SkillInfo, String> {
    let data_dir = get_data_dir();
    let slug = validate_slug(&slug)?;
    validate_content(&content)?;

    let dir = skills_dir(&data_dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("failed to create skills dir: {}", e))?;

    let path = skill_path(&data_dir, &slug);
    std::fs::write(&path, &content).map_err(|e| format!("failed to write skill: {}", e))?;

    log::info!(
        "[skill_profile_store] saved skill slug={} path={}",
        slug,
        path.display()
    );

    Ok(SkillInfo {
        slug,
        path: path.display().to_string(),
        size_bytes: content.len() as u64,
    })
}

/// List all skill files under `memory/skills/`.
pub fn list_skills() -> Result<Vec<SkillInfo>, String> {
    let data_dir = get_data_dir();
    let dir = skills_dir(&data_dir);

    if !dir.exists() {
        return Ok(Vec::new());
    }

    let entries =
        std::fs::read_dir(&dir).map_err(|e| format!("failed to read skills dir: {}", e))?;

    let mut skills: Vec<SkillInfo> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().map(|e| e == "md").unwrap_or(false) {
            let slug = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            skills.push(SkillInfo {
                slug,
                path: path.display().to_string(),
                size_bytes: size,
            });
        }
    }

    skills.sort_by(|a, b| a.slug.cmp(&b.slug));
    Ok(skills)
}

/// Delete a skill file by slug.
pub fn delete_skill(slug: String) -> Result<(), String> {
    let data_dir = get_data_dir();
    let slug = validate_slug(&slug)?;
    let path = skill_path(&data_dir, &slug);

    if !path.exists() {
        return Err(format!("skill not found: {}", slug));
    }

    std::fs::remove_file(&path).map_err(|e| format!("failed to delete skill: {}", e))?;

    log::info!(
        "[skill_profile_store] deleted skill slug={} path={}",
        slug,
        path.display()
    );

    Ok(())
}

/// Get the current profile status.
pub fn get_profile() -> Result<ProfileStatus, String> {
    let data_dir = get_data_dir();
    migrate_legacy_profile_to_user(&data_dir)?;
    let path = profile_path(&data_dir);

    if path.exists() {
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        Ok(ProfileStatus {
            exists: true,
            path: path.display().to_string(),
            size_bytes: Some(size),
        })
    } else {
        Ok(ProfileStatus {
            exists: false,
            path: path.display().to_string(),
            size_bytes: None,
        })
    }
}

/// Read the profile content. Returns None if it doesn't exist.
pub fn read_profile() -> Result<Option<String>, String> {
    let data_dir = get_data_dir();
    migrate_legacy_profile_to_user(&data_dir)?;
    let path = profile_path(&data_dir);

    if !path.exists() {
        return Ok(None);
    }

    std::fs::read_to_string(&path)
        .map(Some)
        .map_err(|e| format!("failed to read profile: {}", e))
}

/// Update (or create) the profile. Content is plain Markdown.
pub fn update_profile(content: String) -> Result<ProfileStatus, String> {
    let data_dir = get_data_dir();
    validate_content(&content)?;

    let path = profile_path(&data_dir);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create memory dir: {}", e))?;
    }

    std::fs::write(&path, &content).map_err(|e| format!("failed to write profile: {}", e))?;

    log::info!(
        "[skill_profile_store] updated profile path={} size={}",
        path.display(),
        content.len()
    );

    Ok(ProfileStatus {
        exists: true,
        path: path.display().to_string(),
        size_bytes: Some(content.len() as u64),
    })
}

/// Delete the profile file.
pub fn delete_profile() -> Result<(), String> {
    let data_dir = get_data_dir();
    let path = profile_path(&data_dir);
    let legacy_path = legacy_profile_path(&data_dir);

    if !path.exists() && !legacy_path.exists() {
        return Err("profile does not exist".to_string());
    }

    if path.exists() {
        std::fs::remove_file(&path).map_err(|e| format!("failed to delete profile: {}", e))?;
    }
    if legacy_path.exists() {
        std::fs::remove_file(&legacy_path)
            .map_err(|e| format!("failed to delete legacy profile: {}", e))?;
    }

    log::info!(
        "[skill_profile_store] deleted canonical profile path={}",
        path.display()
    );

    Ok(())
}

/// Ensure the skills directory exists. Called at startup.
pub fn ensure_skills_dir(data_dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(skills_dir(data_dir))
}

/// Migrate `human_context.md` to canonical `memory/USER.md` if the latter doesn't exist.
/// Returns true if migration happened, false if skipped (canonical file already exists
/// or human_context.md doesn't exist).
pub fn migrate_human_context_to_profile(data_dir: &Path) -> Result<bool, String> {
    let profile = profile_path(data_dir);
    if profile.exists() {
        return Ok(false);
    }

    let legacy = data_dir.join("human_context.md");
    if !legacy.exists() {
        return Ok(false);
    }

    let content = std::fs::read_to_string(&legacy)
        .map_err(|e| format!("failed to read human_context.md: {}", e))?;

    if content.trim().is_empty() {
        return Ok(false);
    }

    if let Some(parent) = profile.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create memory dir: {}", e))?;
    }

    std::fs::write(&profile, &content).map_err(|e| format!("failed to write USER.md: {}", e))?;

    log::info!(
        "[skill_profile_store] migrated human_context.md -> memory/USER.md ({} bytes)",
        content.len()
    );

    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_slug_accepts_valid() {
        assert_eq!(validate_slug("coding").unwrap(), "coding");
        assert_eq!(validate_slug("my-skill").unwrap(), "my-skill");
        assert_eq!(validate_slug("skill_01").unwrap(), "skill_01");
    }

    #[test]
    fn validate_slug_rejects_empty() {
        assert!(validate_slug("").is_err());
    }

    #[test]
    fn validate_slug_rejects_special_chars() {
        assert!(validate_slug("my skill").is_err());
        assert!(validate_slug("skill/slash").is_err());
        assert!(validate_slug("skill.dot").is_err());
    }

    #[test]
    fn validate_slug_rejects_too_long() {
        let long = "a".repeat(129);
        assert!(validate_slug(&long).is_err());
    }

    #[test]
    fn validate_content_rejects_empty() {
        assert!(validate_content("").is_err());
        assert!(validate_content("   \n  ").is_err());
    }

    #[test]
    fn validate_content_rejects_too_large() {
        let big = "x".repeat(MAX_FILE_BYTES + 1);
        assert!(validate_content(&big).is_err());
    }

    #[test]
    fn validate_content_accepts_normal() {
        assert!(validate_content("# My Skill\n\nSome content.").is_ok());
    }

    #[test]
    fn save_and_list_skills_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path();

        ensure_skills_dir(data_dir).unwrap();

        let dir = skills_dir(data_dir);
        std::fs::write(dir.join("test-skill.md"), "# Test\n\nHello.").unwrap();

        // List should find it
        let entries = std::fs::read_dir(&dir).unwrap();
        let files: Vec<_> = entries
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().map(|e| e == "md").unwrap_or(false))
            .collect();
        assert_eq!(files.len(), 1);
        assert!(files[0].path().to_string_lossy().contains("test-skill.md"));
    }

    #[test]
    fn save_and_delete_skill_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path();

        ensure_skills_dir(data_dir).unwrap();
        let path = skill_path(data_dir, "ephemeral");
        std::fs::write(&path, "# Ephemeral").unwrap();
        assert!(path.exists());

        std::fs::remove_file(&path).unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn profile_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path();

        let path = profile_path(data_dir);
        assert!(!path.exists());
        assert!(path.ends_with("USER.md"));

        // Create
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "# Profile\n\nUser info.").unwrap();
        assert!(path.exists());

        // Read
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("User info."));

        // Delete
        std::fs::remove_file(&path).unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn migrate_human_context_copies_when_profile_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path();

        // Write legacy file
        std::fs::write(data_dir.join("human_context.md"), "Legacy context content.").unwrap();

        let migrated = migrate_human_context_to_profile(data_dir).unwrap();
        assert!(migrated);

        let profile = profile_path(data_dir);
        assert!(profile.exists());
        assert!(profile.ends_with("USER.md"));
        let content = std::fs::read_to_string(&profile).unwrap();
        assert_eq!(content, "Legacy context content.");
    }

    #[test]
    fn migrate_legacy_profile_copies_to_canonical_user_file() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path();
        let legacy = legacy_profile_path(data_dir);
        std::fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        std::fs::write(&legacy, "Legacy profile content.").unwrap();

        let migrated = migrate_legacy_profile_to_user(data_dir).unwrap();
        assert!(migrated);
        assert!(profile_path(data_dir).exists());
        assert_eq!(
            std::fs::read_to_string(profile_path(data_dir)).unwrap(),
            "Legacy profile content."
        );
    }

    #[test]
    fn migrate_skips_when_profile_exists() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path();

        // Write both
        std::fs::write(data_dir.join("human_context.md"), "Legacy.").unwrap();
        let profile = profile_path(data_dir);
        std::fs::create_dir_all(profile.parent().unwrap()).unwrap();
        std::fs::write(&profile, "Existing profile.").unwrap();

        let migrated = migrate_human_context_to_profile(data_dir).unwrap();
        assert!(!migrated);

        // Profile should be unchanged
        let content = std::fs::read_to_string(&profile).unwrap();
        assert_eq!(content, "Existing profile.");
    }

    #[test]
    fn migrate_skips_when_no_legacy() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path();

        let migrated = migrate_human_context_to_profile(data_dir).unwrap();
        assert!(!migrated);
        assert!(!profile_path(data_dir).exists());
    }
}
