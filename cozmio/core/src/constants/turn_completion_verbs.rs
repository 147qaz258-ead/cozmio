//! Past-tense verbs for turn completion messages.
//!
//! Adapted from Claude Code's turnCompletionVerbs.ts. These verbs
//! work naturally with "for [duration]" (e.g., "Worked for 5s").

/// Past-tense verbs for turn completion display.
pub static TURN_COMPLETION_VERBS: &[&str] = &[
    "Baked",
    "Brewed",
    "Churned",
    "Cogitated",
    "Cooked",
    "Crunched",
    "Sauteed",
    "Worked",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verb_count() {
        assert_eq!(TURN_COMPLETION_VERBS.len(), 8);
    }

    #[test]
    fn all_verbs_are_capitalized() {
        for verb in TURN_COMPLETION_VERBS.iter() {
            let first = verb.chars().next().expect("verb should not be empty");
            assert!(
                first.is_uppercase(),
                "verb should start with uppercase: {}",
                verb
            );
        }
    }
}
