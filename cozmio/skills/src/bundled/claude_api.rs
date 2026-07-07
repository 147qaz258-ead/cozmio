//! Bundled skill: claude-api — reference for the Claude API / Anthropic SDK.
//!
//! Build apps with the Claude API or Anthropic SDK. The prompt dynamically
//! includes documentation based on the detected project language.

use std::collections::HashMap;

use super::super::bundled_skills::{BundledSkillDefinition, ContentBlock};
use super::claude_api_content::{SkillModelVars, SKILL_FILES, SKILL_PROMPT};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DetectedLanguage {
    Python,
    TypeScript,
    Java,
    Go,
    Ruby,
    CSharp,
    Php,
    Curl,
}

const LANGUAGE_INDICATORS: [(DetectedLanguage, &[&str]); 8] = [
    (DetectedLanguage::Python, &[".py", "requirements.txt", "pyproject.toml", "setup.py", "Pipfile"]),
    (DetectedLanguage::TypeScript, &[".ts", ".tsx", "tsconfig.json", "package.json"]),
    (DetectedLanguage::Java, &[".java", "pom.xml", "build.gradle"]),
    (DetectedLanguage::Go, &[".go", "go.mod"]),
    (DetectedLanguage::Ruby, &[".rb", "Gemfile"]),
    (DetectedLanguage::CSharp, &[".cs", ".csproj"]),
    (DetectedLanguage::Php, &[".php", "composer.json"]),
    (DetectedLanguage::Curl, &[]),
];

/// Detect the project language by scanning directory entries
/// for indicator files/extensions.
fn detect_language(entries: &[String]) -> Option<DetectedLanguage> {
    for (lang, indicators) in LANGUAGE_INDICATORS {
        if indicators.is_empty() {
            continue;
        }
        for indicator in indicators {
            if indicator.starts_with('.') {
                if entries.iter().any(|e| e.ends_with(indicator)) {
                    return Some(lang);
                }
            } else if entries.iter().any(|e| e == indicator) {
                return Some(lang);
            }
        }
    }
    None
}

fn lang_prefix(lang: DetectedLanguage) -> &'static str {
    match lang {
        DetectedLanguage::Python => "python/",
        DetectedLanguage::TypeScript => "typescript/",
        DetectedLanguage::Java => "java/",
        DetectedLanguage::Go => "go/",
        DetectedLanguage::Ruby => "ruby/",
        DetectedLanguage::CSharp => "csharp/",
        DetectedLanguage::Php => "php/",
        DetectedLanguage::Curl => "curl/",
    }
}

fn lang_str(lang: DetectedLanguage) -> &'static str {
    match lang {
        DetectedLanguage::Python => "python",
        DetectedLanguage::TypeScript => "typescript",
        DetectedLanguage::Java => "java",
        DetectedLanguage::Go => "go",
        DetectedLanguage::Ruby => "ruby",
        DetectedLanguage::CSharp => "csharp",
        DetectedLanguage::Php => "php",
        DetectedLanguage::Curl => "curl",
    }
}

fn files_for_language(lang: DetectedLanguage) -> Vec<String> {
    let prefix = lang_prefix(lang);
    SKILL_FILES
        .keys()
        .filter(|p| p.starts_with(prefix) || p.starts_with("shared/"))
        .cloned()
        .collect()
}

/// Strip HTML comments and expand {{VAR}} placeholders.
fn process_content(md: &str, vars: &SkillModelVars) -> String {
    let mut out = md.to_string();
    // Strip HTML comments iteratively (handles nested comments).
    loop {
        let prev = out.clone();
        // Find and remove one <!-- ... --> comment at a time.
        if let Some(start) = out.find("<!--") {
            if let Some(end) = out[start..].find("-->") {
                let comment_end = start + end + 3;
                let mut new_out = out[..start].to_string();
                // Preserve one newline if the comment consumed one.
                if comment_end < out.len() && out.as_bytes()[comment_end] == b'\n' {
                    new_out.push('\n');
                    new_out.push_str(&out[comment_end + 1..]);
                } else {
                    new_out.push_str(&out[comment_end..]);
                }
                out = new_out;
                continue; // Process next comment in same iteration.
            }
        }
        if out == prev {
            break;
        }
    }

    // Expand {{VAR}} placeholders.
    vars.expand(&out)
}

fn build_inline_reference(file_paths: &[String]) -> String {
    let mut sorted_paths = file_paths.to_vec();
    sorted_paths.sort();

    let mut sections: Vec<String> = Vec::new();
    for file_path in &sorted_paths {
        if let Some(md) = SKILL_FILES.get(file_path) {
            let processed = process_content(md, &SkillModelVars::default());
            sections.push(format!(
                "<doc path=\"{}\">\n{}\n</doc>",
                file_path,
                processed.trim()
            ));
        }
    }
    sections.join("\n\n")
}

const INLINE_READING_GUIDE: &str = r#"## Reference Documentation

The relevant documentation for your detected language is included below in `<doc>` tags. Each tag has a `path` attribute showing its original file path. Use this to find the right section:

### Quick Task Reference

**Single text classification/summarization/extraction/Q&A:**
→ Refer to `{lang}/claude-api/README.md`

**Chat UI or real-time response display:**
→ Refer to `{lang}/claude-api/README.md` + `{lang}/claude-api/streaming.md`

**Long-running conversations (may exceed context window):**
→ Refer to `{lang}/claude-api/README.md` — see Compaction section

**Prompt caching / optimize caching / "why is my cache hit rate low":**
→ Refer to `shared/prompt-caching.md` + `{lang}/claude-api/README.md` (Prompt Caching section)

**Function calling / tool use / agents:**
→ Refer to `{lang}/claude-api/README.md` + `shared/tool-use-concepts.md` + `{lang}/claude-api/tool-use.md`

**Batch processing (non-latency-sensitive):**
→ Refer to `{lang}/claude-api/README.md` + `{lang}/claude-api/batches.md`

**File uploads across multiple requests:**
→ Refer to `{lang}/claude-api/README.md` + `{lang}/claude-api/files-api.md`

**Agent with built-in tools (file/web/terminal) (Python & TypeScript only):**
→ Refer to `{lang}/agent-sdk/README.md` + `{lang}/agent-sdk/patterns.md`

**Error handling:**
→ Refer to `shared/error-codes.md`

**Latest docs via WebFetch:**
→ Refer to `shared/live-sources.md` for URLs"#;

fn build_prompt(lang: Option<DetectedLanguage>, args: &str) -> String {
    let vars = SkillModelVars::default();
    let clean_prompt = process_content(SKILL_PROMPT, &vars);

    let base_prompt = match clean_prompt.find("## Reading Guide") {
        Some(idx) => clean_prompt[..idx].trim_end().to_string(),
        None => clean_prompt.clone(),
    };

    let mut parts: Vec<String> = vec![base_prompt];

    match lang {
        Some(l) => {
            let file_paths = files_for_language(l);
            let reading_guide = INLINE_READING_GUIDE.replace("{lang}", lang_str(l));
            parts.push(reading_guide);
            parts.push(
                "---\n\n## Included Documentation\n\n".to_string()
                    + &build_inline_reference(&file_paths),
            );
        }
        None => {
            parts.push(INLINE_READING_GUIDE.replace("{lang}", "unknown"));
            parts.push(
                "No project language was auto-detected. Ask the user which language they are using, then refer to the matching docs below.".to_string(),
            );
            let all_paths = SKILL_FILES.keys();
            parts.push(
                "---\n\n## Included Documentation\n\n".to_string()
                    + &build_inline_reference(&all_paths),
            );
        }
    }

    // Preserve the "When to Use WebFetch" and "Common Pitfalls" sections.
    if let Some(idx) = clean_prompt.find("## When to Use WebFetch") {
        parts.push(clean_prompt[idx..].trim_end().to_string());
    }

    if !args.is_empty() {
        parts.push(format!("## User Request\n\n{}", args));
    }

    parts.join("\n\n")
}

fn get_prompt(args: &str) -> Vec<ContentBlock> {
    // In the original TS, detectLanguage() reads cwd directory entries.
    // For cozmio's Rust port, detection must happen at the call site.
    // The prompt function receives args only; for now we generate the
    // full prompt with no language detection (all docs included).
    let prompt = build_prompt(None, args);
    vec![ContentBlock::Text { text: prompt }]
}

/// Return the bundled skill definition for `/claude-api`.
pub fn claude_api_skill() -> BundledSkillDefinition {
    BundledSkillDefinition {
        name: "claude-api".to_string(),
        description: "Build apps with the Claude API or Anthropic SDK.\n\
            TRIGGER when: code imports `anthropic`/`@anthropic-ai/sdk`/`claude_agent_sdk`, \
            or user asks to use Claude API, Anthropic SDKs, or Agent SDK.\n\
            DO NOT TRIGGER when: code imports `openai`/other AI SDK, general programming, \
            or ML/data-science tasks.".to_string(),
        aliases: vec![],
        when_to_use: None,
        argument_hint: None,
        allowed_tools: vec![
            "Read".to_string(),
            "Grep".to_string(),
            "Glob".to_string(),
            "WebFetch".to_string(),
        ],
        model: None,
        disable_model_invocation: false,
        user_invocable: true,
        is_enabled: None,
        hooks: None,
        context: None,
        agent: None,
        files: HashMap::new(),
        get_prompt_for_command: get_prompt,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_language_python() {
        let entries: Vec<String> = vec!["main.py".to_string(), "requirements.txt".to_string()];
        assert_eq!(detect_language(&entries), Some(DetectedLanguage::Python));
    }

    #[test]
    fn detect_language_none() {
        let entries: Vec<String> = vec!["main.c".to_string()];
        assert_eq!(detect_language(&entries), None);
    }

    #[test]
    fn get_prompt_returns_text() {
        let blocks = get_prompt("how to use streaming");
        match &blocks[0] {
            ContentBlock::Text { text } => assert!(text.contains("User Request")),
            _ => panic!("expected text block"),
        }
    }
}
