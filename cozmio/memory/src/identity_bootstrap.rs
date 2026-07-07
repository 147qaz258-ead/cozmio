//! Identity Memory Bootstrap.
//!
//! Creates a minimal identity.md template on first startup.
//! RP-7: The template is now minimal — only the "# Identity" heading.
//! No hardcoded role description, behavior principles, or Chinese prompts.
//! The model learns its role from other system prompt components.

use std::path::Path;

/// RP-7: Minimal identity template — just the heading.
/// No hardcoded Chinese prompt, no behavior principles.
/// The model infers its role from system prompt, not from this template.
const DEFAULT_IDENTITY: &str = "# Identity\n";

/// Create or load the minimal identity.md template.
///
/// Rules:
/// - If `identity.md` does not exist: create default template.
/// - If `identity.md` exists but is empty or only whitespace: replace scaffold with default template.
/// - If `identity.md` exists with content: preserve user content (idempotent).
///
/// The default template defines agent role without inferring user preferences.
/// Does not read screen/world data — purely a static role definition.
pub fn create_default_identity(data_dir: &Path) -> Result<(), String> {
    let identity_path = data_dir.join("memory").join("identity.md");
    if identity_path.exists() {
        // If only whitespace/scaffold, replace with default; otherwise preserve user content
        if let Ok(content) = std::fs::read_to_string(&identity_path) {
            if !content.trim().is_empty() {
                // User has content — preserve it
                return Ok(());
            }
        }
    }

    if let Some(parent) = identity_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("create parent for identity.md failed: {e}"))?;
    }

    atomic_write(&identity_path, DEFAULT_IDENTITY.as_bytes())?;
    log::info!(
        "[identity_bootstrap] created/refreshed default identity.md at {}",
        identity_path.display()
    );
    Ok(())
}

/// Atomic write: write to a .tmp sibling, then rename.
fn atomic_write(path: &Path, content: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, content)
        .map_err(|e| format!("write tmp {} failed: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path)
        .map_err(|e| format!("rename {} -> {} failed: {e}", tmp.display(), path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_data_dir() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn fresh_dir_creates_default_identity() {
        let dir = temp_data_dir();
        let data_dir = dir.path();

        create_default_identity(data_dir).unwrap();

        let identity_path = data_dir.join("memory").join("identity.md");
        assert!(identity_path.exists());

        let content = std::fs::read_to_string(&identity_path).unwrap();
        // RP-7: minimal template is just "# Identity\n"
        assert!(content.starts_with("# Identity"));
    }

    #[test]
    fn existing_identity_is_not_overwritten() {
        let dir = temp_data_dir();
        let data_dir = dir.path();

        // Pre-create a custom identity.md with content
        let identity_path = data_dir.join("memory").join("identity.md");
        std::fs::create_dir_all(identity_path.parent().unwrap()).unwrap();
        std::fs::write(&identity_path, "# Custom Identity\n\nUser wrote this.\n").unwrap();

        create_default_identity(data_dir).unwrap();

        let content = std::fs::read_to_string(&identity_path).unwrap();
        assert!(content.contains("Custom Identity"));
        assert!(content.contains("User wrote this"));
        assert!(!content.contains("你是 Cozmio"));
    }

    #[test]
    fn empty_identity_is_replaced_with_default() {
        let dir = temp_data_dir();
        let data_dir = dir.path();

        // Pre-create an empty identity.md (scaffold from workspace_bootstrap)
        let identity_path = data_dir.join("memory").join("identity.md");
        std::fs::create_dir_all(identity_path.parent().unwrap()).unwrap();
        std::fs::write(&identity_path, "").unwrap();

        create_default_identity(data_dir).unwrap();

        let content = std::fs::read_to_string(&identity_path).unwrap();
        // RP-7: minimal template is just "# Identity\n"
        assert!(content.starts_with("# Identity"));
    }

    #[test]
    fn default_identity_does_not_infer_user_preferences() {
        // The template must NOT contain user preference inference patterns
        assert!(!DEFAULT_IDENTITY.contains("偏好"));
        assert!(!DEFAULT_IDENTITY.contains("用户喜欢"));
        assert!(!DEFAULT_IDENTITY.contains("根据 screen"));
        assert!(!DEFAULT_IDENTITY.contains("根据 world"));
    }

    #[test]
    fn bootstrap_is_idempotent() {
        let dir = temp_data_dir();
        let data_dir = dir.path();

        create_default_identity(data_dir).unwrap();
        create_default_identity(data_dir).unwrap();

        let identity_path = data_dir.join("memory").join("identity.md");
        let content = std::fs::read_to_string(&identity_path).unwrap();
        assert_eq!(content, DEFAULT_IDENTITY);
    }
}
