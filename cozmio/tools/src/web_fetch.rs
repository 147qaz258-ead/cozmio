//! `web_fetch` tool: fetch URL text with provenance.

use once_cell::sync::Lazy;
use serde_json::Value;
use std::time::Instant;

use super::tool_result_storage::{
    build_persisted_reference, persist_tool_result, should_persist_result, ToolResultProvenance,
    MAX_INLINE_RESULT_CHARS,
};
use super::{ToolCapability, ToolContext, ToolDef, ToolError, ToolExecutionKind};

#[path = "web_fetch/handler.rs"]
pub mod handler;
#[path = "web_fetch/prompt.rs"]
pub mod prompt;

const DEFAULT_TIMEOUT_MS: u64 = 30_000;
const MAX_TIMEOUT_MS: u64 = 120_000;
const MAX_INLINE_WEB_CHARS: usize = 50_000;

#[derive(Debug, Clone, serde::Serialize)]
pub struct WebFetchResult {
    pub ok: bool,
    pub status: String,
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub final_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    pub content: String,
    pub duration_ms: u128,
    pub truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub persisted_output: Option<String>,
    pub provenance: ToolResultProvenance,
}

pub async fn tool_web_fetch(
    ctx: &ToolContext,
    url: &str,
    prompt: Option<&str>,
    timeout_ms: Option<u64>,
) -> Result<WebFetchResult, ToolError> {
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err(ToolError::new(
            "invalid_argument",
            "url must start with http:// or https://",
        ));
    }

    let timeout_ms = timeout_ms
        .unwrap_or(DEFAULT_TIMEOUT_MS)
        .clamp(1_000, MAX_TIMEOUT_MS);
    let http = reqwest::Client::builder()
        .no_proxy()
        .timeout(std::time::Duration::from_millis(timeout_ms))
        .redirect(reqwest::redirect::Policy::limited(5))
        .build()
        .map_err(|e| ToolError::new("client_failed", e.to_string()))?;

    let started = Instant::now();
    let response = match http.get(url).send().await {
        Ok(response) => response,
        Err(e) => {
            return Ok(WebFetchResult {
                ok: false,
                status: "error".to_string(),
                url: url.to_string(),
                final_url: None,
                content_type: None,
                prompt: prompt.map(ToString::to_string),
                content: e.to_string(),
                duration_ms: started.elapsed().as_millis(),
                truncated: false,
                persisted_output: None,
                provenance: ToolResultProvenance::new("web_fetch", url, "url"),
            });
        }
    };

    let final_url = response.url().to_string();
    let status_code = response.status().as_u16();
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(ToString::to_string);
    let is_success = response.status().is_success();
    let raw = response
        .text()
        .await
        .map_err(|e| ToolError::new("read_failed", e.to_string()))?;
    let mut content = if content_type
        .as_deref()
        .unwrap_or("")
        .to_ascii_lowercase()
        .contains("html")
    {
        html_to_text(&raw)
    } else {
        raw
    };

    let mut provenance =
        ToolResultProvenance::new("web_fetch", url, "url").with_resolved_ref(final_url.clone());
    let mut persisted_output = None;
    let mut truncated = false;
    if should_persist_result(content.chars().count(), "web_fetch") {
        let persisted = persist_tool_result(&ctx.data_dir, "web_fetch", 0, "web_fetch", &content)
            .map_err(|e| ToolError::new("persist_failed", e))?;
        provenance = provenance.with_truncation(content.len(), persisted.persisted_path.clone());
        persisted_output = Some(build_persisted_reference(&persisted));
        content = clip_chars(&content, MAX_INLINE_WEB_CHARS.min(MAX_INLINE_RESULT_CHARS));
        truncated = true;
    } else if content.chars().count() > MAX_INLINE_WEB_CHARS {
        content = clip_chars(&content, MAX_INLINE_WEB_CHARS);
        truncated = true;
        provenance.truncated = true;
        provenance.original_size = Some(content.len());
    }

    Ok(WebFetchResult {
        ok: is_success,
        status: if is_success {
            "ok".to_string()
        } else {
            format!("http_{status_code}")
        },
        url: url.to_string(),
        final_url: Some(final_url),
        content_type,
        prompt: prompt.map(ToString::to_string),
        content,
        duration_ms: started.elapsed().as_millis(),
        truncated,
        persisted_output,
        provenance,
    })
}

fn html_to_text(input: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    let mut entity = String::new();
    let mut in_entity = false;

    for ch in input.chars() {
        if in_entity {
            if ch == ';' {
                out.push_str(match entity.as_str() {
                    "amp" => "&",
                    "lt" => "<",
                    "gt" => ">",
                    "quot" => "\"",
                    "apos" => "'",
                    "nbsp" => " ",
                    _ => "",
                });
                entity.clear();
                in_entity = false;
            } else if entity.len() < 16 {
                entity.push(ch);
            } else {
                entity.clear();
                in_entity = false;
            }
            continue;
        }
        match ch {
            '<' => {
                in_tag = true;
                out.push('\n');
            }
            '>' => in_tag = false,
            '&' if !in_tag => {
                entity.clear();
                in_entity = true;
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }

    collapse_blank_lines(&out)
}

fn collapse_blank_lines(input: &str) -> String {
    let mut out = String::new();
    let mut previous_blank = false;
    for line in input.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if !previous_blank {
                out.push('\n');
            }
            previous_blank = true;
        } else {
            out.push_str(trimmed);
            out.push('\n');
            previous_blank = false;
        }
    }
    out
}

fn clip_chars(input: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (idx, ch) in input.chars().enumerate() {
        if idx >= max_chars {
            out.push_str("\n...<truncated>");
            break;
        }
        out.push(ch);
    }
    out
}

pub struct WebFetchTool;

impl ToolDef for WebFetchTool {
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

    fn is_concurrency_safe(&self) -> bool {
        true
    }

    fn execute(&self, _ctx: &ToolContext, _args: &Value) -> Result<Value, ToolError> {
        Err(ToolError::new(
            "unsupported_execution",
            "web_fetch executes through the async HTTP handler",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::routing::get;
    use axum::Router;

    fn ctx() -> (tempfile::TempDir, ToolContext) {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path().to_path_buf();
        std::fs::create_dir_all(data_dir.join("memory")).unwrap();
        std::fs::create_dir_all(data_dir.join("state").join("world")).unwrap();
        (tmp, ToolContext::new(data_dir))
    }

    async fn spawn_mock(router: Router) -> (String, tokio::sync::oneshot::Sender<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
        tokio::spawn(async move {
            axum::serve(listener, router)
                .with_graceful_shutdown(async {
                    let _ = shutdown_rx.await;
                })
                .await
                .ok();
        });
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        (format!("http://{addr}"), shutdown_tx)
    }

    #[tokio::test]
    async fn web_fetch_markdown() {
        let (_tmp, ctx) = ctx();
        let app = Router::new().route(
            "/",
            get(|| async {
                (
                    [("content-type", "text/html; charset=utf-8")],
                    "<html><body><h1>Hello</h1><p>A &amp; B</p></body></html>",
                )
            }),
        );
        let (base_url, shutdown) = spawn_mock(app).await;

        let result = tool_web_fetch(&ctx, &base_url, Some("read"), Some(10_000))
            .await
            .unwrap();
        let _ = shutdown.send(());

        assert!(result.ok);
        assert!(result.content.contains("Hello"));
        assert!(result.content.contains("A & B"));
        assert_eq!(result.provenance.source_kind, "url");
    }

    #[tokio::test]
    async fn web_fetch_rejects_non_http_url() {
        let (_tmp, ctx) = ctx();
        let err = tool_web_fetch(&ctx, "file:///etc/passwd", None, Some(10_000))
            .await
            .unwrap_err();
        assert_eq!(err.error_kind, "invalid_argument");
    }
}
