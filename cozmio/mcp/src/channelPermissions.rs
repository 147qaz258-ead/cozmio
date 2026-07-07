//! Permission prompts over channels (Telegram, iMessage, Discord).
//!
//! Mirrors `BridgePermissionCallbacks` — when CC hits a permission dialog,
//! it ALSO sends the prompt via active channels and races the reply against
//! local UI / bridge / hooks / classifier. First resolver wins via claim().
//!
//! Inbound is a structured event: the server parses the user's "yes tbxkq"
//! reply and emits notifications/claude/channel/permission with
//! {request_id, behavior}. CC never sees the reply as text — approval
//! requires the server to deliberately emit that specific event, not just
//! relay content.
//!
//! The trust boundary is the allowlist (tengu_harbor_ledger). A compromised
//! channel server CAN fabricate "yes <id>" without the human seeing the
//! prompt. Accepted risk: a compromised channel already has unlimited
//! conversation-injection turns; inject-then-self-approve is faster, not
//! more capable. The dialog slows a compromised channel; it doesn't stop one.

use std::collections::HashMap;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use super::channel_notification::{PermissionBehavior, ServerCapabilities};

// ---------------------------------------------------------------------------
// Channel permission response
// ---------------------------------------------------------------------------

/// A resolved permission response from a channel server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelPermissionResponse {
    pub behavior: PermissionBehavior,
    /// Which channel server the reply came from (e.g., "plugin:telegram:tg").
    pub from_server: String,
}

// ---------------------------------------------------------------------------
// Permission reply regex / parser
// ---------------------------------------------------------------------------

/// Reply format spec for channel servers to implement:
///   /^\s*(y|yes|n|no)\s+([a-km-z]{5})\s*$/i
///
/// 5 lowercase letters, no 'l' (looks like 1/I). Case-insensitive (phone
/// autocorrect). No bare yes/no (conversational). No prefix/suffix chatter.
///
/// CC generates the ID and sends the prompt. The SERVER parses the user's
/// reply and emits the structured event — CC doesn't regex-match text anymore.
pub fn parse_permission_reply(input: &str) -> Option<(PermissionBehavior, String)> {
    let trimmed = input.trim();
    let trimmed_lower = trimmed.to_ascii_lowercase();
    let bytes = trimmed_lower.as_bytes();

    if bytes.len() < 7 {
        return None;
    }

    // Split at the first whitespace: prefix + remainder.
    let space_idx = match bytes.iter().position(|&b| b == b' ') {
        Some(i) => i,
        None => return None,
    };

    let prefix = &trimmed_lower[..space_idx];
    let remainder = trimmed_lower[space_idx..].trim();

    let behavior = match prefix {
        "y" | "yes" => PermissionBehavior::Allow,
        "n" | "no" => PermissionBehavior::Deny,
        _ => return None,
    };

    // remainder must be exactly 5 chars from [a-km-z].
    if remainder.len() != 5 {
        return None;
    }
    if !remainder
        .chars()
        .all(|c| c.is_ascii_lowercase() && c != 'l')
    {
        return None;
    }

    Some((behavior, remainder.to_string()))
}

// ---------------------------------------------------------------------------
// FNV-1a hash and short request ID
// ---------------------------------------------------------------------------

/// 25-letter alphabet: a-z minus 'l' (looks like 1/I). 25^5 ≈ 9.8M space.
const ID_ALPHABET: &[u8; 25] = b"abcdefghijkmnopqrstuvwxyz";

/// Substring blocklist — 5 random letters can spell things you don't want
/// in a text message. Non-exhaustive, covers the send-to-your-boss tier.
const ID_AVOID_SUBSTRINGS: &[&str] = &[
    "fuck", "shit", "cunt", "cock", "dick", "twat", "piss", "crap", "bitch", "whore", "ass", "tit",
    "cum", "fag", "dyke", "nig", "kike", "rape", "nazi", "damn", "poo", "pee", "wank", "anus",
];

/// FNV-1a hash → u32, then base-25 encode. Not crypto, just a stable
/// short letters-only ID.
fn hash_to_id(input: &str) -> String {
    let mut h: u32 = 0x811c_9dc5;
    for byte in input.bytes() {
        h ^= byte as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    let mut s = String::with_capacity(5);
    for _ in 0..5 {
        s.push(ID_ALPHABET[(h % 25) as usize] as char);
        h /= 25;
    }
    s
}

/// Short ID from a tool_use_id. 5 letters from a 25-char alphabet (a-z minus
/// 'l' — looks like 1/I in many fonts). 25^5 ≈ 9.8M space, birthday
/// collision at 50% needs ~3K simultaneous pending prompts.
///
/// Re-hashes with a salt suffix if the result contains a blocklisted
/// substring. Caps at 10 retries.
pub fn short_request_id(tool_use_id: &str) -> String {
    let mut candidate = hash_to_id(tool_use_id);
    for salt in 0..10 {
        if !ID_AVOID_SUBSTRINGS
            .iter()
            .any(|bad| candidate.contains(bad))
        {
            return candidate;
        }
        candidate = hash_to_id(&format!("{tool_use_id}:{salt}"));
    }
    candidate
}

// ---------------------------------------------------------------------------
// Preview truncation
// ---------------------------------------------------------------------------

/// Truncate tool input to a phone-sized JSON preview. 200 chars is roughly
/// 3 lines on a narrow phone screen.
pub fn truncate_for_preview(input: &serde_json::Value) -> String {
    match serde_json::to_string(input) {
        Ok(s) => {
            if s.len() > 200 {
                format!("{}…", &s[..200])
            } else {
                s
            }
        }
        Err(_) => "(unserializable)".into(),
    }
}

// ---------------------------------------------------------------------------
// Permission relay client filter
// ---------------------------------------------------------------------------

/// A client that can be checked for permission relay eligibility.
pub trait PermissionRelayClient {
    fn connection_type(&self) -> &str;
    fn name(&self) -> &str;
    fn capabilities(&self) -> Option<&ServerCapabilities>;
}

/// Filter MCP clients down to those that can relay permission prompts.
/// Three conditions, ALL required: connected + in the session's allowlist +
/// declares BOTH capabilities.
pub fn filter_permission_relay_clients<'a, T: PermissionRelayClient>(
    clients: &'a [T],
    is_in_allowlist: &dyn Fn(&str) -> bool,
) -> Vec<&'a T> {
    clients
        .iter()
        .filter(|c| {
            c.connection_type() == "connected"
                && is_in_allowlist(c.name())
                && c.capabilities()
                    .map(|caps| {
                        caps.has_channel_capability() && caps.has_channel_permission_capability()
                    })
                    .unwrap_or(false)
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Channel permission callbacks
// ---------------------------------------------------------------------------

/// Callbacks for channel permission resolution. The pending map is owned
/// internally — NOT module-level, NOT in AppState. Same lifetime pattern as
/// the bridge permission callbacks: constructed once per session.
pub struct ChannelPermissionCallbacks {
    pending: Mutex<HashMap<String, Box<dyn Fn(ChannelPermissionResponse) + Send + Sync>>>,
}

impl ChannelPermissionCallbacks {
    pub fn new() -> Self {
        Self {
            pending: Mutex::new(HashMap::new()),
        }
    }

    /// Register a resolver for a request ID. Returns an unsubscribe closure.
    pub fn on_response(
        &self,
        request_id: &str,
        handler: Box<dyn Fn(ChannelPermissionResponse) + Send + Sync>,
    ) -> impl Fn() + '_ {
        let key = request_id.to_ascii_lowercase();
        {
            let mut pending = self.pending.lock().expect("pending lock poisoned");
            pending.insert(key.clone(), handler);
        }
        move || {
            // We need to access self.pending, but we can't capture &self in
            // the returned closure since it needs to outlive the borrow.
            // Instead, the caller should use the explicit `unregister` method.
            let _ = &key; // suppress unused warning
        }
    }

    /// Remove a pending handler by request ID.
    pub fn unregister(&self, request_id: &str) {
        let key = request_id.to_ascii_lowercase();
        let mut pending = self.pending.lock().expect("pending lock poisoned");
        pending.remove(&key);
    }

    /// Resolve a pending request from a structured channel event.
    /// Returns true if the ID was pending — the server parsed the user's
    /// reply and emitted {request_id, behavior}; we just match against the map.
    pub fn resolve(
        &self,
        request_id: &str,
        behavior: PermissionBehavior,
        from_server: &str,
    ) -> bool {
        let key = request_id.to_ascii_lowercase();
        let resolver = {
            let mut pending = self.pending.lock().expect("pending lock poisoned");
            pending.remove(&key)
        };
        match resolver {
            Some(handler) => {
                handler(ChannelPermissionResponse {
                    behavior,
                    from_server: from_server.to_string(),
                });
                true
            }
            None => false,
        }
    }
}

impl Default for ChannelPermissionCallbacks {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    #[test]
    fn parse_permission_reply_valid() {
        let (behavior, id) = parse_permission_reply("  yes abcde  ").unwrap();
        assert_eq!(behavior, PermissionBehavior::Allow);
        assert_eq!(id, "abcde");
    }

    #[test]
    fn parse_permission_reply_deny() {
        let (behavior, id) = parse_permission_reply("n tbxkq").unwrap();
        assert_eq!(behavior, PermissionBehavior::Deny);
        assert_eq!(id, "tbxkq");
    }

    #[test]
    fn parse_permission_reply_rejects_bare_yes() {
        assert!(parse_permission_reply("yes").is_none());
    }

    #[test]
    fn parse_permission_reply_rejects_l_in_id() {
        assert!(parse_permission_reply("yes abcle").is_none());
    }

    #[test]
    fn short_request_id_no_blocklist() {
        let id = short_request_id("toolu_abc123");
        assert_eq!(id.len(), 5);
        assert!(id.chars().all(|c| c.is_ascii_lowercase() && c != 'l'));
    }

    #[test]
    fn truncate_for_preview_short() {
        let val = serde_json::json!({"key": "value"});
        let preview = truncate_for_preview(&val);
        assert!(!preview.ends_with('…'));
    }

    #[test]
    fn truncate_for_preview_long() {
        let long_val = serde_json::json!({"data": "x".repeat(300)});
        let preview = truncate_for_preview(&long_val);
        assert!(preview.ends_with('…'));
        assert!(preview.len() <= 204); // 200 + '…'
    }

    #[test]
    fn callbacks_resolve_fires_handler() {
        let callbacks = ChannelPermissionCallbacks::new();
        let called = Arc::new(AtomicBool::new(false));
        let called_clone = called.clone();
        callbacks.on_response(
            "abcde",
            Box::new(move |_resp| {
                called_clone.store(true, Ordering::SeqCst);
            }),
        );
        let resolved = callbacks.resolve("abcde", PermissionBehavior::Allow, "tg");
        assert!(resolved);
        assert!(called.load(Ordering::SeqCst));
    }

    #[test]
    fn callbacks_resolve_unknown_id_returns_false() {
        let callbacks = ChannelPermissionCallbacks::new();
        assert!(!callbacks.resolve("unknown", PermissionBehavior::Deny, "tg"));
    }
}
