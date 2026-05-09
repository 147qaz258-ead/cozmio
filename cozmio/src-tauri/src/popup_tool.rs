use serde::Deserialize;

const TOOL_OPEN: &str = "<cozmio_tool_call>";
const TOOL_CLOSE: &str = "</cozmio_tool_call>";
const REQUEST_USER_ATTENTION: &str = "request_user_attention";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PopupToolRequest {
    pub message: String,
    pub raw_tool_call: String,
}

#[derive(Debug, Deserialize)]
struct RawToolCall {
    tool: String,
    message: Option<String>,
}

pub fn parse_request_user_attention(output: &str) -> Result<Option<PopupToolRequest>, String> {
    let Some(start) = output.find(TOOL_OPEN) else {
        return Ok(None);
    };
    let body_start = start + TOOL_OPEN.len();
    let Some(relative_end) = output[body_start..].find(TOOL_CLOSE) else {
        return Err("tool call close marker missing".to_string());
    };
    let body_end = body_start + relative_end;
    let raw_tool_call = output[body_start..body_end].trim();
    let tool_call: RawToolCall = serde_json::from_str(raw_tool_call)
        .map_err(|error| format!("invalid tool JSON: {error}"))?;

    if tool_call.tool != REQUEST_USER_ATTENTION {
        return Ok(None);
    }

    let message = tool_call.message.unwrap_or_default().trim().to_string();
    if message.is_empty() {
        return Err("request_user_attention message is empty".to_string());
    }

    Ok(Some(PopupToolRequest {
        message,
        raw_tool_call: raw_tool_call.to_string(),
    }))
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
}
