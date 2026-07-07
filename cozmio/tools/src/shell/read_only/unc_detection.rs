//! UNC path detection for credential leak prevention.
//!
//! Detects UNC paths that could trigger network requests (NTLM/Kerberos
//! credential leakage, WebDAV attacks). Only active on Windows.

use regex::Regex;
use std::sync::LazyLock;

// Pre-compiled regex patterns for UNC path detection

static BACKSLASH_UNC: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\\\\[^\s\\/]+(?:@(?:\d+|ssl))?(?:[\\/]|$|\s)").unwrap());

static FORWARD_SLASH_UNC: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)//[^\s\\/]+(?:@(?:\d+|ssl))?(?:[\\/]|$|\s)").unwrap());

static MIXED_SLASH_UNC: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"/\\{2,}[^\s\\/]").unwrap());

static REVERSE_MIXED_SLASH_UNC: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\\{2,}/[^\s\\/]").unwrap());

static WEBDAV_SSL_PORT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)@SSL@\d+").unwrap());

static WEBDAV_SSL_ALT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)@\d+@SSL").unwrap());

static DAV_WWW_ROOT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)DavWWWRoot").unwrap());

static IPV4_UNC_BACKSLASH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\\\\(\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3})[\\/]").unwrap());

static IPV4_UNC_FORWARDSLASH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^//(\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3})[\\/]").unwrap());

static IPV6_UNC_BACKSLASH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\\(\[[\da-fA-F:]+\])[\\/]").unwrap());

static IPV6_UNC_FORWARDSLASH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^//(\[[\da-fA-F:]+\])[\\/]").unwrap());

fn contains_forward_slash_unc_path(path_or_command: &str) -> bool {
    FORWARD_SLASH_UNC.find_iter(path_or_command).any(|match_| {
        let start = match_.start();
        start == 0 || path_or_command.as_bytes().get(start - 1) != Some(&b':')
    })
}

/// Check if a path or command contains a UNC path that could trigger network
/// requests (NTLM/Kerberos credential leakage, WebDAV attacks).
///
/// This function detects:
/// - Basic UNC paths: `\\server\share`, `\\foo.com\file`
/// - WebDAV patterns: `\\server@SSL@8443\`, `\\server@8443@SSL\`, `\\server\DavWWWRoot\`
/// - IP-based UNC: `\\192.168.1.1\share`, `\\[2001:db8::1]\share`
/// - Forward-slash variants: `//server/share`
///
/// Only active on Windows platform.
pub fn contains_vulnerable_unc_path(path_or_command: &str) -> bool {
    // Only check on Windows platform
    if !cfg!(target_os = "windows") {
        return false;
    }

    // 1. Check for general UNC paths with backslashes
    if BACKSLASH_UNC.is_match(path_or_command) {
        return true;
    }

    // 2. Check for forward-slash UNC paths
    if contains_forward_slash_unc_path(path_or_command) {
        return true;
    }

    // 3. Check for mixed-separator UNC paths (forward slash + backslashes)
    if MIXED_SLASH_UNC.is_match(path_or_command) {
        return true;
    }

    // 4. Check for mixed-separator UNC paths (backslashes + forward slash)
    if REVERSE_MIXED_SLASH_UNC.is_match(path_or_command) {
        return true;
    }

    // 5. Check for WebDAV SSL/port patterns
    if WEBDAV_SSL_PORT.is_match(path_or_command) || WEBDAV_SSL_ALT.is_match(path_or_command) {
        return true;
    }

    // 6. Check for DavWWWRoot marker
    if DAV_WWW_ROOT.is_match(path_or_command) {
        return true;
    }

    // 7. Check for UNC paths with IPv4 addresses
    if IPV4_UNC_BACKSLASH.is_match(path_or_command)
        || IPV4_UNC_FORWARDSLASH.is_match(path_or_command)
    {
        return true;
    }

    // 8. Check for UNC paths with bracketed IPv6 addresses
    if IPV6_UNC_BACKSLASH.is_match(path_or_command)
        || IPV6_UNC_FORWARDSLASH.is_match(path_or_command)
    {
        return true;
    }

    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_unc_path() {
        // Only meaningful on Windows, but the function returns false on non-Windows
        if !cfg!(target_os = "windows") {
            assert!(!contains_vulnerable_unc_path(r"\\server\share"));
        }
    }

    #[test]
    fn no_unc_in_normal_path() {
        if !cfg!(target_os = "windows") {
            assert!(!contains_vulnerable_unc_path("/home/user/file.txt"));
        }
    }

    #[test]
    fn forward_slash_unc_regex_compiles_without_lookaround() {
        assert!(!contains_forward_slash_unc_path("https://example.com/path"));
        assert!(!contains_forward_slash_unc_path("http://example.com"));
        assert!(contains_forward_slash_unc_path("//server/share"));
        assert!(contains_forward_slash_unc_path("cmd //server/share"));
    }
}
