use serde::{Deserialize, Serialize};

use super::BuiltTool;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum PermissionAction {
    Allow,
    Deny,
    Ask,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum PermissionScope {
    Tool,
    Path,
    Command,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermissionRule {
    pub pattern: String,
    pub action: PermissionAction,
    pub scope: PermissionScope,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermissionRules {
    pub rules: Vec<PermissionRule>,
    pub default_action: PermissionAction,
}

impl Default for PermissionRules {
    fn default() -> Self {
        default_permission_rules()
    }
}

impl PermissionRules {
    pub fn check_tool(&self, name: &str) -> PermissionAction {
        self.check(PermissionScope::Tool, name)
    }

    pub fn check_command(&self, command: &str) -> PermissionAction {
        self.check(PermissionScope::Command, command)
    }

    pub fn check_path(&self, path: &str) -> PermissionAction {
        self.check(PermissionScope::Path, path)
    }

    fn check(&self, scope: PermissionScope, value: &str) -> PermissionAction {
        let value_lower = value.to_ascii_lowercase();
        for rule in &self.rules {
            if rule.scope == scope && value_lower.contains(&rule.pattern.to_ascii_lowercase()) {
                return rule.action.clone();
            }
        }
        self.default_action.clone()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DangerousPatternRegistry {
    patterns: Vec<String>,
}

impl Default for DangerousPatternRegistry {
    fn default() -> Self {
        default_dangerous_patterns()
    }
}

impl DangerousPatternRegistry {
    pub fn is_dangerous(&self, command: &str) -> bool {
        let normalized = command.to_ascii_lowercase();
        self.patterns
            .iter()
            .any(|pattern| normalized.contains(pattern))
    }
}

pub fn default_permission_rules() -> PermissionRules {
    PermissionRules {
        rules: vec![
            PermissionRule {
                pattern: "git push --force".to_string(),
                action: PermissionAction::Deny,
                scope: PermissionScope::Command,
            },
            PermissionRule {
                pattern: ".git/".to_string(),
                action: PermissionAction::Deny,
                scope: PermissionScope::Path,
            },
            PermissionRule {
                pattern: ".git\\".to_string(),
                action: PermissionAction::Deny,
                scope: PermissionScope::Path,
            },
        ],
        default_action: PermissionAction::Allow,
    }
}

pub fn default_dangerous_patterns() -> DangerousPatternRegistry {
    DangerousPatternRegistry {
        patterns: vec![
            "rm -rf /".to_string(),
            "format ".to_string(),
            "del /s".to_string(),
            "rd /s".to_string(),
            "git push --force".to_string(),
            "remove-item -recurse".to_string(),
        ],
    }
}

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
            _ => Self::Supervised,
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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PermissionSet {
    pub mode: PermissionMode,
    pub allow_agent: bool,
}

impl PermissionSet {
    pub fn read_only() -> Self {
        Self {
            mode: PermissionMode::ReadOnly,
            allow_agent: true,
        }
    }

    pub fn supervised() -> Self {
        Self {
            mode: PermissionMode::Supervised,
            allow_agent: true,
        }
    }

    pub fn full() -> Self {
        Self {
            mode: PermissionMode::Full,
            allow_agent: true,
        }
    }

    pub fn no_agent(mut self) -> Self {
        self.allow_agent = false;
        self
    }

    pub fn allows_tool(&self, tool: &BuiltTool) -> bool {
        match tool.capability {
            super::ToolCapability::Read => true,
            super::ToolCapability::Write => self.mode != PermissionMode::ReadOnly,
            super::ToolCapability::Agent => self.allow_agent,
        }
    }
}

impl Default for PermissionSet {
    fn default() -> Self {
        Self::supervised()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermissionBudget {
    pub mode: PermissionMode,
    pub max_tool_calls: u32,
    pub max_write_calls: u32,
    pub used_tool_calls: u32,
    pub used_write_calls: u32,
}

impl PermissionBudget {
    pub fn default_budget() -> Self {
        Self {
            mode: PermissionMode::Supervised,
            max_tool_calls: 200,
            max_write_calls: 50,
            used_tool_calls: 0,
            used_write_calls: 0,
        }
    }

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

    pub fn record_tool_call(&mut self, is_write: bool) {
        self.used_tool_calls += 1;
        if is_write {
            self.used_write_calls += 1;
        }
    }

    pub fn reset_usage(&mut self) {
        self.used_tool_calls = 0;
        self.used_write_calls = 0;
    }

    pub fn is_exhausted(&self) -> bool {
        self.used_tool_calls >= self.max_tool_calls
    }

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GateResult {
    Allowed,
    NeedsConfirmation,
    Denied(String),
}

#[derive(Debug, Clone)]
pub struct PermissionGate {
    pub set: PermissionSet,
    pub rules: PermissionRules,
    pub dangerous_patterns: DangerousPatternRegistry,
}

impl Default for PermissionGate {
    fn default() -> Self {
        Self {
            set: PermissionSet::default(),
            rules: PermissionRules::default(),
            dangerous_patterns: DangerousPatternRegistry::default(),
        }
    }
}

impl PermissionGate {
    pub fn check(&self, tool: &BuiltTool, args: &serde_json::Value) -> GateResult {
        if !self.set.allows_tool(tool) {
            return GateResult::Denied(format!(
                "tool {} is not allowed in {:?} mode",
                tool.name, self.set.mode
            ));
        }

        match self.rules.check_tool(tool.name) {
            PermissionAction::Deny => {
                return GateResult::Denied(format!("tool {} denied by permission rule", tool.name));
            }
            PermissionAction::Ask => return GateResult::NeedsConfirmation,
            PermissionAction::Allow => {}
        }

        if let Some(command) = args.get("command").and_then(|value| value.as_str()) {
            if self.dangerous_patterns.is_dangerous(command) {
                return GateResult::Denied(format!("Dangerous command denied: {}", command));
            }
            match self.rules.check_command(command) {
                PermissionAction::Deny => {
                    return GateResult::Denied(format!(
                        "Command denied by permission rule: {command}"
                    ));
                }
                PermissionAction::Ask => return GateResult::NeedsConfirmation,
                PermissionAction::Allow => {}
            }
        }

        for key in ["path", "file_path"] {
            if let Some(path) = args.get(key).and_then(|value| value.as_str()) {
                match self.rules.check_path(path) {
                    PermissionAction::Deny => {
                        return GateResult::Denied(format!(
                            "Path denied by permission rule: {path}"
                        ));
                    }
                    PermissionAction::Ask => return GateResult::NeedsConfirmation,
                    PermissionAction::Allow => {}
                }
            }
        }

        GateResult::Allowed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ToolCapability, ToolExecutionKind};

    fn built_tool(name: &'static str, capability: ToolCapability) -> BuiltTool {
        BuiltTool {
            name,
            description: "",
            spec: serde_json::json!({}),
            execution: ToolExecutionKind::Http,
            capability,
            model_visible: true,
            is_concurrency_safe: false,
            is_read_only: false,
        }
    }

    #[test]
    fn dangerous_registry_denies_force_push() {
        assert!(DangerousPatternRegistry::default().is_dangerous("git push --force origin main"));
    }

    #[test]
    fn permission_rules_deny_force_push() {
        assert_eq!(
            PermissionRules::default().check_command("git push --force origin main"),
            PermissionAction::Deny
        );
    }

    #[test]
    fn permission_gate_readonly_rejects_write_tools() {
        let gate = PermissionGate {
            set: PermissionSet::read_only(),
            ..PermissionGate::default()
        };
        let tool = built_tool("bash", ToolCapability::Write);
        assert!(matches!(
            gate.check(&tool, &serde_json::json!({"command": "echo ok"})),
            GateResult::Denied(_)
        ));
    }
}
