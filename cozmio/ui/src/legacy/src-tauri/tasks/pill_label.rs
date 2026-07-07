//! Produces the compact footer-pill label for a set of background tasks.
//! Used by both the footer pill and the turn-duration transcript line so the
//! two surfaces agree on terminology.

use std::collections::HashSet;

// ◆ filled diamond – shown when ultraplan exit-plan-mode awaits approval
const DIAMOND_FILLED: &str = "\u{25C6}";
// ◇ open diamond – shown while running or needs-input
const DIAMOND_OPEN: &str = "\u{25C7}";

/// Phase of an ultraplan remote-agent task.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UltraplanPhase {
    PlanReady,
    NeedsInput,
    Other(String),
}

/// Discriminant for background task types.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TaskType {
    LocalBash,
    InProcessTeammate,
    LocalAgent,
    RemoteAgent,
    LocalWorkflow,
    MonitorMcp,
    Dream,
}

/// State carried by a single background task for pill-label rendering.
///
/// Uses a flat struct with optional fields rather than an enum-per-variant
/// so that callers can construct instances without matching on every variant.
/// Only the fields relevant to the active `task_type` need to be populated.
#[derive(Clone, Debug)]
pub struct BackgroundTaskState {
    pub task_type: TaskType,
    // LocalBash-specific
    pub kind: Option<String>,
    // InProcessTeammate-specific
    pub team_name: Option<String>,
    // RemoteAgent-specific
    pub is_ultraplan: bool,
    pub ultraplan_phase: Option<UltraplanPhase>,
}

/// Produces the compact footer-pill label for a set of background tasks.
pub fn get_pill_label(tasks: &[BackgroundTaskState]) -> String {
    let n = tasks.len();
    if n == 0 {
        return "0 background tasks".to_owned();
    }

    let first_type = &tasks[0].task_type;
    let all_same_type = tasks.iter().all(|t| t.task_type == *first_type);

    if all_same_type {
        match first_type {
            TaskType::LocalBash => {
                let monitors = tasks
                    .iter()
                    .filter(|t| {
                        t.task_type == TaskType::LocalBash && t.kind.as_deref() == Some("monitor")
                    })
                    .count();
                let shells = n - monitors;
                let mut parts: Vec<String> = Vec::new();
                if shells > 0 {
                    parts.push(if shells == 1 {
                        "1 shell".to_owned()
                    } else {
                        format!("{shells} shells")
                    });
                }
                if monitors > 0 {
                    parts.push(if monitors == 1 {
                        "1 monitor".to_owned()
                    } else {
                        format!("{monitors} monitors")
                    });
                }
                parts.join(", ")
            }
            TaskType::InProcessTeammate => {
                let team_count = tasks
                    .iter()
                    .filter_map(|t| {
                        if t.task_type == TaskType::InProcessTeammate {
                            t.team_name.clone()
                        } else {
                            None
                        }
                    })
                    .collect::<HashSet<_>>()
                    .len();
                if team_count == 1 {
                    "1 team".to_owned()
                } else {
                    format!("{team_count} teams")
                }
            }
            TaskType::LocalAgent => {
                if n == 1 {
                    "1 local agent".to_owned()
                } else {
                    format!("{n} local agents")
                }
            }
            TaskType::RemoteAgent => {
                let first = &tasks[0];
                // Per design mockup: ◇ open diamond while running/needs-input,
                // ◆ filled once ExitPlanMode is awaiting approval.
                if n == 1
                    && first.task_type == TaskType::RemoteAgent
                    && first.is_ultraplan
                {
                    match &first.ultraplan_phase {
                        Some(UltraplanPhase::PlanReady) => {
                            format!("{DIAMOND_FILLED} ultraplan ready")
                        }
                        Some(UltraplanPhase::NeedsInput) => {
                            format!("{DIAMOND_OPEN} ultraplan needs your input")
                        }
                        _ => format!("{DIAMOND_OPEN} ultraplan"),
                    }
                } else if n == 1 {
                    format!("{DIAMOND_OPEN} 1 cloud session")
                } else {
                    format!("{DIAMOND_OPEN} {n} cloud sessions")
                }
            }
            TaskType::LocalWorkflow => {
                if n == 1 {
                    "1 background workflow".to_owned()
                } else {
                    format!("{n} background workflows")
                }
            }
            TaskType::MonitorMcp => {
                if n == 1 {
                    "1 monitor".to_owned()
                } else {
                    format!("{n} monitors")
                }
            }
            TaskType::Dream => "dreaming".to_owned(),
        }
    } else {
        if n == 1 {
            "1 background task".to_owned()
        } else {
            format!("{n} background tasks")
        }
    }
}

/// True when the pill should show the dimmed " · ↓ to view" call-to-action.
///
/// Per the state diagram: only the two attention states (needs_input,
/// plan_ready) surface the CTA; plain running shows just the diamond + label.
pub fn pill_needs_cta(tasks: &[BackgroundTaskState]) -> bool {
    if tasks.len() != 1 {
        return false;
    }
    let t = &tasks[0];
    t.task_type == TaskType::RemoteAgent
        && t.is_ultraplan
        && t.ultraplan_phase.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local_bash_shell() -> BackgroundTaskState {
        BackgroundTaskState {
            task_type: TaskType::LocalBash,
            kind: None,
            team_name: None,
            is_ultraplan: false,
            ultraplan_phase: None,
        }
    }

    fn local_bash_monitor() -> BackgroundTaskState {
        BackgroundTaskState {
            task_type: TaskType::LocalBash,
            kind: Some("monitor".to_owned()),
            team_name: None,
            is_ultraplan: false,
            ultraplan_phase: None,
        }
    }

    fn in_process_teammate(team: &str) -> BackgroundTaskState {
        BackgroundTaskState {
            task_type: TaskType::InProcessTeammate,
            kind: None,
            team_name: Some(team.to_owned()),
            is_ultraplan: false,
            ultraplan_phase: None,
        }
    }

    fn local_agent() -> BackgroundTaskState {
        BackgroundTaskState {
            task_type: TaskType::LocalAgent,
            kind: None,
            team_name: None,
            is_ultraplan: false,
            ultraplan_phase: None,
        }
    }

    fn remote_agent(is_ultraplan: bool, phase: Option<UltraplanPhase>) -> BackgroundTaskState {
        BackgroundTaskState {
            task_type: TaskType::RemoteAgent,
            kind: None,
            team_name: None,
            is_ultraplan,
            ultraplan_phase: phase,
        }
    }

    fn local_workflow() -> BackgroundTaskState {
        BackgroundTaskState {
            task_type: TaskType::LocalWorkflow,
            kind: None,
            team_name: None,
            is_ultraplan: false,
            ultraplan_phase: None,
        }
    }

    fn monitor_mcp() -> BackgroundTaskState {
        BackgroundTaskState {
            task_type: TaskType::MonitorMcp,
            kind: None,
            team_name: None,
            is_ultraplan: false,
            ultraplan_phase: None,
        }
    }

    fn dream() -> BackgroundTaskState {
        BackgroundTaskState {
            task_type: TaskType::Dream,
            kind: None,
            team_name: None,
            is_ultraplan: false,
            ultraplan_phase: None,
        }
    }

    #[test]
    fn empty_tasks() {
        assert_eq!(get_pill_label(&[]), "0 background tasks");
    }

    #[test]
    fn single_shell() {
        assert_eq!(get_pill_label(&[local_bash_shell()]), "1 shell");
    }

    #[test]
    fn multiple_shells() {
        assert_eq!(
            get_pill_label(&[local_bash_shell(), local_bash_shell()]),
            "2 shells"
        );
    }

    #[test]
    fn single_monitor() {
        assert_eq!(get_pill_label(&[local_bash_monitor()]), "1 monitor");
    }

    #[test]
    fn mixed_shells_and_monitors() {
        assert_eq!(
            get_pill_label(&[local_bash_shell(), local_bash_monitor()]),
            "1 shell, 1 monitor"
        );
    }

    #[test]
    fn single_team() {
        assert_eq!(get_pill_label(&[in_process_teammate("alpha")]), "1 team");
    }

    #[test]
    fn multiple_teams() {
        assert_eq!(
            get_pill_label(&[
                in_process_teammate("alpha"),
                in_process_teammate("beta")
            ]),
            "2 teams"
        );
    }

    #[test]
    fn same_team_counted_once() {
        assert_eq!(
            get_pill_label(&[
                in_process_teammate("alpha"),
                in_process_teammate("alpha")
            ]),
            "1 team"
        );
    }

    #[test]
    fn single_local_agent() {
        assert_eq!(get_pill_label(&[local_agent()]), "1 local agent");
    }

    #[test]
    fn multiple_local_agents() {
        assert_eq!(
            get_pill_label(&[local_agent(), local_agent()]),
            "2 local agents"
        );
    }

    #[test]
    fn remote_agent_ultraplan_plan_ready() {
        assert_eq!(
            get_pill_label(&[remote_agent(true, Some(UltraplanPhase::PlanReady))]),
            format!("{DIAMOND_FILLED} ultraplan ready")
        );
    }

    #[test]
    fn remote_agent_ultraplan_needs_input() {
        assert_eq!(
            get_pill_label(&[remote_agent(true, Some(UltraplanPhase::NeedsInput))]),
            format!("{DIAMOND_OPEN} ultraplan needs your input")
        );
    }

    #[test]
    fn remote_agent_ultraplan_other_phase() {
        assert_eq!(
            get_pill_label(&[remote_agent(true, Some(UltraplanPhase::Other("running".to_owned())))]),
            format!("{DIAMOND_OPEN} ultraplan")
        );
    }

    #[test]
    fn remote_agent_ultraplan_no_phase() {
        assert_eq!(
            get_pill_label(&[remote_agent(true, None)]),
            format!("{DIAMOND_OPEN} ultraplan")
        );
    }

    #[test]
    fn single_cloud_session() {
        assert_eq!(
            get_pill_label(&[remote_agent(false, None)]),
            format!("{DIAMOND_OPEN} 1 cloud session")
        );
    }

    #[test]
    fn multiple_cloud_sessions() {
        assert_eq!(
            get_pill_label(&[remote_agent(false, None), remote_agent(false, None)]),
            format!("{DIAMOND_OPEN} 2 cloud sessions")
        );
    }

    #[test]
    fn single_workflow() {
        assert_eq!(get_pill_label(&[local_workflow()]), "1 background workflow");
    }

    #[test]
    fn multiple_workflows() {
        assert_eq!(
            get_pill_label(&[local_workflow(), local_workflow()]),
            "2 background workflows"
        );
    }

    #[test]
    fn single_monitor_mcp() {
        assert_eq!(get_pill_label(&[monitor_mcp()]), "1 monitor");
    }

    #[test]
    fn multiple_monitor_mcp() {
        assert_eq!(
            get_pill_label(&[monitor_mcp(), monitor_mcp()]),
            "2 monitors"
        );
    }

    #[test]
    fn dream_label() {
        assert_eq!(get_pill_label(&[dream()]), "dreaming");
    }

    #[test]
    fn mixed_types_single() {
        assert_eq!(get_pill_label(&[local_agent()]), "1 local agent");
    }

    #[test]
    fn mixed_types_multiple() {
        assert_eq!(
            get_pill_label(&[local_agent(), remote_agent(false, None)]),
            "2 background tasks"
        );
    }

    // pill_needs_cta tests

    #[test]
    fn cta_ultraplan_plan_ready() {
        assert!(pill_needs_cta(&[remote_agent(
            true,
            Some(UltraplanPhase::PlanReady)
        )]));
    }

    #[test]
    fn cta_ultraplan_needs_input() {
        assert!(pill_needs_cta(&[remote_agent(
            true,
            Some(UltraplanPhase::NeedsInput)
        )]));
    }

    #[test]
    fn cta_ultraplan_no_phase() {
        assert!(!pill_needs_cta(&[remote_agent(true, None)]));
    }

    #[test]
    fn cta_non_ultraplan() {
        assert!(!pill_needs_cta(&[remote_agent(false, None)]));
    }

    #[test]
    fn cta_multiple_tasks() {
        assert!(!pill_needs_cta(&[
            remote_agent(true, Some(UltraplanPhase::PlanReady)),
            remote_agent(false, None)
        ]));
    }

    #[test]
    fn cta_non_remote_agent() {
        assert!(!pill_needs_cta(&[local_agent()]));
    }
}
