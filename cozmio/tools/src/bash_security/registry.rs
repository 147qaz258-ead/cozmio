//! Command specification registry.
//!
//! Loads and caches command specifications for prefix extraction
//! and autocomplete. Uses built-in specs from the `specs` module.

use once_cell::sync::Lazy;
use std::collections::HashMap;
use std::sync::Mutex;

use crate::bash_security::specs;
use crate::bash_security::types::CommandSpec;

/// Global command spec cache.
static SPEC_CACHE: Lazy<Mutex<HashMap<String, CommandSpec>>> = Lazy::new(|| {
    let mut map = HashMap::new();
    for spec in specs::all_specs() {
        map.insert(spec.name.clone(), spec);
    }
    Mutex::new(map)
});

/// Get a command specification by name.
///
/// Returns the built-in spec if available, or None.
pub fn get_command_spec(command: &str) -> Option<CommandSpec> {
    // Reject invalid command names
    if command.is_empty() || command.contains('/') || command.contains('\\') {
        return None;
    }
    if command.contains("..") {
        return None;
    }
    if command.starts_with('-') && command != "-" {
        return None;
    }

    let cache = SPEC_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    cache.get(command).cloned()
}

/// Register a command specification at runtime.
pub fn register_spec(spec: CommandSpec) {
    let mut cache = SPEC_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    cache.insert(spec.name.clone(), spec);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_get_timeout_spec() {
        let spec = get_command_spec("timeout");
        assert!(spec.is_some());
        let spec = spec.unwrap();
        assert_eq!(spec.name, "timeout");
    }

    #[test]
    fn test_get_sleep_spec() {
        let spec = get_command_spec("sleep");
        assert!(spec.is_some());
    }

    #[test]
    fn test_reject_invalid_names() {
        assert!(get_command_spec("").is_none());
        assert!(get_command_spec("/bin/ls").is_none());
        assert!(get_command_spec("..").is_none());
        assert!(get_command_spec("-flag").is_none());
    }
}
