use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::State;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum AutonomyMode {
    ObserveOnly,
    ConfirmDispatch,
    AutoDispatchLowRisk,
}

impl AutonomyMode {
    pub fn from_str(s: &str) -> Self {
        match s {
            "observe_only" => Self::ObserveOnly,
            "auto_dispatch_low_risk" => Self::AutoDispatchLowRisk,
            _ => Self::ConfirmDispatch,
        }
    }
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::ObserveOnly => "observe_only",
            Self::ConfirmDispatch => "confirm_dispatch",
            Self::AutoDispatchLowRisk => "auto_dispatch_low_risk",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutonomyBudget {
    pub mode: AutonomyMode,
    pub max_minutes: u32,
    pub max_tool_calls: u32,
    pub max_retries: u32,
    pub max_child_sessions: u32,
    pub requires_verification: bool,
    pub used_minutes: u32,
    pub used_tool_calls: u32,
    pub used_retries: u32,
    pub used_child_sessions: u32,
}

impl AutonomyBudget {
    pub fn default_budget() -> Self {
        Self {
            mode: AutonomyMode::ConfirmDispatch,
            max_minutes: 30,
            max_tool_calls: 100,
            max_retries: 3,
            max_child_sessions: 5,
            requires_verification: true,
            used_minutes: 0,
            used_tool_calls: 0,
            used_retries: 0,
            used_child_sessions: 0,
        }
    }

    pub fn is_exhausted(&self) -> bool {
        self.used_minutes >= self.max_minutes
            || self.used_tool_calls >= self.max_tool_calls
            || self.used_retries >= self.max_retries
            || self.used_child_sessions >= self.max_child_sessions
    }

    pub fn exhaustion_reason(&self) -> Option<String> {
        if self.used_minutes >= self.max_minutes {
            Some(format!(
                "Time budget exhausted: {}/{} minutes",
                self.used_minutes, self.max_minutes
            ))
        } else if self.used_tool_calls >= self.max_tool_calls {
            Some(format!(
                "Tool call budget exhausted: {}/{}",
                self.used_tool_calls, self.max_tool_calls
            ))
        } else if self.used_retries >= self.max_retries {
            Some(format!(
                "Retry budget exhausted: {}/{}",
                self.used_retries, self.max_retries
            ))
        } else if self.used_child_sessions >= self.max_child_sessions {
            Some(format!(
                "Child session budget exhausted: {}/{}",
                self.used_child_sessions, self.max_child_sessions
            ))
        } else {
            None
        }
    }

    pub fn record_tool_call(&mut self) {
        self.used_tool_calls += 1;
    }

    pub fn record_minute(&mut self) {
        self.used_minutes += 1;
    }

    pub fn record_retry(&mut self) {
        self.used_retries += 1;
    }

    pub fn record_child_session(&mut self) {
        self.used_child_sessions += 1;
    }

    pub fn reset_usage(&mut self) {
        self.used_minutes = 0;
        self.used_tool_calls = 0;
        self.used_retries = 0;
        self.used_child_sessions = 0;
    }
}

pub struct AutonomyState {
    pub budget: Mutex<AutonomyBudget>,
}

impl AutonomyState {
    pub fn new() -> Self {
        Self {
            budget: Mutex::new(AutonomyBudget::default_budget()),
        }
    }
}

#[tauri::command]
pub fn get_autonomy_config(state: State<'_, AutonomyState>) -> Result<AutonomyBudget, String> {
    let budget = state.budget.lock().map_err(|e| e.to_string())?;
    Ok(budget.clone())
}

#[tauri::command]
pub fn set_autonomy_mode(
    state: State<'_, AutonomyState>,
    mode: String,
) -> Result<AutonomyBudget, String> {
    let mut budget = state.budget.lock().map_err(|e| e.to_string())?;
    budget.mode = AutonomyMode::from_str(&mode);
    Ok(budget.clone())
}

#[tauri::command]
pub fn update_autonomy_budget(
    state: State<'_, AutonomyState>,
    max_minutes: Option<u32>,
    max_tool_calls: Option<u32>,
    max_retries: Option<u32>,
    max_child_sessions: Option<u32>,
    requires_verification: Option<bool>,
) -> Result<AutonomyBudget, String> {
    let mut budget = state.budget.lock().map_err(|e| e.to_string())?;
    if let Some(v) = max_minutes {
        budget.max_minutes = v;
    }
    if let Some(v) = max_tool_calls {
        budget.max_tool_calls = v;
    }
    if let Some(v) = max_retries {
        budget.max_retries = v;
    }
    if let Some(v) = max_child_sessions {
        budget.max_child_sessions = v;
    }
    if let Some(v) = requires_verification {
        budget.requires_verification = v;
    }
    Ok(budget.clone())
}

#[tauri::command]
pub fn reset_autonomy_usage(state: State<'_, AutonomyState>) -> Result<AutonomyBudget, String> {
    let mut budget = state.budget.lock().map_err(|e| e.to_string())?;
    budget.reset_usage();
    Ok(budget.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_budget() {
        let b = AutonomyBudget::default_budget();
        assert_eq!(b.mode, AutonomyMode::ConfirmDispatch);
        assert!(!b.is_exhausted());
    }

    #[test]
    fn test_exhaustion_time() {
        let mut b = AutonomyBudget::default_budget();
        b.used_minutes = 30;
        assert!(b.is_exhausted());
        assert!(b.exhaustion_reason().unwrap().contains("Time"));
    }

    #[test]
    fn test_exhaustion_tool_calls() {
        let mut b = AutonomyBudget::default_budget();
        b.used_tool_calls = 100;
        assert!(b.is_exhausted());
    }

    #[test]
    fn test_mode_from_str() {
        assert_eq!(
            AutonomyMode::from_str("observe_only"),
            AutonomyMode::ObserveOnly
        );
        assert_eq!(
            AutonomyMode::from_str("unknown"),
            AutonomyMode::ConfirmDispatch
        );
    }

    #[test]
    fn test_record_and_reset() {
        let mut b = AutonomyBudget::default_budget();
        b.record_tool_call();
        b.record_tool_call();
        assert_eq!(b.used_tool_calls, 2);
        b.reset_usage();
        assert_eq!(b.used_tool_calls, 0);
    }
}
