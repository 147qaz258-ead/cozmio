use super::*;
pub(crate) fn truncate_judgment_for_state_update(mut judgment: JudgmentInfo) -> JudgmentInfo {
    const MAX_STATE_TEXT_CHARS: usize = 2000;
    judgment.model_text = truncate_chars(&judgment.model_text, MAX_STATE_TEXT_CHARS);
    judgment.grounds = truncate_chars(&judgment.grounds, MAX_STATE_TEXT_CHARS);
    judgment
}

fn truncate_chars(input: &str, limit: usize) -> String {
    let current_len = input.chars().count();
    if current_len <= limit {
        return input.to_string();
    }

    let truncated: String = input.chars().take(limit).collect();
    format!("{truncated}… [truncated {} chars]", current_len - limit)
}

pub(crate) fn tray_state_to_string(state: &TrayState) -> String {
    match state {
        TrayState::Idle => "idle".to_string(),
        TrayState::Processing => "processing".to_string(),
    }
}

/// Compute the mini panel state string from a StateUpdate.
/// Mirrors the frontend computeMiniState() logic in MiniPanel.js.
pub(crate) fn compute_mini_state(update: &StateUpdate) -> String {
    // Priority: error > confirm > executing > analyzing > monitoring > idle
    if let Some(ref relay) = update.relay_execution {
        let status = relay.relay_status.as_str();
        if status == "failed" || status == "error" {
            return "error".to_string();
        }
        if status == "completed" || status == "done" {
            return "done".to_string();
        }
        if ["running", "waiting", "dispatching"].contains(&status) {
            return "executing".to_string();
        }
    }

    if update.pending_confirmation.is_some() {
        return "confirm".to_string();
    }

    if update.tray_state == "processing" {
        return "analyzing".to_string();
    }

    if update.running_state == "Running" {
        return "monitoring".to_string();
    }

    "idle".to_string()
}
