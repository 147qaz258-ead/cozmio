use serde::{Deserialize, Serialize};

use super::types::ExecutorInstallManifest;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogEntry {
    pub adapter_id: String,
    pub id: String,
    pub display_name: String,
    pub kind: String,
    pub presence_status: String,
    pub platforms: Vec<String>,
    pub supported_actions: Vec<String>,
    pub install_methods: Vec<InstallMethod>,
    pub install_manifest: Option<ExecutorInstallManifest>,
    pub official_source: OfficialSource,
    pub publisher: String,
    pub license_ref: String,
    pub capabilities_after_install: Vec<String>,
    pub probe_after_install: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallMethod {
    pub mode: String,
    pub label: String,
    pub command_preview: Option<Vec<String>>,
    pub requires_user_confirmation: bool,
    pub executes_automatically: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfficialSource {
    pub source_kind: String,
    pub source_ref: String,
    pub verified: bool,
    pub license_ref: String,
}

pub fn built_in_catalog() -> Vec<CatalogEntry> {
    vec![
        entry(
            "codex",
            "Codex",
            "coding_agent",
            "OpenAI",
            "Apache-2.0",
            "npm",
            "https://www.npmjs.com/package/@openai/codex",
            &["summon", "install", "configure", "open_logs"],
            &["CODEX_HOME", "codex --version"],
        ),
        entry(
            "claude-code",
            "Claude Code",
            "coding_agent",
            "Anthropic",
            "Proprietary",
            "official_docs",
            "https://docs.anthropic.com/en/docs/claude-code",
            &["install", "configure", "open_logs"],
            &["observer_status", "claude --version"],
        ),
        entry(
            "playwright",
            "Playwright",
            "browser_automation",
            "Microsoft",
            "Apache-2.0",
            "npm",
            "https://www.npmjs.com/package/playwright",
            &["install", "configure", "open_logs"],
            &["node --version", "playwright package probe"],
        ),
        entry(
            "ollama",
            "Ollama",
            "model_worker",
            "Ollama",
            "MIT",
            "official_download",
            "https://ollama.com/download",
            &["summon", "install", "configure", "open_logs"],
            &["http://127.0.0.1:11434/api/tags", "ollama --version"],
        ),
        entry(
            "windows-uia",
            "Windows UI Automation",
            "gui_readonly",
            "Microsoft Windows",
            "Windows SDK",
            "platform_capability",
            "https://learn.microsoft.com/windows/win32/winauto/entry-uiauto-win32",
            &["install", "configure", "open_logs"],
            &["sidecar path exists"],
        ),
        entry(
            "openhands",
            "OpenHands",
            "coding_agent",
            "All Hands AI",
            "MIT",
            "github",
            "https://github.com/All-Hands-AI/OpenHands",
            &["install", "configure", "open_logs"],
            &["configured runtime path"],
        ),
        entry(
            "browser-use",
            "Browser Use",
            "browser_automation",
            "browser-use",
            "MIT",
            "github",
            "https://github.com/browser-use/browser-use",
            &["install", "configure", "open_logs"],
            &["configured runtime path"],
        ),
    ]
}

pub fn validate_catalog(entries: &[CatalogEntry]) -> Result<(), String> {
    let mut ids = std::collections::BTreeSet::new();
    for entry in entries {
        if entry.adapter_id.trim().is_empty() {
            return Err(String::from("catalog entry has empty adapter_id"));
        }
        if !ids.insert(entry.adapter_id.as_str()) {
            return Err(format!(
                "duplicate catalog adapter_id: {}",
                entry.adapter_id
            ));
        }
        if entry.install_methods.is_empty() {
            return Err(format!("{} has no install methods", entry.adapter_id));
        }
        if entry.official_source.source_kind.trim().is_empty() {
            return Err(format!("{} has no source kind", entry.adapter_id));
        }
        if entry.publisher.trim().is_empty() || entry.license_ref.trim().is_empty() {
            return Err(format!("{} is missing policy metadata", entry.adapter_id));
        }
        if entry.probe_after_install.is_empty() {
            return Err(format!("{} has no post-install probe", entry.adapter_id));
        }
        if entry
            .install_methods
            .iter()
            .any(|method| method.executes_automatically)
        {
            return Err(format!(
                "{} contains an auto-executing install method",
                entry.adapter_id
            ));
        }
    }
    Ok(())
}

fn entry(
    adapter_id: &str,
    display_name: &str,
    kind: &str,
    publisher: &str,
    license_ref: &str,
    source_kind: &str,
    source_ref: &str,
    capabilities_after_install: &[&str],
    probe_after_install: &[&str],
) -> CatalogEntry {
    let adapter_id_value = adapter_id.to_string();
    CatalogEntry {
        adapter_id: adapter_id_value.clone(),
        id: adapter_id_value.clone(),
        display_name: display_name.to_string(),
        kind: kind.to_string(),
        presence_status: String::from("installable"),
        platforms: vec![
            String::from("windows"),
            String::from("macos"),
            String::from("linux"),
        ],
        supported_actions: capabilities_after_install
            .iter()
            .filter(|value| matches!(**value, "summon" | "install" | "configure" | "open_logs"))
            .map(|value| value.to_string())
            .collect(),
        install_methods: vec![InstallMethod {
            mode: String::from("manual"),
            label: String::from("Manual install; Cozmio does not execute this command"),
            command_preview: None,
            requires_user_confirmation: true,
            executes_automatically: false,
        }],
        install_manifest: Some(ExecutorInstallManifest {
            adapter_id: adapter_id_value,
            source_kind: source_kind.to_string(),
            source_url: Some(source_ref.to_string()),
            publisher: Some(publisher.to_string()),
            license: Some(license_ref.to_string()),
            version: None,
            expected_hash: None,
            execution_policy: String::from("blocked_unverified_hash"),
            command_preview: None,
            requires_admin: false,
            install_root: None,
        }),
        official_source: OfficialSource {
            source_kind: source_kind.to_string(),
            source_ref: source_ref.to_string(),
            verified: false,
            license_ref: license_ref.to_string(),
        },
        publisher: publisher.to_string(),
        license_ref: license_ref.to_string(),
        capabilities_after_install: capabilities_after_install
            .iter()
            .map(|value| value.to_string())
            .collect(),
        probe_after_install: probe_after_install
            .iter()
            .map(|value| value.to_string())
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_catalog_validates_policy_metadata() {
        validate_catalog(&built_in_catalog()).expect("built-in catalog should validate");
    }
}
