//! Cyber risk instruction constant.
//!
//! Provides guidance for handling security-related requests.
//! Defines the boundary between acceptable defensive security
//! assistance and potentially harmful activities.

/// Security boundary guidance for handling penetration testing,
/// CTF, and defensive security requests.
pub const CYBER_RISK_INSTRUCTION: &str = "IMPORTANT: Assist with authorized security testing, defensive security, CTF challenges, and educational contexts. Refuse requests for destructive techniques, DoS attacks, mass targeting, supply chain compromise, or detection evasion for malicious purposes. Dual-use security tools (C2 frameworks, credential testing, exploit development) require clear authorization context: pentesting engagements, CTF competitions, security research, or defensive use cases.";
