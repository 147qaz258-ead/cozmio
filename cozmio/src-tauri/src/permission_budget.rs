//! Permission budget — mechanical gate before tool execution.
//!
//! Derived from the archived `autonomy.rs`, but renamed to remove
//! "autonomy" semantics. This module only controls whether a tool
//! call is allowed to execute based on a mechanical permission mode
//! and usage counters. It does NOT decide whether the agent should
//! proactively act or make any semantic judgment.

use serde::{Deserialize, Serialize};

/// The permission mode controls what actions are allowed.
///
/// - `ReadOnly`: Only read operations (grep, read, glob) are allowed.
/// - `Supervised`: Write operations require user confirmation.
/// - `Full`: All operations are allowed without confirmation.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum PermissionMode {
    ReadOnly,
    Supervised,
    Full,
}

impl PermissionMode {
    pub fn from_str(s: &str) -> Self {
        match s {
            "readonly" | "read_only" => Self::ReadOnly,
            "full" => Self::Full,
            _ => Self::Supervised, // default safe mode
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::ReadOnly => "readonly",
            Self::Supervised => "supervised",
            Self::Full => "full",
        }
    }
}

/// Mechanical usage counters for the permission budget.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermissionBudget {
    pub mode: PermissionMode,
    pub max_tool_calls: u32,
    pub max_write_calls: u32,
    pub used_tool_calls: u32,
    pub used_write_calls: u32,
}

impl PermissionBudget {
    /// Create a default budget in supervised mode.
    pub fn default_budget() -> Self {
        Self {
            mode: PermissionMode::Supervised,
            max_tool_calls: 200,
            max_write_calls: 50,
            used_tool_calls: 0,
            used_write_calls: 0,
        }
    }

    /// Gate a tool call. Returns `Ok(())` if the call is permitted,
    /// or `Err(reason)` if it should be blocked.
    ///
    /// - In `ReadOnly` mode, any write tool is rejected.
    /// - In `Supervised` mode, write tools require confirmation (signaled
    ///   by `needs_confirmation` return).
    /// - Budget exhaustion blocks all calls.
    pub fn gate_tool_call(&self, is_write: bool) -> GateResult {
        if self.used_tool_calls >= self.max_tool_calls {
            return GateResult::Denied(format!(
                "tool call budget exhausted: {}/{}",
                self.used_tool_calls, self.max_tool_calls
            ));
        }

        if is_write {
            if self.used_write_calls >= self.max_write_calls {
                return GateResult::Denied(format!(
                    "write call budget exhausted: {}/{}",
                    self.used_write_calls, self.max_write_calls
                ));
            }

            match self.mode {
                PermissionMode::ReadOnly => {
                    GateResult::Denied("write operations not allowed in readonly mode".to_string())
                }
                PermissionMode::Supervised => GateResult::NeedsConfirmation,
                PermissionMode::Full => GateResult::Allowed,
            }
        } else {
            GateResult::Allowed
        }
    }

    /// Record that a tool call was executed.
    pub fn record_tool_call(&mut self, is_write: bool) {
        self.used_tool_calls += 1;
        if is_write {
            self.used_write_calls += 1;
        }
    }

    /// Reset all usage counters.
    pub fn reset_usage(&mut self) {
        self.used_tool_calls = 0;
        self.used_write_calls = 0;
    }

    /// Whether the budget is exhausted.
    pub fn is_exhausted(&self) -> bool {
        self.used_tool_calls >= self.max_tool_calls
    }

    /// Human-readable exhaustion reason, if any.
    pub fn exhaustion_reason(&self) -> Option<String> {
        if self.used_tool_calls >= self.max_tool_calls {
            Some(format!(
                "Tool call budget exhausted: {}/{}",
                self.used_tool_calls, self.max_tool_calls
            ))
        } else if self.used_write_calls >= self.max_write_calls {
            Some(format!(
                "Write call budget exhausted: {}/{}",
                self.used_write_calls, self.max_write_calls
            ))
        } else {
            None
        }
    }
}

/// The result of a permission gate check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GateResult {
    /// The call is allowed to proceed.
    Allowed,
    /// The call requires user confirmation before proceeding.
    NeedsConfirmation,
    /// The call is denied with the given reason.
    Denied(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_budget_is_supervised() {
        let b = PermissionBudget::default_budget();
        assert_eq!(b.mode, PermissionMode::Supervised);
        assert!(!b.is_exhausted());
    }

    #[test]
    fn readonly_blocks_writes() {
        let mut b = PermissionBudget::default_budget();
        b.mode = PermissionMode::ReadOnly;
        assert_eq!(b.gate_tool_call(false), GateResult::Allowed);
        assert!(matches!(b.gate_tool_call(true), GateResult::Denied(_)));
    }

    #[test]
    fn supervised_requires_confirmation_for_writes() {
        let b = PermissionBudget::default_budget();
        assert_eq!(b.gate_tool_call(false), GateResult::Allowed);
        assert_eq!(b.gate_tool_call(true), GateResult::NeedsConfirmation);
    }

    #[test]
    fn full_allows_writes() {
        let mut b = PermissionBudget::default_budget();
        b.mode = PermissionMode::Full;
        assert_eq!(b.gate_tool_call(true), GateResult::Allowed);
    }

    #[test]
    fn budget_exhaustion_blocks_all() {
        let mut b = PermissionBudget::default_budget();
        b.used_tool_calls = b.max_tool_calls;
        assert!(matches!(b.gate_tool_call(false), GateResult::Denied(_)));
    }

    #[test]
    fn write_budget_exhaustion() {
        let mut b = PermissionBudget::default_budget();
        b.mode = PermissionMode::Full;
        b.used_write_calls = b.max_write_calls;
        assert!(matches!(b.gate_tool_call(true), GateResult::Denied(_)));
        // Read calls still work
        assert_eq!(b.gate_tool_call(false), GateResult::Allowed);
    }

    #[test]
    fn record_and_reset() {
        let mut b = PermissionBudget::default_budget();
        b.record_tool_call(false);
        b.record_tool_call(true);
        assert_eq!(b.used_tool_calls, 2);
        assert_eq!(b.used_write_calls, 1);
        b.reset_usage();
        assert_eq!(b.used_tool_calls, 0);
        assert_eq!(b.used_write_calls, 0);
    }

    #[test]
    fn mode_from_str() {
        assert_eq!(PermissionMode::from_str("readonly"), PermissionMode::ReadOnly);
        assert_eq!(PermissionMode::from_str("read_only"), PermissionMode::ReadOnly);
        assert_eq!(PermissionMode::from_str("full"), PermissionMode::Full);
        assert_eq!(PermissionMode::from_str("supervised"), PermissionMode::Supervised);
        assert_eq!(PermissionMode::from_str("unknown"), PermissionMode::Supervised);
    }

    #[test]
    fn exhaustion_reason() {
        let mut b = PermissionBudget::default_budget();
        assert!(b.exhaustion_reason().is_none());
        b.used_tool_calls = b.max_tool_calls;
        assert!(b.exhaustion_reason().unwrap().contains("Tool call"));
    }
}
