//! Channel notifications — lets an MCP server push user messages into the
//! conversation.
//!
//! A "channel" (Discord, Slack, SMS, etc.) is just an MCP server that:
//!   - exposes tools for outbound messages (e.g. `send_message`) — standard MCP
//!   - sends `notifications/claude/channel` notifications for inbound — this file
//!
//! The notification handler wraps the content in a <channel> tag and
//! enqueues it. The model sees where the message came from and decides which
//! tool to reply with.

use std::collections::HashMap;
use std::env;

use serde::{Deserialize, Serialize};

use super::channel_allowlist::{
    get_channel_allowlist, is_channels_enabled, parse_plugin_identifier, ChannelAllowlistEntry,
};

// ---------------------------------------------------------------------------
// XML tag constant
// ---------------------------------------------------------------------------

pub const CHANNEL_TAG: &str = "channel";

// ---------------------------------------------------------------------------
// Notification schemas (serde structs replacing zod lazy schemas)
// ---------------------------------------------------------------------------

/// Inbound channel message notification.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ChannelMessageNotification {
    pub method: String, // "notifications/claude/channel"
    pub params: ChannelMessageParams,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ChannelMessageParams {
    pub content: String,
    /// Opaque passthrough — thread_id, user, whatever the channel wants the
    /// model to see. Rendered as attributes on the <channel> tag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<HashMap<String, String>>,
}

// ---------------------------------------------------------------------------
// Permission notification (inbound: server -> CC)
// ---------------------------------------------------------------------------

pub const CHANNEL_PERMISSION_METHOD: &str = "notifications/claude/channel/permission";

/// Structured permission reply from a channel server.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ChannelPermissionNotification {
    pub method: String, // CHANNEL_PERMISSION_METHOD
    pub params: ChannelPermissionParams,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ChannelPermissionParams {
    pub request_id: String,
    pub behavior: PermissionBehavior,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PermissionBehavior {
    Allow,
    Deny,
}

// ---------------------------------------------------------------------------
// Permission request (outbound: CC -> server)
// ---------------------------------------------------------------------------

pub const CHANNEL_PERMISSION_REQUEST_METHOD: &str =
    "notifications/claude/channel/permission_request";

/// Outbound permission request parameters — CC sends this, doesn't validate it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChannelPermissionRequestParams {
    pub request_id: String,
    pub tool_name: String,
    pub description: String,
    /// JSON-stringified tool input, truncated to 200 chars. Full input is in
    /// the local terminal dialog; this is a phone-sized preview.
    pub input_preview: String,
}

// ---------------------------------------------------------------------------
// XML helpers
// ---------------------------------------------------------------------------

/// Escape a string value for safe use inside an XML attribute (double-quoted).
/// Replaces `&`, `<`, `>`, `"`, `'` with their entity equivalents.
pub fn escape_xml_attr(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Meta keys become XML attribute NAMES — a crafted key like
/// `x="" injected="y` would break out of the attribute structure. Only
/// accept keys that look like plain identifiers.
fn is_safe_meta_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .chars()
            .enumerate()
            .all(|(i, c)| c.is_ascii_alphabetic() || c == '_' || (i > 0 && c.is_ascii_digit()))
}

/// Wrap a channel message in a `<channel>` XML tag with source and meta attrs.
pub fn wrap_channel_message(
    server_name: &str,
    content: &str,
    meta: Option<&HashMap<String, String>>,
) -> String {
    let mut attrs = format!(" source=\"{}\"", escape_xml_attr(server_name));
    if let Some(m) = meta {
        for (k, v) in m {
            if is_safe_meta_key(k) {
                attrs.push_str(&format!(" {}=\"{}\"", k, escape_xml_attr(v)));
            }
        }
    }
    format!("<{CHANNEL_TAG}{attrs}>\n{content}\n</{CHANNEL_TAG}>")
}

// ---------------------------------------------------------------------------
// Effective allowlist
// ---------------------------------------------------------------------------

/// Subscription tier for policy gating.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubscriptionType {
    Individual,
    Team,
    Enterprise,
}

/// Source of the effective allowlist entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AllowlistSource {
    Org,
    Ledger,
}

/// Effective allowlist for the current session. Team/enterprise orgs can set
/// allowed_channel_plugins in managed settings — when set, it REPLACES the
/// ledger (admin owns the trust decision). Undefined falls back to the ledger.
pub fn get_effective_channel_allowlist(
    sub: SubscriptionType,
    org_list: Option<&[ChannelAllowlistEntry]>,
) -> (Vec<ChannelAllowlistEntry>, AllowlistSource) {
    match (sub, org_list) {
        (SubscriptionType::Team | SubscriptionType::Enterprise, Some(list)) => {
            (list.to_vec(), AllowlistSource::Org)
        }
        _ => (get_channel_allowlist(), AllowlistSource::Ledger),
    }
}

// ---------------------------------------------------------------------------
// Channel gate result
// ---------------------------------------------------------------------------

/// Why a server was skipped during channel gating.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkipKind {
    Capability,
    Disabled,
    Auth,
    Policy,
    Session,
    Marketplace,
    Allowlist,
}

/// Result of gating a channel server.
#[derive(Debug, Clone, PartialEq)]
pub enum ChannelGateResult {
    Register,
    Skip { kind: SkipKind, reason: String },
}

// ---------------------------------------------------------------------------
// Channel entry lookup
// ---------------------------------------------------------------------------

/// A parsed --channels entry (user's trust declaration).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelEntry {
    pub name: String,
    pub kind: ChannelEntryKind,
    pub marketplace: String,
    /// Per-entry dev bypass flag.
    pub dev: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelEntryKind {
    Server,
    Plugin,
}

/// Match a connected MCP server against the user's parsed --channels entries.
/// server-kind is exact match on bare name; plugin-kind matches on the second
/// segment of plugin:X:Y.
pub fn find_channel_entry<'a>(
    server_name: &str,
    channels: &'a [ChannelEntry],
) -> Option<&'a ChannelEntry> {
    let parts: Vec<&str> = server_name.split(':').collect();
    channels.iter().find(|c| match c.kind {
        ChannelEntryKind::Server => server_name == c.name,
        ChannelEntryKind::Plugin => {
            parts.first() == Some(&"plugin") && parts.get(1) == Some(&c.name.as_str())
        }
    })
}

// ---------------------------------------------------------------------------
// Server capabilities (simplified)
// ---------------------------------------------------------------------------

/// Simplified server capabilities — only the experimental map matters here.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ServerCapabilities {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub experimental: Option<HashMap<String, serde_json::Value>>,
}

impl ServerCapabilities {
    /// Check if the server declares the `claude/channel` capability.
    pub fn has_channel_capability(&self) -> bool {
        self.experimental
            .as_ref()
            .map(|e| e.contains_key("claude/channel"))
            .unwrap_or(false)
    }

    /// Check if the server declares the `claude/channel/permission` capability.
    pub fn has_channel_permission_capability(&self) -> bool {
        self.experimental
            .as_ref()
            .map(|e| e.contains_key("claude/channel/permission"))
            .unwrap_or(false)
    }
}

// ---------------------------------------------------------------------------
// Gate logic
// ---------------------------------------------------------------------------

/// Whether the channel permission relay feature is enabled.
/// Controlled via `COZMIO_CHANNEL_PERMISSIONS_ENABLED` env var.
pub fn is_channel_permission_relay_enabled() -> bool {
    env::var("COZMIO_CHANNEL_PERMISSIONS_ENABLED")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

/// Auth tokens for OAuth checks (simplified).
/// In production this would integrate with the actual auth provider.
pub struct AuthTokens {
    pub access_token: String,
}

/// Trait for auth/token resolution — injectable so the gate doesn't
/// hardcode a specific auth backend.
pub trait AuthProvider: Send + Sync {
    fn get_oauth_tokens(&self) -> Option<AuthTokens>;
    fn get_subscription_type(&self) -> SubscriptionType;
    fn get_channels_enabled_policy(&self) -> Option<bool>;
    fn get_allowed_channel_plugins(&self) -> Option<Vec<ChannelAllowlistEntry>>;
    fn get_allowed_channels(&self) -> Vec<ChannelEntry>;
}

/// Gate an MCP server's channel-notification path.
///
/// Gate order: capability -> runtime gate -> auth (OAuth only) ->
/// org policy -> session --channels -> allowlist.
pub fn gate_channel_server(
    server_name: &str,
    capabilities: Option<&ServerCapabilities>,
    plugin_source: Option<&str>,
    auth: &dyn AuthProvider,
) -> ChannelGateResult {
    // Channel servers declare `experimental['claude/channel']`.
    let caps = match capabilities {
        Some(c) => c,
        None => {
            return ChannelGateResult::Skip {
                kind: SkipKind::Capability,
                reason: "server did not declare claude/channel capability".into(),
            }
        }
    };
    if !caps.has_channel_capability() {
        return ChannelGateResult::Skip {
            kind: SkipKind::Capability,
            reason: "server did not declare claude/channel capability".into(),
        };
    }

    // Overall runtime gate.
    if !is_channels_enabled() {
        return ChannelGateResult::Skip {
            kind: SkipKind::Disabled,
            reason: "channels feature is not currently available".into(),
        };
    }

    // OAuth-only. API key users are blocked.
    if auth.get_oauth_tokens().is_none() {
        return ChannelGateResult::Skip {
            kind: SkipKind::Auth,
            reason: "channels requires claude.ai authentication (run /login)".into(),
        };
    }

    // Teams/Enterprise opt-in.
    let sub = auth.get_subscription_type();
    let managed = sub == SubscriptionType::Team || sub == SubscriptionType::Enterprise;
    if managed {
        let policy_enabled = auth.get_channels_enabled_policy().unwrap_or(false);
        if !policy_enabled {
            return ChannelGateResult::Skip {
                kind: SkipKind::Policy,
                reason: "channels not enabled by org policy (set channelsEnabled: true in managed settings)".into(),
            };
        }
    }

    // User-level session opt-in.
    let channels = auth.get_allowed_channels();
    let entry = match find_channel_entry(server_name, &channels) {
        Some(e) => e,
        None => {
            return ChannelGateResult::Skip {
                kind: SkipKind::Session,
                reason: format!("server {server_name} not in --channels list for this session"),
            }
        }
    };

    if entry.kind == ChannelEntryKind::Plugin {
        // Marketplace verification.
        let actual = plugin_source.and_then(|s| parse_plugin_identifier(s).1);
        if actual.as_deref() != Some(entry.marketplace.as_str()) {
            return ChannelGateResult::Skip {
                kind: SkipKind::Marketplace,
                reason: format!(
                    "you asked for plugin:{}@{} but the installed {} plugin is from {}",
                    entry.name,
                    entry.marketplace,
                    entry.name,
                    actual.as_deref().unwrap_or("an unknown source")
                ),
            };
        }

        // Approved-plugin allowlist. Dev entries bypass.
        if !entry.dev {
            let org_list = auth.get_allowed_channel_plugins();
            let (entries, source) = get_effective_channel_allowlist(sub, org_list.as_deref());
            if !entries
                .iter()
                .any(|e| e.plugin == entry.name && e.marketplace == entry.marketplace)
            {
                return ChannelGateResult::Skip {
                    kind: SkipKind::Allowlist,
                    reason: match source {
                        AllowlistSource::Org => format!(
                            "plugin {}@{} is not on your org's approved channels list \
                             (set allowedChannelPlugins in managed settings)",
                            entry.name, entry.marketplace
                        ),
                        AllowlistSource::Ledger => format!(
                            "plugin {}@{} is not on the approved channels allowlist \
                             (use --dangerously-load-development-channels for local dev)",
                            entry.name, entry.marketplace
                        ),
                    },
                };
            }
        }
    } else {
        // server-kind: allowlist schema is {marketplace, plugin} — a server
        // entry can never match. Without this, --channels server:plugin:foo:bar
        // would match a plugin's runtime name and register with no allowlist check.
        if !entry.dev {
            return ChannelGateResult::Skip {
                kind: SkipKind::Allowlist,
                reason: format!(
                    "server {} is not on the approved channels allowlist \
                     (use --dangerously-load-development-channels for local dev)",
                    entry.name
                ),
            };
        }
    }

    ChannelGateResult::Register
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_xml_attr_escapes_special_chars() {
        assert_eq!(
            escape_xml_attr("a&b<c>d\"e'f"),
            "a&amp;b&lt;c&gt;d&quot;e&apos;f"
        );
    }

    #[test]
    fn wrap_channel_message_no_meta() {
        let result = wrap_channel_message("slack", "hello", None);
        assert!(result.starts_with("<channel source=\"slack\">"));
        assert!(result.contains("hello"));
        assert!(result.ends_with("</channel>"));
    }

    #[test]
    fn wrap_channel_message_with_meta() {
        let mut meta = HashMap::new();
        meta.insert("thread_ts".into(), "1234.5678".into());
        meta.insert("injected key".into(), "ignored".into()); // unsafe key
        let result = wrap_channel_message("tg", "hi", Some(&meta));
        assert!(result.contains("thread_ts=\"1234.5678\""));
        assert!(!result.contains("injected"));
    }

    #[test]
    fn is_safe_meta_key_rejects_spaces() {
        assert!(!is_safe_meta_key("bad key"));
    }

    #[test]
    fn is_safe_meta_key_accepts_identifiers() {
        assert!(is_safe_meta_key("thread_ts"));
        assert!(is_safe_meta_key("_private"));
        assert!(is_safe_meta_key("a1"));
        assert!(!is_safe_meta_key("1a"));
        assert!(!is_safe_meta_key(""));
    }
}
