//! Team profile config and runtime types for agent teams.
//!
//! Teams are capability groups, not autonomous routers.
//! Each member must have a route, tool set, context surfaces,
//! and a latest run or never-run state before the team can run.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// A team profile stored in cozmio.json under agents.teams.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TeamProfile {
    pub team_id: String,
    pub display_name: String,
    pub members: Vec<TeamMemberRef>,
    pub start_mode: TeamStartMode,
    #[serde(default)]
    pub event_stream: Option<String>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TeamMemberRef {
    pub agent_key: String,
    pub route: String,
    #[serde(default)]
    pub tool_set: Option<String>,
    #[serde(default)]
    pub context_surfaces: Vec<String>,
    #[serde(default)]
    pub max_tool_steps: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum TeamStartMode {
    Manual,
    Review,
}

impl Default for TeamStartMode {
    fn default() -> Self {
        Self::Manual
    }
}

/// Runtime state of a team member during or after a team run.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TeamMemberState {
    pub agent_key: String,
    pub status: TeamMemberStatus,
    pub run_id: Option<String>,
    pub steps_used: Option<u32>,
    pub error: Option<String>,
    pub artifact_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum TeamMemberStatus {
    Pending,
    Running,
    Completed,
    Failed,
    Skipped,
}

/// A team run result.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TeamRunResult {
    pub team_id: String,
    pub run_id: String,
    pub member_states: Vec<TeamMemberState>,
    pub success: bool,
    pub error: Option<String>,
}

/// Diagnostic info for a team profile (what's missing before it can run).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TeamDiagnostic {
    pub team_id: String,
    pub can_run: bool,
    pub missing_routes: Vec<String>,
    pub missing_tool_sets: Vec<String>,
    pub missing_context_surfaces: Vec<String>,
    pub never_run_members: Vec<String>,
}

// ── Local config types (mirrored from src-tauri config) ──────────

/// Model route configuration (mirrored from src-tauri config module).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ModelRouteConfig {
    pub provider: String,
    pub model: String,
    pub timeout_secs: u64,
}

/// Agent routes configuration (mirrored from src-tauri config module).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct AgentRoutesConfig {
    #[serde(default)]
    pub routes: HashMap<String, String>,
    #[serde(default)]
    pub default_route: Option<String>,
    #[serde(default)]
    pub teams: HashMap<String, serde_json::Value>,
}

/// Compute diagnostics for a team profile against the given model routes
/// and agent routes. Returns a [`TeamDiagnostic`] describing what is missing.
pub fn diagnose_team(
    profile: &TeamProfile,
    model_routes: &HashMap<String, ModelRouteConfig>,
    agent_routes: &AgentRoutesConfig,
) -> TeamDiagnostic {
    let mut missing_routes: Vec<String> = Vec::new();
    let mut missing_tool_sets: Vec<String> = Vec::new();
    let mut missing_context_surfaces: Vec<String> = Vec::new();
    let mut never_run_members: Vec<String> = Vec::new();

    for member in &profile.members {
        let route_resolved = model_routes.contains_key(&member.route)
            || agent_routes
                .routes
                .get(&member.agent_key)
                .map(|r| model_routes.contains_key(r))
                .unwrap_or(false);

        if !route_resolved {
            missing_routes.push(format!("{}:route={}", member.agent_key, member.route));
        }

        if let Some(tool_set) = &member.tool_set {
            if tool_set.trim().is_empty() {
                missing_tool_sets.push(format!("{}:tool_set={}", member.agent_key, tool_set));
            }
        }

        for surface in &member.context_surfaces {
            if surface.trim().is_empty() {
                missing_context_surfaces
                    .push(format!("{}:context_surface={}", member.agent_key, surface));
            }
        }

        never_run_members.push(member.agent_key.clone());
    }

    let can_run = missing_routes.is_empty()
        && missing_tool_sets.is_empty()
        && missing_context_surfaces.is_empty();

    TeamDiagnostic {
        team_id: profile.team_id.clone(),
        can_run,
        missing_routes,
        missing_tool_sets,
        missing_context_surfaces,
        never_run_members,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_profile() -> TeamProfile {
        TeamProfile {
            team_id: "research_team".to_string(),
            display_name: "Research Team".to_string(),
            members: vec![
                TeamMemberRef {
                    agent_key: "researcher".to_string(),
                    route: "local_vision".to_string(),
                    tool_set: Some("read_only".to_string()),
                    context_surfaces: vec!["world".to_string()],
                    max_tool_steps: Some(10),
                },
                TeamMemberRef {
                    agent_key: "writer".to_string(),
                    route: "local_text".to_string(),
                    tool_set: None,
                    context_surfaces: vec![],
                    max_tool_steps: None,
                },
            ],
            start_mode: TeamStartMode::Manual,
            event_stream: None,
            extra: serde_json::Map::new(),
        }
    }

    fn sample_model_routes() -> HashMap<String, ModelRouteConfig> {
        let mut routes = HashMap::new();
        routes.insert(
            "local_vision".to_string(),
            ModelRouteConfig {
                provider: "local_ollama".to_string(),
                model: "qwen3-vl:4b".to_string(),
                timeout_secs: 600,
            },
        );
        routes.insert(
            "local_text".to_string(),
            ModelRouteConfig {
                provider: "local_ollama".to_string(),
                model: "qwen3-vl:4b".to_string(),
                timeout_secs: 600,
            },
        );
        routes
    }

    fn sample_agent_routes() -> AgentRoutesConfig {
        let mut routes = HashMap::new();
        routes.insert("researcher".to_string(), "local_vision".to_string());
        routes.insert("writer".to_string(), "local_text".to_string());
        AgentRoutesConfig {
            routes,
            default_route: None,
            teams: HashMap::new(),
        }
    }

    #[test]
    fn diagnose_valid_team_can_run() {
        let profile = sample_profile();
        let model_routes = sample_model_routes();
        let agent_routes = sample_agent_routes();
        let diag = diagnose_team(&profile, &model_routes, &agent_routes);
        assert!(diag.can_run);
        assert!(diag.missing_routes.is_empty());
    }

    #[test]
    fn diagnose_missing_route_reports_error() {
        let profile = sample_profile();
        let empty_model_routes: HashMap<String, ModelRouteConfig> = HashMap::new();
        let agent_routes = AgentRoutesConfig::default();
        let diag = diagnose_team(&profile, &empty_model_routes, &agent_routes);
        assert!(!diag.can_run);
        assert_eq!(diag.missing_routes.len(), 2);
    }

    #[test]
    fn team_start_mode_default_is_manual() {
        assert_eq!(TeamStartMode::default(), TeamStartMode::Manual);
    }

    #[test]
    fn team_profile_serialization_round_trip() {
        let profile = sample_profile();
        let json = serde_json::to_string(&profile).unwrap();
        let parsed: TeamProfile = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, profile);
    }

    #[test]
    fn team_run_result_serialization() {
        let result = TeamRunResult {
            team_id: "t1".to_string(),
            run_id: "r1".to_string(),
            member_states: vec![TeamMemberState {
                agent_key: "a1".to_string(),
                status: TeamMemberStatus::Completed,
                run_id: Some("r1".to_string()),
                steps_used: Some(5),
                error: None,
                artifact_path: Some("/path/artifact.md".to_string()),
            }],
            success: true,
            error: None,
        };
        let json = serde_json::to_string(&result).unwrap();
        let parsed: TeamRunResult = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, result);
    }
}
