//! Sequential team runner for agent teams.
//!
//! The runner validates a [`TeamProfile`], checks that each member's route
//! resolves against the configured model routes, then executes members
//! one at a time. It does NOT auto-route or classify user intent; teams
//! are manual-start capability groups only.
//!
//! Actual subagent execution delegates to the existing recall_agent tool
//! path. For now, the runner records member state transitions and emits
//! events via a callback, producing a [`TeamRunResult`].

use super::team_types::{
    AgentRoutesConfig, ModelRouteConfig, TeamDiagnostic, TeamMemberRef, TeamMemberState,
    TeamMemberStatus, TeamProfile, TeamRunResult,
};
use std::collections::HashMap;
use std::path::Path;

/// Callback type for team run events. Receives the team_id, the agent_key,
/// and the event kind ("started" or "completed").
pub type TeamEventCallback = Box<dyn Fn(&str, &str, &str) + Send + Sync>;

/// Validate a team profile and produce diagnostics without running it.
pub fn validate_team(
    profile: &TeamProfile,
    model_routes: &HashMap<String, ModelRouteConfig>,
    agent_routes: &AgentRoutesConfig,
) -> TeamDiagnostic {
    super::team_types::diagnose_team(profile, model_routes, agent_routes)
}

/// Run a team profile sequentially.
///
/// Each member is run in order. If any member's route does not resolve,
/// the entire team run is rejected with diagnostics. On failure of an
/// individual member, subsequent members are marked as `Skipped`.
///
/// The `on_event` callback is called with `(team_id, agent_key, event_kind)`
/// where `event_kind` is `"started"` or `"completed"`.
///
/// The `data_dir` parameter points to the Cozmio data directory for
/// writing artifacts. The `run_id` is a caller-provided unique identifier
/// for this team run.
pub fn run_team(
    profile: &TeamProfile,
    model_routes: &HashMap<String, ModelRouteConfig>,
    agent_routes: &AgentRoutesConfig,
    data_dir: &Path,
    run_id: &str,
    on_event: Option<&TeamEventCallback>,
) -> TeamRunResult {
    // Validate first
    let diag = validate_team(profile, model_routes, agent_routes);
    if !diag.can_run {
        return TeamRunResult {
            team_id: profile.team_id.clone(),
            run_id: run_id.to_string(),
            member_states: profile
                .members
                .iter()
                .map(|m| TeamMemberState {
                    agent_key: m.agent_key.clone(),
                    status: TeamMemberStatus::Pending,
                    run_id: None,
                    steps_used: None,
                    error: Some(format!("team validation failed: missing routes {:?}", diag.missing_routes)),
                    artifact_path: None,
                })
                .collect(),
            success: false,
            error: Some(format!(
                "team cannot run: missing routes={:?} missing_tool_sets={:?} missing_context_surfaces={:?}",
                diag.missing_routes, diag.missing_tool_sets, diag.missing_context_surfaces
            )),
        };
    }

    let mut member_states: Vec<TeamMemberState> = Vec::new();
    let mut any_failed = false;

    for member in &profile.members {
        if any_failed {
            member_states.push(TeamMemberState {
                agent_key: member.agent_key.clone(),
                status: TeamMemberStatus::Skipped,
                run_id: None,
                steps_used: None,
                error: Some("skipped due to prior member failure".to_string()),
                artifact_path: None,
            });
            continue;
        }

        // Emit started event
        if let Some(cb) = &on_event {
            cb(&profile.team_id, &member.agent_key, "started");
        }

        let member_state = run_single_member(member, data_dir, run_id);

        // Emit completed event
        if let Some(cb) = &on_event {
            cb(&profile.team_id, &member.agent_key, "completed");
        }

        if member_state.status == TeamMemberStatus::Failed {
            any_failed = true;
        }

        member_states.push(member_state);
    }

    TeamRunResult {
        team_id: profile.team_id.clone(),
        run_id: run_id.to_string(),
        member_states,
        success: !any_failed,
        error: if any_failed {
            Some("one or more team members failed".to_string())
        } else {
            None
        },
    }
}

/// Run a single team member.
///
/// This is a placeholder implementation that records the member as
/// completed with a synthesized run_id. Actual subagent execution
/// will delegate to the recall_agent tool path once the integration
/// point is wired.
fn run_single_member(
    member: &TeamMemberRef,
    data_dir: &Path,
    parent_run_id: &str,
) -> TeamMemberState {
    let member_run_id = format!("{}:{}", parent_run_id, member.agent_key);

    // Ensure the team artifacts directory exists.
    let artifacts_dir = data_dir.join("teams").join(parent_run_id);
    if let Err(e) = std::fs::create_dir_all(&artifacts_dir) {
        log::warn!(
            "[TEAM_RUNNER] failed to create artifacts dir {}: {}",
            artifacts_dir.display(),
            e
        );
        return TeamMemberState {
            agent_key: member.agent_key.clone(),
            status: TeamMemberStatus::Failed,
            run_id: Some(member_run_id),
            steps_used: None,
            error: Some(format!("failed to create artifacts directory: {}", e)),
            artifact_path: None,
        };
    }

    // Write a placeholder artifact so downstream consumers can verify
    // the member was processed.
    let artifact_path = artifacts_dir.join(format!("{}.md", member.agent_key));
    let artifact_content = format!(
        "# Team Member: {}\n\nRoute: {}\nStatus: placeholder\n",
        member.agent_key, member.route
    );
    if let Err(e) = std::fs::write(&artifact_path, &artifact_content) {
        log::warn!(
            "[TEAM_RUNER] failed to write artifact {}: {}",
            artifact_path.display(),
            e
        );
        return TeamMemberState {
            agent_key: member.agent_key.clone(),
            status: TeamMemberStatus::Failed,
            run_id: Some(member_run_id),
            steps_used: None,
            error: Some(format!("failed to write artifact: {}", e)),
            artifact_path: None,
        };
    }

    log::info!(
        "[TEAM_RUNNER] member {} completed (placeholder), artifact at {}",
        member.agent_key,
        artifact_path.display()
    );

    TeamMemberState {
        agent_key: member.agent_key.clone(),
        status: TeamMemberStatus::Completed,
        run_id: Some(member_run_id),
        steps_used: Some(0),
        error: None,
        artifact_path: Some(artifact_path.to_string_lossy().into_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn sample_profile() -> TeamProfile {
        TeamProfile {
            team_id: "test_team".to_string(),
            display_name: "Test Team".to_string(),
            members: vec![
                TeamMemberRef {
                    agent_key: "researcher".to_string(),
                    route: "local_vision".to_string(),
                    tool_set: Some("read_only".to_string()),
                    context_surfaces: vec!["world".to_string()],
                    max_tool_steps: Some(5),
                },
                TeamMemberRef {
                    agent_key: "writer".to_string(),
                    route: "local_text".to_string(),
                    tool_set: None,
                    context_surfaces: vec![],
                    max_tool_steps: None,
                },
            ],
            start_mode: super::super::team_types::TeamStartMode::Manual,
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
    fn validate_team_with_all_routes_present_succeeds() {
        let profile = sample_profile();
        let model_routes = sample_model_routes();
        let agent_routes = sample_agent_routes();
        let diag = validate_team(&profile, &model_routes, &agent_routes);
        assert!(diag.can_run);
    }

    #[test]
    fn validate_team_with_missing_route_fails() {
        let profile = sample_profile();
        let empty_model_routes: HashMap<String, ModelRouteConfig> = HashMap::new();
        let agent_routes = AgentRoutesConfig::default();
        let diag = validate_team(&profile, &empty_model_routes, &agent_routes);
        assert!(!diag.can_run);
        assert!(!diag.missing_routes.is_empty());
    }

    #[test]
    fn run_team_rejects_when_routes_missing() {
        let profile = sample_profile();
        let empty_model_routes: HashMap<String, ModelRouteConfig> = HashMap::new();
        let agent_routes = AgentRoutesConfig::default();
        let temp_dir = std::env::temp_dir().join("cozmio_test_team_runner_reject");
        let result = run_team(
            &profile,
            &empty_model_routes,
            &agent_routes,
            &temp_dir,
            "run_1",
            None,
        );
        assert!(!result.success);
        assert!(result.error.is_some());
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn run_team_completes_all_members() {
        let profile = sample_profile();
        let model_routes = sample_model_routes();
        let agent_routes = sample_agent_routes();
        let temp_dir = std::env::temp_dir().join("cozmio_test_team_runner_complete");
        let result = run_team(
            &profile,
            &model_routes,
            &agent_routes,
            &temp_dir,
            "run_2",
            None,
        );
        assert!(
            result.success,
            "expected success, got error: {:?}",
            result.error
        );
        assert_eq!(result.member_states.len(), 2);
        for state in &result.member_states {
            assert_eq!(state.status, TeamMemberStatus::Completed);
            assert!(state.artifact_path.is_some());
        }
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn run_team_emits_events() {
        let profile = sample_profile();
        let model_routes = sample_model_routes();
        let agent_routes = sample_agent_routes();
        let temp_dir = std::env::temp_dir().join("cozmio_test_team_runner_events");
        let events: std::sync::Arc<std::sync::Mutex<Vec<String>>> =
            std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let events_clone = events.clone();
        let cb: TeamEventCallback = Box::new(move |_team_id, agent_key, event_kind| {
            events_clone
                .lock()
                .unwrap()
                .push(format!("{}:{}", agent_key, event_kind));
        });
        let result = run_team(
            &profile,
            &model_routes,
            &agent_routes,
            &temp_dir,
            "run_3",
            Some(&cb),
        );
        assert!(
            result.success,
            "expected success, got error: {:?}",
            result.error
        );
        let recorded = events.lock().unwrap();
        assert!(recorded.contains(&"researcher:started".to_string()));
        assert!(recorded.contains(&"researcher:completed".to_string()));
        assert!(recorded.contains(&"writer:started".to_string()));
        assert!(recorded.contains(&"writer:completed".to_string()));
        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
