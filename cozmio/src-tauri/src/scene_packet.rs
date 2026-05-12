//! ScenePacket: Factual input packet for intent resonance.
//!
//! Contains only observable facts — no semantic labels, no intent inference.
//! The model/executor receives these facts and synthesizes meaning.

use chrono::Utc;

/// Factual scene packet. Code-owned, no semantic labels.
///
/// Forbidden fields: intent, stuck, task_stage, user_intent, is_oscillating,
/// recommended_action, value_judgment, rescue_decision.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ScenePacket {
    pub timestamp: i64,
    pub window_title: String,
    pub process_name: String,
    pub cwd: String,
    pub recent_event_summaries: Vec<String>,
    pub run_guide_text: Option<String>,
    pub session_context: Option<String>,
    pub user_feedback_refs: Vec<String>,
}

/// Forbidden field names that must not appear in ScenePacket.
const FORBIDDEN_FIELD_NAMES: &[&str] = &[
    "is_oscillating",
    "stuck",
    "task_stage",
    "user_intent",
    "recommended_action",
    "value_judgment",
    "rescue_decision",
    "no_action_reason",
    "intent_label",
    "intent_confidence",
];

impl ScenePacket {
    /// Build a ScenePacket from factual inputs only.
    ///
    /// All parameters must be observable facts — not inferred semantic states.
    pub fn build_from_facts(
        window_title: &str,
        process_name: &str,
        cwd: &str,
        recent_event_summaries: Vec<String>,
        run_guide_text: Option<String>,
        session_context: Option<String>,
        user_feedback_refs: Vec<String>,
    ) -> Self {
        Self {
            timestamp: Utc::now().timestamp(),
            window_title: window_title.to_string(),
            process_name: process_name.to_string(),
            cwd: cwd.to_string(),
            recent_event_summaries,
            run_guide_text,
            session_context,
            user_feedback_refs,
        }
    }

    /// Serialize the packet to a JSON string for passing to models/prompts.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".to_string())
    }

    /// Render the packet as a human-readable factual summary for prompt injection.
    pub fn to_prompt_lines(&self) -> String {
        let mut lines = Vec::new();
        lines.push(format!("scene_timestamp={}", self.timestamp));
        lines.push(format!(
            "window_title=\"{}\"",
            clip(&self.window_title, 120)
        ));
        lines.push(format!("process_name=\"{}\"", clip(&self.process_name, 80)));
        lines.push(format!("cwd=\"{}\"", clip(&self.cwd, 200)));

        if !self.recent_event_summaries.is_empty() {
            lines.push(String::from("recent_events:"));
            for event in self.recent_event_summaries.iter().take(6) {
                lines.push(format!("- {}", clip(event, 200)));
            }
        }

        if let Some(run_guide) = &self.run_guide_text {
            let trimmed = run_guide.trim();
            if !trimmed.is_empty() {
                lines.push(format!("run_guide:\n{}", clip(trimmed, 520)));
            }
        }

        if let Some(session_ctx) = &self.session_context {
            let trimmed = session_ctx.trim();
            if !trimmed.is_empty() {
                lines.push(format!("session_context:\n{}", clip(trimmed, 360)));
            }
        }

        if !self.user_feedback_refs.is_empty() {
            lines.push(String::from("user_feedback_refs:"));
            for feedback_ref in &self.user_feedback_refs {
                lines.push(format!("- {}", clip(feedback_ref, 200)));
            }
        }

        lines.join("\n")
    }
}

/// Clip text to max chars, appending "..." if truncated.
fn clip(value: &str, max_chars: usize) -> String {
    let clipped: String = value.chars().take(max_chars).collect();
    if value.chars().count() > max_chars {
        format!("{}...", clipped)
    } else {
        clipped
    }
}

/// Validate that a string does not contain forbidden semantic field names.
/// Returns a list of violations found.
pub fn check_forbidden_terms(text: &str) -> Vec<&'static str> {
    let lower = text.to_lowercase();
    FORBIDDEN_FIELD_NAMES
        .iter()
        .copied()
        .filter(|term| lower.contains(term))
        .collect()
}

/// Validate a ScenePacket prompt output for forbidden semantic terms.
/// Returns Ok(()) if clean, Err with violations if not.
pub fn validate_scene_packet_output(output: &str) -> Result<(), Vec<&'static str>> {
    let violations = check_forbidden_terms(output);
    if violations.is_empty() {
        Ok(())
    } else {
        Err(violations)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_from_facts_creates_valid_packet() {
        let packet = ScenePacket::build_from_facts(
            "Cozmio - Claude Code",
            "Code.exe",
            "D:/C_Projects/Agent/cozmio",
            vec![
                "user confirmed popup suggestion".to_string(),
                "executor started relay session".to_string(),
            ],
            Some("Use feedback-bearing source refs.".to_string()),
            Some("Working on memory flywheel.".to_string()),
            vec!["trace:abc123:confirmed".to_string()],
        );

        assert!(packet.timestamp > 0);
        assert_eq!(packet.window_title, "Cozmio - Claude Code");
        assert_eq!(packet.process_name, "Code.exe");
        assert_eq!(packet.cwd, "D:/C_Projects/Agent/cozmio");
        assert_eq!(packet.recent_event_summaries.len(), 2);
        assert!(packet.run_guide_text.is_some());
        assert!(packet.session_context.is_some());
        assert_eq!(packet.user_feedback_refs.len(), 1);
    }

    #[test]
    fn scene_packet_struct_has_no_forbidden_fields() {
        // This test verifies the struct definition at compile time by checking
        // that serialization does not produce forbidden field names.
        let packet = ScenePacket::build_from_facts(
            "test window",
            "test.exe",
            "/tmp",
            vec![],
            None,
            None,
            vec![],
        );
        let json = packet.to_json();
        let violations = check_forbidden_terms(&json);
        assert!(
            violations.is_empty(),
            "ScenePacket JSON contains forbidden terms: {:?}",
            violations
        );
    }

    #[test]
    fn to_prompt_lines_excludes_forbidden_terms() {
        let packet = ScenePacket::build_from_facts(
            "Windows Explorer - public/images",
            "explorer.exe",
            "C:\\Users\\test\\Pictures",
            vec![
                "popup dismissed by user".to_string(),
                "error: file not found".to_string(),
            ],
            Some("Check file paths before suggesting actions.".to_string()),
            None,
            vec!["experience:trace-1:dismissed".to_string()],
        );
        let lines = packet.to_prompt_lines();

        // Should contain factual fields
        assert!(lines.contains("scene_timestamp="));
        assert!(lines.contains("window_title=\"Windows Explorer"));
        assert!(lines.contains("process_name=\"explorer.exe\""));
        assert!(lines.contains("cwd=\"C:\\Users\\test\\Pictures\""));
        assert!(lines.contains("recent_events:"));
        assert!(lines.contains("popup dismissed by user"));
        assert!(lines.contains("run_guide:"));
        assert!(lines.contains("Check file paths"));
        assert!(lines.contains("user_feedback_refs:"));
        assert!(lines.contains("experience:trace-1:dismissed"));

        // Must not contain any forbidden terms
        let violations = check_forbidden_terms(&lines);
        assert!(
            violations.is_empty(),
            "Prompt lines contain forbidden terms: {:?}",
            violations
        );
    }

    #[test]
    fn to_prompt_lines_respects_clipping() {
        let long_title = "A".repeat(300);
        let packet = ScenePacket::build_from_facts(
            &long_title,
            "test.exe",
            "/tmp",
            vec![],
            None,
            None,
            vec![],
        );
        let lines = packet.to_prompt_lines();
        // Clipped title should be ~120 chars + "..."
        assert!(lines.contains("..."));
        // The full 300-char title should not appear
        assert!(!lines.contains(&long_title));
    }

    #[test]
    fn check_forbidden_terms_detects_violations() {
        assert!(check_forbidden_terms("is_oscillating=true").len() == 1);
        assert!(check_forbidden_terms("the user is stuck").len() == 1);
        assert!(check_forbidden_terms("task_stage=done").len() == 1);
        assert!(check_forbidden_terms("recommended_action: click").len() == 1);
        assert!(check_forbidden_terms("no forbidden terms here").is_empty());
    }

    #[test]
    fn validate_scene_packet_output_passes_clean_output() {
        let clean = "scene_timestamp=1234\nwindow_title=\"test\"\nprocess_name=\"test.exe\"";
        assert!(validate_scene_packet_output(clean).is_ok());
    }

    #[test]
    fn validate_scene_packet_output_catches_dirty_output() {
        let dirty = "scene_timestamp=1234\nis_oscillating=true\ntask_stage=working";
        let result = validate_scene_packet_output(dirty);
        assert!(result.is_err());
        let violations = result.unwrap_err();
        assert!(violations.contains(&"is_oscillating"));
        assert!(violations.contains(&"task_stage"));
    }

    #[test]
    fn empty_packet_produces_minimal_output() {
        let packet = ScenePacket::build_from_facts("", "", "", vec![], None, None, vec![]);
        let lines = packet.to_prompt_lines();
        assert!(lines.contains("scene_timestamp="));
        assert!(lines.contains("window_title=\"\""));
        // No sections for empty vectors/options
        assert!(!lines.contains("recent_events:"));
        assert!(!lines.contains("run_guide:"));
        assert!(!lines.contains("session_context:"));
        assert!(!lines.contains("user_feedback_refs:"));
    }

    #[test]
    fn recent_events_limited_to_six() {
        let events: Vec<String> = (0..10).map(|i| format!("event_{i}")).collect();
        let packet =
            ScenePacket::build_from_facts("window", "process", "/cwd", events, None, None, vec![]);
        let lines = packet.to_prompt_lines();
        assert!(lines.contains("event_0"));
        assert!(lines.contains("event_5"));
        // event_6 through event_9 should not appear (limited to 6)
        assert!(!lines.contains("event_6"));
    }
}
