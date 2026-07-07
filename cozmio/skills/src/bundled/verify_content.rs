//! Content for the verify bundled skill.
//!
//! Each .md file is inlined as a string constant.
//! In the original TypeScript these were loaded via Bun's text loader.

use std::collections::HashMap;

use once_cell::sync::Lazy;

/// The main SKILL.md content for the verify skill.
/// Placeholder — in production this would be the full markdown content.
pub const SKILL_MD: &str = include_str!("verify/SKILL.md");

/// Skill reference files, keyed by relative path.
pub static SKILL_FILES: Lazy<HashMap<String, String>> = Lazy::new(|| {
    let mut m = HashMap::new();
    m.insert(
        "examples/cli.md".to_string(),
        include_str!("verify/examples/cli.md").to_string(),
    );
    m.insert(
        "examples/server.md".to_string(),
        include_str!("verify/examples/server.md").to_string(),
    );
    m
});

/// The body of SKILL.md after stripping YAML frontmatter.
/// Parses the `---` delimited frontmatter and returns the remaining content.
pub static SKILL_BODY: Lazy<String> = Lazy::new(|| {
    let md = SKILL_MD;
    // Strip YAML frontmatter (content between `---` delimiters at start).
    if md.starts_with("---") {
        if let Some(end) = md[3..].find("---") {
            return md[3 + end + 3..].trim_start().to_string();
        }
    }
    md.to_string()
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skill_files_has_expected_keys() {
        assert!(SKILL_FILES.contains_key("examples/cli.md"));
        assert!(SKILL_FILES.contains_key("examples/server.md"));
    }
}
