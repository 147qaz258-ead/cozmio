//! `WebSearch` tool: searches the web via external API.
//!
//! Reads `web_search` configuration from `{data_dir}/cozmio.json` and
//! calls either Tavily or Serper API. Supported config shape:
//!
//! ```json
//! {
//!   "web_search": {
//!     "provider": "tavily",
//!     "api_key": "tvly-..."
//!   }
//! }
//! ```

use std::fs;

use once_cell::sync::Lazy;
use serde_json::Value;

use crate::tool_def::{ToolCapability, ToolDef, ToolExecutionKind};
use crate::{ToolContext, ToolError};

#[path = "prompt.rs"]
pub mod prompt;

/// Read cozmio.json, returning an empty JSON object if it does not exist.
fn read_config(data_dir: &std::path::Path) -> Result<Value, ToolError> {
    let path = data_dir.join("cozmio.json");
    if !path.exists() {
        return Ok(serde_json::json!({}));
    }
    let content = fs::read_to_string(&path).map_err(|e| {
        ToolError::new(
            "config_read_failed",
            format!("Failed to read cozmio.json: {}", e),
        )
    })?;
    serde_json::from_str(&content).map_err(|e| {
        ToolError::new(
            "config_parse_failed",
            format!("Failed to parse cozmio.json: {}", e),
        )
    })
}

/// Extract the `web_search` sub-object from config.
fn web_search_config(config: &Value) -> Option<&Value> {
    config.get("web_search")
}

/// Call the Tavily search API.
fn search_tavily(
    api_key: &str,
    query: &str,
    allowed_domains: Option<&Vec<String>>,
    blocked_domains: Option<&Vec<String>>,
) -> Result<Value, ToolError> {
    let mut body = serde_json::json!({
        "api_key": api_key,
        "query": query,
        "include_answer": false,
    });
    if let Some(domains) = allowed_domains {
        body["include_domains"] = serde_json::json!(domains);
    }
    if let Some(domains) = blocked_domains {
        body["exclude_domains"] = serde_json::json!(domains);
    }

    let client = reqwest::blocking::Client::new();
    let resp = client
        .post("https://api.tavily.com/search")
        .json(&body)
        .send()
        .map_err(|e| ToolError::new("api_error", format!("Tavily request failed: {}", e)))?;

    if !resp.status().is_success() {
        let status = resp.status().as_u16();
        let text = resp.text().unwrap_or_default();
        return Err(ToolError::new(
            "api_error",
            format!("Tavily API returned HTTP {}: {}", status, text),
        ));
    }

    resp.json::<Value>().map_err(|e| {
        ToolError::new(
            "api_error",
            format!("Failed to parse Tavily response: {}", e),
        )
    })
}

/// Call the Serper search API.
fn search_serper(
    api_key: &str,
    query: &str,
    allowed_domains: Option<&Vec<String>>,
    blocked_domains: Option<&Vec<String>>,
) -> Result<Value, ToolError> {
    let mut body = serde_json::json!({
        "q": query,
    });
    if let Some(domains) = allowed_domains {
        body["includeDomains"] = serde_json::json!(domains);
    }
    if let Some(domains) = blocked_domains {
        body["excludeDomains"] = serde_json::json!(domains);
    }

    let client = reqwest::blocking::Client::new();
    let resp = client
        .post("https://google.serper.dev/search")
        .header("X-API-KEY", api_key)
        .json(&body)
        .send()
        .map_err(|e| ToolError::new("api_error", format!("Serper request failed: {}", e)))?;

    if !resp.status().is_success() {
        let status = resp.status().as_u16();
        let text = resp.text().unwrap_or_default();
        return Err(ToolError::new(
            "api_error",
            format!("Serper API returned HTTP {}: {}", status, text),
        ));
    }

    resp.json::<Value>().map_err(|e| {
        ToolError::new(
            "api_error",
            format!("Failed to parse Serper response: {}", e),
        )
    })
}

pub struct WebSearchTool;

impl ToolDef for WebSearchTool {
    fn name(&self) -> &'static str {
        prompt::NAME
    }

    fn description(&self) -> &'static str {
        prompt::DESCRIPTION
    }

    fn spec(&self) -> &'static Lazy<Value> {
        &prompt::SPEC
    }

    fn execution(&self) -> ToolExecutionKind {
        ToolExecutionKind::Http
    }

    fn capability(&self) -> ToolCapability {
        ToolCapability::Read
    }

    fn model_visible(&self) -> bool {
        false
    }

    fn is_concurrency_safe(&self) -> bool {
        true
    }

    fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<Value, ToolError> {
        let query = args
            .get("query")
            .and_then(|v| v.as_str())
            .ok_or_else(|| ToolError::new("invalid_argument", "query is required"))?;

        if query.len() < 2 {
            return Err(ToolError::new(
                "invalid_argument",
                "query must be at least 2 characters",
            ));
        }

        let allowed_domains: Option<Vec<String>> = args
            .get("allowed_domains")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            });

        let blocked_domains: Option<Vec<String>> = args
            .get("blocked_domains")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            });

        let config = read_config(&ctx.data_dir)?;
        let ws_config = web_search_config(&config).ok_or_else(|| {
            ToolError::new(
                "not_configured",
                "web_search_not_configured: add web_search.api_key to cozmio.json",
            )
        })?;

        let provider = ws_config
            .get("provider")
            .and_then(|v| v.as_str())
            .unwrap_or("tavily");

        let api_key = ws_config
            .get("api_key")
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                ToolError::new(
                    "not_configured",
                    "web_search_not_configured: add web_search.api_key to cozmio.json",
                )
            })?;

        if api_key.is_empty() {
            return Err(ToolError::new(
                "not_configured",
                "web_search_not_configured: web_search.api_key is empty in cozmio.json",
            ));
        }

        match provider {
            "tavily" => search_tavily(
                api_key,
                query,
                allowed_domains.as_ref(),
                blocked_domains.as_ref(),
            ),
            "serper" => search_serper(
                api_key,
                query,
                allowed_domains.as_ref(),
                blocked_domains.as_ref(),
            ),
            other => Err(ToolError::new(
                "not_configured",
                format!(
                    "unknown web_search provider: '{}'; supported: tavily, serper",
                    other
                ),
            )),
        }
    }
}
