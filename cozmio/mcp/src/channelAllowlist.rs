//! Approved channel plugins allowlist.
//!
//! Entries only register if {marketplace, plugin} is on this list. Server:
//! entries always fail (schema is plugin-only). The dev-mode flag bypasses
//! for both kinds.
//!
//! Plugin-level granularity: if a plugin is approved, all its channel
//! servers are. Per-server gating was overengineering — a plugin that
//! sprouts a malicious second server is already compromised, and per-server
//! entries would break on harmless plugin refactors.
//!
//! The allowlist check is a pure {marketplace, plugin} comparison against
//! the user's typed tag. The gate's separate 'marketplace' step verifies
//! the tag matches what's actually installed before this check runs.

use std::env;

use serde::{Deserialize, Serialize};

/// A single entry on the approved-channels allowlist.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChannelAllowlistEntry {
    pub marketplace: String,
    pub plugin: String,
}

/// Overall channels on/off. Checked before any per-server gating —
/// when false, --channels is a no-op and no handlers register.
/// Controlled via the `COZMIO_CHANNELS_ENABLED` env var (default: false).
pub fn is_channels_enabled() -> bool {
    env::var("COZMIO_CHANNELS_ENABLED")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

/// Load the channel allowlist from the `COZMIO_CHANNEL_ALLOWLIST` env var.
///
/// The env var must contain a JSON array of `{marketplace, plugin}` objects.
/// If the var is missing or parsing fails, returns an empty list.
pub fn get_channel_allowlist() -> Vec<ChannelAllowlistEntry> {
    let raw = match env::var("COZMIO_CHANNEL_ALLOWLIST") {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };
    match serde_json::from_str(&raw) {
        Ok(entries) => entries,
        Err(e) => {
            tracing::warn!("failed to parse COZMIO_CHANNEL_ALLOWLIST: {e}");
            Vec::new()
        }
    }
}

/// Parse a plugin identifier like `"slack@anthropic"` into `(name, marketplace)`.
///
/// Returns `(name, Some(marketplace))` if the `@` separator is present,
/// or `(full, None)` if there is no `@`.
pub fn parse_plugin_identifier(source: &str) -> (String, Option<String>) {
    if let Some(at) = source.rfind('@') {
        let name = source[..at].to_string();
        let marketplace = source[at + 1..].to_string();
        (name, Some(marketplace))
    } else {
        (source.to_string(), None)
    }
}

/// Pure allowlist check keyed off the connection's pluginSource — for UI
/// pre-filtering so the IDE only shows "Enable channel?" for servers that will
/// actually pass the gate. Not a security boundary: channel_enable still runs
/// the full gate.
///
/// Returns false for None plugin_source (non-plugin server — can never match
/// the {marketplace, plugin}-keyed ledger) and for @-less sources
/// (builtin/inline — same reason).
pub fn is_channel_allowlisted(plugin_source: Option<&str>) -> bool {
    let source = match plugin_source {
        Some(s) => s,
        None => return false,
    };
    let (name, marketplace) = parse_plugin_identifier(source);
    let Some(marketplace) = marketplace else {
        return false;
    };
    get_channel_allowlist()
        .iter()
        .any(|e| e.plugin == name && e.marketplace == marketplace)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_plugin_identifier_with_marketplace() {
        let (name, mp) = parse_plugin_identifier("slack@anthropic");
        assert_eq!(name, "slack");
        assert_eq!(mp.as_deref(), Some("anthropic"));
    }

    #[test]
    fn parse_plugin_identifier_without_marketplace() {
        let (name, mp) = parse_plugin_identifier("builtin-thing");
        assert_eq!(name, "builtin-thing");
        assert!(mp.is_none());
    }

    #[test]
    fn is_channel_allowlisted_none_source() {
        assert!(!is_channel_allowlisted(None));
    }

    #[test]
    fn is_channel_allowlisted_no_marketplace() {
        assert!(!is_channel_allowlisted(Some("local-only")));
    }
}
