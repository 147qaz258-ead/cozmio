//! `AskUserQuestion` tool prompt: name + description + JSON schema.

use once_cell::sync::Lazy;
use serde_json::{json, Value};

pub const NAME: &str = "AskUserQuestion";

pub const DESCRIPTION: &str = "向用户提问以收集信息、澄清歧义、了解偏好或提供选择。";

pub const PROMPT: &str = r#"Use this tool when you need to ask the user questions during execution. This allows you to:
1. Gather user preferences or requirements
2. Clarify ambiguous instructions
3. Get decisions on implementation choices as you work
4. Offer choices to the user about what direction to take.

Usage notes:
- Users will always be able to select "Other" to provide custom text input
- Use multiSelect: true to allow multiple answers to be selected for a question
- If you recommend a specific option, make that the first option in the list and add "(Recommended)" at the end of the label

Plan mode note: In plan mode, use this tool to clarify requirements or choose between approaches BEFORE finalizing your plan. Do NOT use this tool to ask "Is my plan ready?" or "Should I proceed?" - use ExitPlanMode for plan approval. IMPORTANT: Do not reference "the plan" in your questions (e.g., "Do you have feedback about the plan?", "Does the plan look good?") because the user cannot see the plan in the UI until you call ExitPlanMode. If you need plan approval, use ExitPlanMode instead.
"#;

pub static SPEC: Lazy<Value> = Lazy::new(|| {
    json!({
        "type": "function",
        "function": {
            "name": NAME,
            "description": DESCRIPTION,
            "parameters": {
                "type": "object",
                "properties": {
                    "question": {
                        "type": "string",
                        "description": "The question to ask the user"
                    },
                    "options": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "label": {"type": "string"},
                                "description": {"type": "string"},
                                "preview": {"type": "string"}
                            },
                            "required": ["label"]
                        },
                        "description": "List of options for the user to choose from"
                    },
                    "multiSelect": {
                        "type": "boolean",
                        "description": "Allow multiple selections (default: false)",
                        "default": false
                    }
                },
                "required": ["question"]
            }
        }
    })
});
