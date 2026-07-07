//! Bundled skill: lorem-ipsum — generate filler text for long context testing.
//!
//! Outputs approximately the requested number of tokens using common
//! English words. Ant-only.

use std::collections::HashMap;

use super::super::bundled_skills::{BundledSkillDefinition, ContentBlock};

/// Verified 1-token words (tested via API token counting).
const ONE_TOKEN_WORDS: &[&str] = &[
    // Articles & pronouns
    "the", "a", "an", "I", "you", "he", "she", "it", "we", "they",
    "me", "him", "her", "us", "them", "my", "your", "his", "its", "our",
    "this", "that", "what", "who",
    // Common verbs
    "is", "are", "was", "were", "be", "been", "have", "has", "had",
    "do", "does", "did", "will", "would", "can", "could", "may", "might",
    "must", "shall", "should", "make", "made", "get", "got", "go", "went",
    "come", "came", "see", "saw", "know", "take", "think", "look", "want",
    "use", "find", "give", "tell", "work", "call", "try", "ask", "need",
    "feel", "seem", "leave", "put",
    // Common nouns & adjectives
    "time", "year", "day", "way", "man", "thing", "life", "hand", "part",
    "place", "case", "point", "fact", "good", "new", "first", "last", "long",
    "great", "little", "own", "other", "old", "right", "big", "high", "small",
    "large", "next", "early", "young", "few", "public", "bad", "same", "able",
    // Prepositions & conjunctions
    "in", "on", "at", "to", "for", "of", "with", "from", "by", "about",
    "like", "through", "over", "before", "between", "under", "since", "without",
    "and", "or", "but", "if", "than", "because", "as", "until", "while", "so",
    "though", "both", "each", "when", "where", "why", "how",
    // Common adverbs
    "not", "now", "just", "more", "also", "here", "there", "then", "only",
    "very", "well", "back", "still", "even", "much", "too", "such", "never",
    "again", "most", "once", "off", "away", "down", "out", "up",
    // Tech/common words
    "test", "code", "data", "file", "line", "text", "word", "number",
    "system", "program", "set", "run", "value", "name", "type", "state",
    "end", "start",
];

/// Generate lorem ipsum text targeting approximately `target_tokens` tokens.
fn generate_lorem_ipsum(target_tokens: usize) -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    let mut tokens = 0usize;
    let mut result = String::new();

    while tokens < target_tokens {
        // Sentence: 10-20 words
        let sentence_length = 10 + rng.gen_range(0..11);
        let mut words_in_sentence = 0usize;

        for i in 0..sentence_length {
            if tokens >= target_tokens {
                break;
            }
            let word = ONE_TOKEN_WORDS[rng.gen_range(0..ONE_TOKEN_WORDS.len())];
            result.push_str(word);
            tokens += 1;
            words_in_sentence += 1;

            if i == sentence_length - 1 || tokens >= target_tokens {
                result.push_str(". ");
            } else {
                result.push(' ');
            }
        }

        // Paragraph break ~20% chance per sentence
        if words_in_sentence > 0 && rng.gen_bool(0.2) && tokens < target_tokens {
            result.push_str("\n\n");
        }
    }

    result.trim().to_string()
}

fn get_prompt(args: &str) -> Vec<ContentBlock> {
    let parsed: Option<usize> = args.trim().parse().ok();
    let target_tokens = match parsed {
        Some(n) if n > 0 => n,
        Some(_) | None if !args.trim().is_empty() => {
            return vec![ContentBlock::Text {
                text: "Invalid token count. Please provide a positive number (e.g., /lorem-ipsum 10000).".to_string(),
            }];
        }
        _ => 10_000,
    };

    // Cap at 500k tokens for safety.
    const MAX_TOKENS: usize = 500_000;
    let capped_tokens = target_tokens.min(MAX_TOKENS);

    let mut text = String::new();
    if capped_tokens < target_tokens {
        text.push_str(&format!(
            "Requested {} tokens, but capped at 500,000 for safety.\n\n",
            target_tokens
        ));
    }
    text.push_str(&generate_lorem_ipsum(capped_tokens));

    vec![ContentBlock::Text { text }]
}

/// Return the bundled skill definition for `/lorem-ipsum`.
pub fn lorem_ipsum_skill() -> BundledSkillDefinition {
    BundledSkillDefinition {
        name: "lorem-ipsum".to_string(),
        description: "Generate filler text for long context testing. Specify token count as argument (e.g., /lorem-ipsum 50000). Outputs approximately the requested number of tokens. Ant-only.".to_string(),
        aliases: vec![],
        when_to_use: None,
        argument_hint: Some("[token_count]".to_string()),
        allowed_tools: vec![],
        model: None,
        disable_model_invocation: false,
        user_invocable: true,
        is_enabled: None, // In TS: ant-only guard
        hooks: None,
        context: None,
        agent: None,
        files: HashMap::new(),
        get_prompt_for_command: get_prompt,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_token_count_returns_error() {
        let blocks = get_prompt("abc");
        match &blocks[0] {
            ContentBlock::Text { text } => {
                assert!(text.contains("Invalid token count"));
            }
            _ => panic!("expected text block"),
        }
    }

    #[test]
    fn zero_token_count_returns_error() {
        let blocks = get_prompt("0");
        match &blocks[0] {
            ContentBlock::Text { text } => {
                assert!(text.contains("Invalid token count"));
            }
            _ => panic!("expected text block"),
        }
    }

    #[test]
    fn generates_text() {
        let blocks = get_prompt("100");
        match &blocks[0] {
            ContentBlock::Text { text } => {
                assert!(!text.is_empty());
            }
            _ => panic!("expected text block"),
        }
    }
}
