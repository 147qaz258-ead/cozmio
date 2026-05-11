use serde::Deserialize;

const TOOL_OPEN: &str = "<cozmio_tool_call>";
const TOOL_CLOSE: &str = "</cozmio_tool_call>";
const REQUEST_USER_ATTENTION: &str = "request_user_attention";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PopupToolRequest {
    pub message: String,
    pub raw_tool_call: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PopupToolInspection {
    NoMarker,
    Malformed { reason: String },
    UnsupportedTool { raw_tool_call: String },
    EmptyMessage,
    Request(PopupToolRequest),
}

#[derive(Debug, Deserialize)]
struct RawToolCall {
    tool: String,
    message: Option<String>,
}

pub fn inspect_request_user_attention(output: &str) -> PopupToolInspection {
    let Some(start) = output.find(TOOL_OPEN) else {
        return PopupToolInspection::NoMarker;
    };
    let body_start = start + TOOL_OPEN.len();
    let Some(relative_end) = output[body_start..].find(TOOL_CLOSE) else {
        return PopupToolInspection::Malformed {
            reason: "tool call close marker missing".to_string(),
        };
    };
    let body_end = body_start + relative_end;
    let raw_tool_call = output[body_start..body_end].trim();
    let raw_tool_call = strip_markdown_fences(raw_tool_call);
    let tool_call: RawToolCall = match serde_json::from_str(raw_tool_call) {
        Ok(tool_call) => tool_call,
        Err(error) => {
            return PopupToolInspection::Malformed {
                reason: format!("invalid tool JSON: {error}"),
            }
        }
    };

    if tool_call.tool != REQUEST_USER_ATTENTION {
        return PopupToolInspection::UnsupportedTool {
            raw_tool_call: raw_tool_call.to_string(),
        };
    }

    let message = tool_call.message.unwrap_or_default().trim().to_string();
    if message.is_empty() {
        return PopupToolInspection::EmptyMessage;
    }

    PopupToolInspection::Request(PopupToolRequest {
        message,
        raw_tool_call: raw_tool_call.to_string(),
    })
}

pub fn parse_request_user_attention(output: &str) -> Result<Option<PopupToolRequest>, String> {
    match inspect_request_user_attention(output) {
        PopupToolInspection::NoMarker | PopupToolInspection::UnsupportedTool { .. } => Ok(None),
        PopupToolInspection::Malformed { reason } => Err(reason),
        PopupToolInspection::EmptyMessage => {
            Err("request_user_attention message is empty".to_string())
        }
        PopupToolInspection::Request(request) => Ok(Some(request)),
    }
}

fn strip_markdown_fences(input: &str) -> &str {
    let trimmed = input.trim();
    if let Some(stripped) = trimmed.strip_prefix("```json") {
        return stripped.trim().trim_end_matches("```").trim();
    }
    if let Some(stripped) = trimmed.strip_prefix("```") {
        return stripped.trim().trim_end_matches("```").trim();
    }
    trimmed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_request_user_attention_tool_call() {
        let output = r#"观察文本
<cozmio_tool_call>{"tool":"request_user_attention","message":"这里值得确认一下。"}
</cozmio_tool_call>"#;

        let request = parse_request_user_attention(output)
            .expect("tool call should parse")
            .expect("tool call should be admitted");

        assert_eq!(request.message, "这里值得确认一下。");
        assert!(request.raw_tool_call.contains("request_user_attention"));
    }

    #[test]
    fn ordinary_model_text_does_not_request_popup() {
        let output = "普通观察会被记录为经历，但不会请求桌面打扰用户。";

        let request = parse_request_user_attention(output).expect("plain text should parse");

        assert!(request.is_none());
    }

    #[test]
    fn rejects_empty_attention_message() {
        let output = r#"<cozmio_tool_call>{"tool":"request_user_attention","message":"   "}</cozmio_tool_call>"#;

        let err = parse_request_user_attention(output).expect_err("empty message should fail");

        assert!(err.contains("message is empty"));
    }

    #[test]
    fn parses_tool_call_wrapped_in_markdown_fences() {
        let output = r#"<cozmio_tool_call>
```json
{"tool":"request_user_attention","message":"请确认一下。"}
```
</cozmio_tool_call>"#;

        let request = parse_request_user_attention(output)
            .expect("tool call should parse")
            .expect("tool call should be admitted");

        assert_eq!(request.message, "请确认一下。");
    }
}
