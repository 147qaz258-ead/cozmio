// prompt — foreground prompt construction and intent description
//
// Generates natural-language intent descriptions for foreground interventions.
// Every foreground intervention MUST carry a human-readable intent description
// — never just "confirm?". If any parameter is missing, a safe fallback is
// returned instead of an empty or misleading string.

/// Generate a natural-language intent description for a foreground intervention.
///
/// Format: "我打算帮你把 {target} 里的 {action}，因为 {reason}"
///
/// If any of the three parameters is empty, returns the fallback:
/// "我打算执行一个操作，请确认"
///
/// # Arguments
/// * `action` — what the agent intends to do (e.g. "删除文件")
/// * `target` — the target of the action (e.g. "config.yaml")
/// * `reason` — why the agent wants to do this (e.g. "该文件已过期")
pub fn generate_intent_description(action: &str, target: &str, reason: &str) -> String {
    if action.trim().is_empty() || target.trim().is_empty() || reason.trim().is_empty() {
        return "我打算执行一个操作，请确认".to_string();
    }

    format!(
        "我打算帮你把 {} 里的 {}，因为 {}",
        target.trim(),
        action.trim(),
        reason.trim()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intent_description_full_params() {
        let result = generate_intent_description("删除文件", "config.yaml", "该文件已过期");
        assert_eq!(
            result,
            "我打算帮你把 config.yaml 里的 删除文件，因为 该文件已过期"
        );
    }

    #[test]
    fn intent_description_empty_action_fallback() {
        let result = generate_intent_description("", "config.yaml", "该文件已过期");
        assert_eq!(result, "我打算执行一个操作，请确认");
    }

    #[test]
    fn intent_description_empty_target_fallback() {
        let result = generate_intent_description("删除文件", "", "该文件已过期");
        assert_eq!(result, "我打算执行一个操作，请确认");
    }

    #[test]
    fn intent_description_empty_reason_fallback() {
        let result = generate_intent_description("删除文件", "config.yaml", "");
        assert_eq!(result, "我打算执行一个操作，请确认");
    }

    #[test]
    fn intent_description_all_empty_fallback() {
        let result = generate_intent_description("", "", "");
        assert_eq!(result, "我打算执行一个操作，请确认");
    }

    #[test]
    fn intent_description_whitespace_only_fallback() {
        let result = generate_intent_description("   ", "config.yaml", "reason");
        assert_eq!(result, "我打算执行一个操作，请确认");
    }

    #[test]
    fn intent_description_whitespace_target_fallback() {
        let result = generate_intent_description("删除文件", "  ", "reason");
        assert_eq!(result, "我打算执行一个操作，请确认");
    }

    #[test]
    fn intent_description_whitespace_reason_fallback() {
        let result = generate_intent_description("删除文件", "config.yaml", "  ");
        assert_eq!(result, "我打算执行一个操作，请确认");
    }

    #[test]
    fn intent_description_output_never_empty() {
        // Full params
        let full = generate_intent_description("edit", "file.txt", "needs update");
        assert!(!full.is_empty());

        // Missing params
        let fallback = generate_intent_description("", "file.txt", "needs update");
        assert!(!fallback.is_empty());
    }

    #[test]
    fn intent_description_trims_whitespace() {
        let result = generate_intent_description("  删除文件  ", "  config.yaml  ", "  已过期  ");
        assert_eq!(
            result,
            "我打算帮你把 config.yaml 里的 删除文件，因为 已过期"
        );
    }

    #[test]
    fn intent_description_100_percent_nonempty() {
        // Exhaustive check: all combinations of empty/non-empty produce non-empty output
        let cases = [
            ("a", "t", "r"),
            ("", "t", "r"),
            ("a", "", "r"),
            ("a", "t", ""),
            ("", "", "r"),
            ("a", "", ""),
            ("", "t", ""),
            ("", "", ""),
        ];
        for (action, target, reason) in &cases {
            let result = generate_intent_description(action, target, reason);
            assert!(
                !result.is_empty(),
                "output was empty for ({}, {}, {})",
                action,
                target,
                reason
            );
        }
    }
}
