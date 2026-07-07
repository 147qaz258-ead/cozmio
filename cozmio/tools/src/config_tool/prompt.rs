//! Config tool prompt: description and JSON spec.

use once_cell::sync::Lazy;
use serde_json::{json, Value};

use super::constants::CONFIG_TOOL_NAME;
use super::supportedSettings::{get_all_keys, get_config, get_options_for_setting, SettingSource};

pub const DESCRIPTION: &str = "Get or set Claude Code configuration settings.";

pub static CONFIG_SPEC: Lazy<Value> = Lazy::new(|| {
    json!({
        "type": "function",
        "function": {
            "name": CONFIG_TOOL_NAME,
            "description": DESCRIPTION,
            "parameters": {
                "type": "object",
                "properties": {
                    "setting": {
                        "type": "string",
                        "description": "The setting key (e.g., \"theme\", \"model\", \"permissions.defaultMode\")"
                    },
                    "value": {
                        "description": "The new value. Omit to get current value.",
                        "oneOf": [
                            {"type": "string"},
                            {"type": "boolean"},
                            {"type": "number"}
                        ]
                    }
                },
                "required": ["setting"]
            }
        }
    })
});

/// Generate a prompt listing available settings.
pub fn generate_prompt() -> String {
    let mut global_settings: Vec<String> = Vec::new();
    let mut project_settings: Vec<String> = Vec::new();

    for key in get_all_keys() {
        // Skip model — it gets its own section with dynamic options.
        if key == "model" {
            continue;
        }

        let config = match get_config(key) {
            Some(c) => c,
            None => continue,
        };

        let mut line = format!("- {}", key);

        if let Some(options) = get_options_for_setting(key) {
            let quoted: Vec<String> = options.iter().map(|o| format!("\"{}\"", o)).collect();
            line.push_str(&format!(": {}", quoted.join(", ")));
        } else if config.setting_type == super::supportedSettings::SettingType::Boolean {
            line.push_str(": true/false");
        }

        line.push_str(&format!(" - {}", config.description));

        match config.source {
            SettingSource::Global => global_settings.push(line),
            SettingSource::Settings => project_settings.push(line),
        }
    }

    format!(
        "Get or set Claude Code configuration settings.\n\n\
         View or change Claude Code settings. Use when the user requests configuration \
         changes, asks about current settings, or when adjusting a setting would benefit them.\n\n\
         ## Usage\n\
         - **Get current value:** Omit the \"value\" parameter\n\
         - **Set new value:** Include the \"value\" parameter\n\n\
         ## Configurable settings list\n\
         The following settings are available for you to change:\n\n\
         ### Global Settings (stored in ~/.claude.json)\n\
         {}\n\n\
         ### Project Settings (stored in settings.json)\n\
         {}\n\n\
         ## Model\n\
         - model - Override the default model (sonnet, opus, haiku, or full model ID)\n\n\
         ## Examples\n\
         - Get theme: {{ \"setting\": \"theme\" }}\n\
         - Set dark theme: {{ \"setting\": \"theme\", \"value\": \"dark\" }}\n\
         - Enable verbose: {{ \"setting\": \"verbose\", \"value\": true }}\n\
         - Change model: {{ \"setting\": \"model\", \"value\": \"opus\" }}",
        global_settings.join("\n"),
        project_settings.join("\n"),
    )
}
