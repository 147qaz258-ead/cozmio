pub mod claude_code;
pub mod codex;
pub mod ollama;
pub mod playwright;
pub mod windows_uia;

use crate::{catalog, AdapterDiscovery, DiscoveryConfig};

pub fn discover_builtin(config: &DiscoveryConfig) -> Vec<AdapterDiscovery> {
    vec![
        codex::discover(config),
        claude_code::discover(config),
        playwright::discover(config),
        ollama::discover(config),
    ]
}

pub fn built_in_catalog() -> Vec<catalog::CatalogEntry> {
    catalog::built_in_catalog()
}
