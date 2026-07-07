use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Structured run guide persisted as JSON.
/// Coexists with human_context.md: this file carries structured goal/interruption state,
/// while human_context.md remains the free-form stable preference / guide channel.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RunGuide {
    pub current_goal: Option<GoalDeclaration>,
    pub interruption_preference: Option<InterruptionPreference>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoalDeclaration {
    pub body: String,
    pub source: String,
    pub created_at: i64,
    pub expires_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InterruptionPreference {
    pub tolerance: InterruptionTolerance,
    pub source: String,
    pub expires_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum InterruptionTolerance {
    Low,
    Normal,
    High,
}

impl std::fmt::Display for InterruptionTolerance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            InterruptionTolerance::Low => write!(f, "low"),
            InterruptionTolerance::Normal => write!(f, "normal"),
            InterruptionTolerance::High => write!(f, "high"),
        }
    }
}

fn run_guide_path() -> Option<PathBuf> {
    dirs::data_local_dir().map(|base| base.join("cozmio").join("run_guide.json"))
}

/// Load the current run guide from disk. Returns default if file missing or corrupt.
pub fn load_run_guide() -> RunGuide {
    let Some(path) = run_guide_path() else {
        return RunGuide::default();
    };
    match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
        Err(_) => RunGuide::default(),
    }
}

/// Save the run guide to disk.
fn save_run_guide(guide: &RunGuide) -> Result<(), String> {
    let Some(path) = run_guide_path() else {
        return Err("Cannot determine data_local_dir".to_string());
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create_dir: {e}"))?;
    }
    let json = serde_json::to_string_pretty(guide).map_err(|e| format!("serialize: {e}"))?;
    std::fs::write(&path, json).map_err(|e| format!("write: {e}"))
}

/// Format the run guide as a compact channel for prompt context inclusion.
/// Returns None if the guide has no actionable content.
pub fn format_run_guide_channel(guide: &RunGuide) -> Option<String> {
    let mut parts = Vec::new();

    if let Some(goal) = &guide.current_goal {
        if let Some(expired) = goal.expires_at {
            if chrono::Utc::now().timestamp() > expired {
                // Skip expired goals
            } else {
                parts.push(format!(
                    "current_goal: body=\"{}\", source={}, created_at={}",
                    clip(&goal.body, 200),
                    goal.source,
                    goal.created_at
                ));
            }
        } else {
            parts.push(format!(
                "current_goal: body=\"{}\", source={}, created_at={}",
                clip(&goal.body, 200),
                goal.source,
                goal.created_at
            ));
        }
    }

    if let Some(pref) = &guide.interruption_preference {
        if let Some(expired) = pref.expires_at {
            if chrono::Utc::now().timestamp() > expired {
                // Skip expired preferences
            } else {
                parts.push(format!(
                    "interruption_tolerance: level={}, source={}",
                    pref.tolerance, pref.source
                ));
            }
        } else {
            parts.push(format!(
                "interruption_tolerance: level={}, source={}",
                pref.tolerance, pref.source
            ));
        }
    }

    if parts.is_empty() {
        return None;
    }

    Some(format!("run_guide:\n{}", parts.join("\n")))
}

fn clip(value: &str, max_chars: usize) -> String {
    let clipped: String = value.chars().take(max_chars).collect();
    if value.chars().count() > max_chars {
        format!("{clipped}...")
    } else {
        clipped
    }
}

// --- Tauri commands ---

#[tauri::command]
pub fn get_run_guide() -> RunGuide {
    load_run_guide()
}

#[tauri::command]
pub fn set_run_guide_goal(
    body: String,
    source: Option<String>,
    expires_at: Option<i64>,
) -> Result<RunGuide, String> {
    if body.trim().is_empty() {
        return Err("Goal body cannot be empty".to_string());
    }
    let mut guide = load_run_guide();
    let now = chrono::Utc::now().timestamp();
    guide.current_goal = Some(GoalDeclaration {
        body: body.trim().to_string(),
        source: source.unwrap_or_else(|| "user".to_string()),
        created_at: now,
        expires_at,
    });
    save_run_guide(&guide)?;
    Ok(guide)
}

#[tauri::command]
pub fn clear_run_guide_goal() -> Result<RunGuide, String> {
    let mut guide = load_run_guide();
    guide.current_goal = None;
    save_run_guide(&guide)?;
    Ok(guide)
}

#[tauri::command]
pub fn set_interruption_preference(
    tolerance: String,
    source: Option<String>,
    expires_at: Option<i64>,
) -> Result<RunGuide, String> {
    let tolerance = match tolerance.to_lowercase().as_str() {
        "low" => InterruptionTolerance::Low,
        "normal" => InterruptionTolerance::Normal,
        "high" => InterruptionTolerance::High,
        _ => {
            return Err(format!(
                "Invalid tolerance: {tolerance}. Use low/normal/high"
            ))
        }
    };
    let mut guide = load_run_guide();
    guide.interruption_preference = Some(InterruptionPreference {
        tolerance,
        source: source.unwrap_or_else(|| "user".to_string()),
        expires_at,
    });
    save_run_guide(&guide)?;
    Ok(guide)
}

#[tauri::command]
pub fn clear_interruption_preference() -> Result<RunGuide, String> {
    let mut guide = load_run_guide();
    guide.interruption_preference = None;
    save_run_guide(&guide)?;
    Ok(guide)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_guide(name: &str) -> RunGuide {
        // Just test serialization/deserialization, not file I/O
        let guide = RunGuide {
            current_goal: Some(GoalDeclaration {
                body: format!("Test goal {name}"),
                source: "test".to_string(),
                created_at: 1000,
                expires_at: Some(4102444800), // 2099-01-01, well in the future
            }),
            interruption_preference: Some(InterruptionPreference {
                tolerance: InterruptionTolerance::High,
                source: "test".to_string(),
                expires_at: None,
            }),
        };
        guide
    }

    #[test]
    fn round_trip_serialization() {
        let guide = temp_guide("round_trip");
        let json = serde_json::to_string(&guide).unwrap();
        let restored: RunGuide = serde_json::from_str(&json).unwrap();
        assert_eq!(
            restored.current_goal.as_ref().unwrap().body,
            "Test goal round_trip"
        );
        assert_eq!(
            restored.interruption_preference.as_ref().unwrap().tolerance,
            InterruptionTolerance::High
        );
    }

    #[test]
    fn format_channel_with_goal_and_tolerance() {
        let guide = temp_guide("channel");
        let channel = format_run_guide_channel(&guide).unwrap();
        assert!(channel.contains("run_guide:"));
        assert!(channel.contains("current_goal:"));
        assert!(channel.contains("Test goal channel"));
        assert!(channel.contains("interruption_tolerance:"));
        assert!(channel.contains("level=high"));
    }

    #[test]
    fn format_channel_empty_guide_returns_none() {
        let guide = RunGuide::default();
        assert!(format_run_guide_channel(&guide).is_none());
    }

    #[test]
    fn format_channel_skips_expired_goal() {
        let guide = RunGuide {
            current_goal: Some(GoalDeclaration {
                body: "expired".to_string(),
                source: "test".to_string(),
                created_at: 100,
                expires_at: Some(200), // well in the past
            }),
            interruption_preference: None,
        };
        // The goal has expires_at=200 which is in the past (1970), so it should be skipped
        assert!(format_run_guide_channel(&guide).is_none());
    }

    #[test]
    fn default_guide_is_empty() {
        let guide = RunGuide::default();
        assert!(guide.current_goal.is_none());
        assert!(guide.interruption_preference.is_none());
    }

    #[test]
    fn tolerance_display() {
        assert_eq!(InterruptionTolerance::Low.to_string(), "low");
        assert_eq!(InterruptionTolerance::Normal.to_string(), "normal");
        assert_eq!(InterruptionTolerance::High.to_string(), "high");
    }
}
