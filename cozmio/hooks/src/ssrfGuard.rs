//! SSRF guard for HTTP hooks.
//!
//! Blocks private, link-local, and other non-routable address ranges to prevent
//! project-configured HTTP hooks from reaching cloud metadata endpoints
//! (169.254.169.254) or internal infrastructure.
//!
//! Loopback (127.0.0.0/8, ::1) is intentionally ALLOWED -- local dev policy
//! servers are a primary HTTP hook use case.
//!
//! When a global proxy or the sandbox network proxy is in use, the guard is
//! effectively bypassed for the target host because the proxy performs DNS
//! resolution. The sandbox proxy enforces its own domain allowlist.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use thiserror::Error;

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

/// Error returned when a hostname resolves to a blocked address.
#[derive(Debug, Error)]
#[error(
    "HTTP hook blocked: {hostname} resolves to {address} \
     (private/link-local address). Loopback (127.0.0.1, ::1) is allowed for local dev."
)]
pub struct SsrfBlockedError {
    pub hostname: String,
    pub address: String,
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Returns `true` if the address is in a range that HTTP hooks should not reach.
///
/// Blocked IPv4:
///   0.0.0.0/8        "this" network
///   10.0.0.0/8       private
///   100.64.0.0/10    shared address space / CGNAT
///   169.254.0.0/16   link-local (cloud metadata)
///   172.16.0.0/12    private
///   192.168.0.0/16   private
///
/// Blocked IPv6:
///   ::               unspecified
///   fc00::/7         unique local
///   fe80::/10        link-local
///   ::ffff:<v4>      mapped IPv4 in a blocked range
///
/// Allowed (returns false):
///   127.0.0.0/8      loopback (local dev hooks)
///   ::1              loopback
///   everything else
pub fn is_blocked_address(address: &str) -> bool {
    match address.parse::<IpAddr>() {
        Ok(IpAddr::V4(v4)) => is_blocked_v4(&v4),
        Ok(IpAddr::V6(v6)) => is_blocked_v6(&v6),
        Err(_) => false,
    }
}

/// Validate a hostname's resolved IP addresses against the block list.
///
/// Returns `Ok(first_valid_ip)` if all addresses are allowed, or
/// `Err(SsrfBlockedError)` if any address is blocked.
pub fn validate_resolved_address(
    hostname: &str,
    addresses: &[IpAddr],
) -> Result<IpAddr, SsrfBlockedError> {
    for addr in addresses {
        if is_blocked_address(&addr.to_string()) {
            return Err(SsrfBlockedError {
                hostname: hostname.to_owned(),
                address: addr.to_string(),
            });
        }
    }
    addresses.first().cloned().ok_or_else(|| SsrfBlockedError {
        hostname: hostname.to_owned(),
        address: String::new(),
    })
}

// ---------------------------------------------------------------------------
// IPv4 check
// ---------------------------------------------------------------------------

fn is_blocked_v4(addr: &Ipv4Addr) -> bool {
    let octets = addr.octets();
    let [a, b, ..] = octets;

    // Loopback explicitly allowed
    if a == 127 {
        return false;
    }
    // 0.0.0.0/8
    if a == 0 {
        return true;
    }
    // 10.0.0.0/8
    if a == 10 {
        return true;
    }
    // 169.254.0.0/16 -- link-local, cloud metadata
    if a == 169 && b == 254 {
        return true;
    }
    // 172.16.0.0/12
    if a == 172 && b >= 16 && b <= 31 {
        return true;
    }
    // 100.64.0.0/10 -- shared address space (RFC 6598, CGNAT)
    if a == 100 && b >= 64 && b <= 127 {
        return true;
    }
    // 192.168.0.0/16
    if a == 192 && b == 168 {
        return true;
    }

    false
}

// ---------------------------------------------------------------------------
// IPv6 check
// ---------------------------------------------------------------------------

fn is_blocked_v6(addr: &Ipv6Addr) -> bool {
    // ::1 loopback explicitly allowed
    if addr.is_loopback() {
        return false;
    }

    // :: unspecified
    if addr.is_unspecified() {
        return true;
    }

    // IPv4-mapped IPv6 (::ffff:a.b.c.d) -- delegate to v4 check
    let segments = addr.segments();
    if segments[0] == 0
        && segments[1] == 0
        && segments[2] == 0
        && segments[3] == 0
        && segments[4] == 0
        && segments[5] == 0xffff
    {
        // Reconstruct the IPv4 address from the last 32 bits
        let a = (segments[6] >> 8) as u8;
        let b = (segments[6] & 0xff) as u8;
        let c = (segments[7] >> 8) as u8;
        let d = (segments[7] & 0xff) as u8;
        let mapped = Ipv4Addr::new(a, b, c, d);
        return is_blocked_v4(&mapped);
    }

    let segments = addr.segments();

    // fc00::/7 -- unique local addresses (fc00:: through fdff::)
    let first = segments[0];
    if (first & 0xfe00) == 0xfc00 {
        return true;
    }

    // fe80::/10 -- link-local
    if (first & 0xffc0) == 0xfe80 {
        return true;
    }

    false
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{Ipv4Addr, Ipv6Addr};

    #[test]
    fn loopback_v4_allowed() {
        assert!(!is_blocked_v4(&Ipv4Addr::new(127, 0, 0, 1)));
        assert!(!is_blocked_v4(&Ipv4Addr::new(127, 255, 255, 255)));
    }

    #[test]
    fn loopback_v6_allowed() {
        assert!(!is_blocked_v6(&Ipv6Addr::LOCALHOST));
    }

    #[test]
    fn private_v4_blocked() {
        assert!(is_blocked_v4(&Ipv4Addr::new(10, 0, 0, 1)));
        assert!(is_blocked_v4(&Ipv4Addr::new(172, 16, 0, 1)));
        assert!(is_blocked_v4(&Ipv4Addr::new(192, 168, 1, 1)));
    }

    #[test]
    fn link_local_blocked() {
        assert!(is_blocked_v4(&Ipv4Addr::new(169, 254, 169, 254)));
    }

    #[test]
    fn cg_nat_blocked() {
        assert!(is_blocked_v4(&Ipv4Addr::new(100, 100, 100, 200)));
        assert!(is_blocked_v4(&Ipv4Addr::new(100, 64, 0, 1)));
        assert!(!is_blocked_v4(&Ipv4Addr::new(100, 63, 255, 255)));
    }

    #[test]
    fn this_network_blocked() {
        assert!(is_blocked_v4(&Ipv4Addr::new(0, 0, 0, 0)));
    }

    #[test]
    fn unspecified_v6_blocked() {
        assert!(is_blocked_v6(&Ipv6Addr::UNSPECIFIED));
    }

    #[test]
    fn unique_local_v6_blocked() {
        assert!(is_blocked_v6(&"fc00::1".parse::<Ipv6Addr>().unwrap()));
        assert!(is_blocked_v6(&"fd00::1".parse::<Ipv6Addr>().unwrap()));
    }

    #[test]
    fn link_local_v6_blocked() {
        assert!(is_blocked_v6(&"fe80::1".parse::<Ipv6Addr>().unwrap()));
    }

    #[test]
    fn ipv4_mapped_v6_blocked_when_private() {
        let mapped: Ipv6Addr = "::ffff:10.0.0.1".parse().unwrap();
        assert!(is_blocked_v6(&mapped));
    }

    #[test]
    fn ipv4_mapped_v6_allowed_when_loopback() {
        let mapped: Ipv6Addr = "::ffff:127.0.0.1".parse().unwrap();
        assert!(!is_blocked_v6(&mapped));
    }

    #[test]
    fn public_addresses_allowed() {
        assert!(!is_blocked_v4(&Ipv4Addr::new(8, 8, 8, 8)));
        assert!(!is_blocked_v4(&Ipv4Addr::new(1, 1, 1, 1)));
    }

    #[test]
    fn is_blocked_address_string_parsing() {
        assert!(is_blocked_address("10.0.0.1"));
        assert!(!is_blocked_address("8.8.8.8"));
        assert!(!is_blocked_address("not-an-ip"));
    }

    #[test]
    fn validate_resolved_empty_returns_error() {
        let result = validate_resolved_address("example.com", &[]);
        assert!(result.is_err());
    }
}
