//! Pill label generation for background task indicators.

use serde::{Deserialize, Serialize};

/// Diamond symbols used in pill labels for remote agent tasks.
pub const DIAMOND_FILLED: &str = "◆";
pub const DIAMOND_OPEN: &str = "◇";

/// Background task type discriminant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskType {
    LocalBash,
    InProcessTeammate,
    LocalAgent,
    RemoteAgent,
    LocalWorkflow,
    MonitorMcp,
    Dream,
}

/// A single background task state for pill label rendering.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackgroundTaskState {
    pub task_type: TaskType,
    pub kind: Option<String>,
    pub team_name: Option<String>,
    pub is_ultraplan: bool,
    pub ultraplan_phase: Option<String>,
}

/// Produces the compact footer-pill label for a set of background tasks.
pub fn get_pill_label(tasks: &[BackgroundTaskState]) -> String {
    let n = tasks.len();
    if n == 0 {
        return String::new();
    }

    let first_type = &tasks[0].task_type;
    let all_same_type = tasks.iter().all(|t| &t.task_type == first_type);

    if all_same_type {
        match first_type {
            TaskType::LocalBash => {
                let monitors = tasks.iter().filter(|t| t.kind.as_deref() == Some("monitor")).count();
                let shells = n - monitors;
                let mut parts: Vec<String> = Vec::new();
                if shells > 0 {
                    parts.push(if shells == 1 { "1 shell".to_string() } else { format!("{} shells", shells) });
                }
                if monitors > 0 {
                    parts.push(if monitors == 1 { "1 monitor".to_string() } else { format!("{} monitors", monitors) });
                }
                parts.join(", ")
            }
            TaskType::InProcessTeammate => {
                let team_count = tasks.iter()
                    .filter_map(|t| t.team_name.clone())
                    .collect::<std::collections::HashSet<_>>()
                    .len();
                if team_count <= 1 { "1 team".to_string() } else { format!("{} teams", team_count) }
            }
            TaskType::LocalAgent => {
                if n == 1 { "1 local agent".to_string() } else { format!("{} local agents", n) }
            }
            TaskType::RemoteAgent => {
                if n == 1 && tasks[0].is_ultraplan {
                    match tasks[0].ultraplan_phase.as_deref() {
                        Some("plan_ready") => format!("{} ultraplan ready", DIAMOND_FILLED),
                        Some("needs_input") => format!("{} ultraplan needs your input", DIAMOND_OPEN),
                        _ => format!("{} ultraplan", DIAMOND_OPEN),
                    }
                } else if n == 1 {
                    format!("{} 1 cloud session", DIAMOND_OPEN)
                } else {
                    format!("{} {} cloud sessions", DIAMOND_OPEN, n)
                }
            }
            TaskType::LocalWorkflow => {
                if n == 1 { "1 background workflow".to_string() } else { format!("{} background workflows", n) }
            }
            TaskType::MonitorMcp => {
                if n == 1 { "1 monitor".to_string() } else { format!("{} monitors", n) }
            }
            TaskType::Dream => "dreaming".to_string(),
        }
    } else {
        if n == 1 { "1 background task".to_string() } else { format!("{} background tasks", n) }
    }
}

/// True when the pill should show the dimmed CTA hint.
pub fn pill_needs_cta(tasks: &[BackgroundTaskState]) -> bool {
    if tasks.len() != 1 {
        return false;
    }
    let t = &tasks[0];
    matches!(t.task_type, TaskType::RemoteAgent) && t.is_ultraplan && t.ultraplan_phase.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_single_shell() {
        let tasks = vec![BackgroundTaskState {
            task_type: TaskType::LocalBash,
            kind: Some("shell".to_string()),
            team_name: None,
            is_ultraplan: false,
            ultraplan_phase: None,
        }];
        assert_eq!(get_pill_label(&tasks), "1 shell");
    }

    #[test]
    fn test_dream() {
        let tasks = vec![BackgroundTaskState {
            task_type: TaskType::Dream,
            kind: None,
            team_name: None,
            is_ultraplan: false,
            ultraplan_phase: None,
        }];
        assert_eq!(get_pill_label(&tasks), "dreaming");
    }

    #[test]
    fn test_mixed_types() {
        let tasks = vec![
            BackgroundTaskState {
                task_type: TaskType::LocalBash,
                kind: None,
                team_name: None,
                is_ultraplan: false,
                ultraplan_phase: None,
            },
            BackgroundTaskState {
                task_type: TaskType::LocalAgent,
                kind: None,
                team_name: None,
                is_ultraplan: false,
                ultraplan_phase: None,
            },
        ];
        assert_eq!(get_pill_label(&tasks), "2 background tasks");
    }
}
