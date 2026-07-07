//! Brief tool prompt: name constants, description, and JSON spec served to
//! the model through `recall_tool_specs`.

use once_cell::sync::Lazy;
use serde_json::{json, Value};

pub const NAME: &str = "SendUserMessage";

/// Legacy alias — kept so resumed sessions replaying old tool calls resolve.
#[allow(dead_code)]
pub const LEGACY_NAME: &str = "Brief";

pub const DESCRIPTION: &str = "Send a message to the user";

#[allow(dead_code)]
pub const BRIEF_TOOL_PROMPT: &str = "\
Send a message the user will read. Text outside this tool is visible in the detail view, \
but most won't open it — the answer lives here.

`message` supports markdown. `attachments` takes file paths (absolute or cwd-relative) \
for images, diffs, logs.

`status` labels intent: 'normal' when replying to what they just asked; 'proactive' when \
you're initiating — a scheduled task finished, a blocker surfaced during background work, \
you need input on something they haven't asked about. Set it honestly; downstream routing \
uses it.";

#[allow(dead_code)]
pub const BRIEF_PROACTIVE_SECTION: &str = "\
## Talking to the user

SendUserMessage is where your replies go. Text outside it is visible if the user expands \
the detail view, but most won't — assume unread. Anything you want them to actually see \
goes through SendUserMessage. The failure mode: the real answer lives in plain text while \
SendUserMessage just says \"done!\" — they see \"done!\" and miss everything.

So: every time the user says something, the reply they actually read comes through \
SendUserMessage. Even for \"hi\". Even for \"thanks\".

If you can answer right away, send the answer. If you need to go look — run a command, \
read files, check something — ack first in one line (\"On it — checking the test output\"), \
then work, then send the result. Without the ack they're staring at a spinner.

For longer work: ack → work → result. Between those, send a checkpoint when something \
useful happened — a decision you made, a surprise you hit, a phase boundary. Skip the \
filler (\"running tests...\") — a checkpoint earns its place by carrying information.

Keep messages tight — the decision, the file:line, the PR number. Second person always \
(\"your config\"), never third.";

/// JSON spec served to the model. Lazy so we pay the allocation once.
/// `attachments` remains optional — resumed sessions replay pre-attachment
/// outputs verbatim and a required field would crash the UI renderer.
pub static SPEC: Lazy<Value> = Lazy::new(|| {
    json!({
        "type": "function",
        "function": {
            "name": NAME,
            "description": DESCRIPTION,
            "parameters": {
                "type": "object",
                "properties": {
                    "message": {
                        "type": "string",
                        "description": "The message for the user. Supports markdown formatting."
                    },
                    "attachments": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Optional file paths (absolute or relative to cwd) to attach. Use for photos, screenshots, diffs, logs, or any file the user should see alongside your message."
                    },
                    "status": {
                        "type": "string",
                        "enum": ["normal", "proactive"],
                        "description": "Use 'proactive' when you're surfacing something the user hasn't asked for and needs to see now — task completion while they're away, a blocker you hit, an unsolicited status update. Use 'normal' when replying to something the user just said."
                    }
                },
                "required": ["message", "status"]
            }
        }
    })
});
