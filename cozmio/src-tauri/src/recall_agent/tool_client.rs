//! HTTP client for the 4 recall agent tools.
//!
//! Reads token from `<data_dir>/cozmio/api_token` and endpoint from
//! `<data_dir>/cozmio/api_endpoint`. All non-whitelisted tool names are
//! rejected before any HTTP request is sent.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const ALLOWED_TOOLS: &[&str] = &[
    // Screen memory (collapsed from 5 tools 2026-05-25)
    "grep_screen",
    "read_screen",
    // Long-term memory (Curator read-only API shared with Recall)
    "grep_memory",
    "read_memory",
    // Claude-Code-style放权 tools (added 2026-05-27, plan
    // projection-bootstrap-now-md-plan.md RP-2). The legacy 4 above stay
    // listed during the transition; a follow-up plan removes them once
    // the new surface stabilizes.
    "read",
    "grep",
    "glob",
];

#[derive(Debug)]
pub struct ToolResponse {
    pub ok: bool,
    pub body: serde_json::Value,
    pub image_bytes: Option<Vec<u8>>,
    pub duration_ms: u32,
    pub retry_count: u32,
    pub error: Option<String>,
}

pub struct RecallToolClient {
    base_url: String,
    token: String,
    data_dir: PathBuf,
    http: reqwest::Client,
}

impl RecallToolClient {
    /// Construct with an explicit base_url (used by tests to point at a mock server).
    pub fn with_base_url(base_url: String, token: String, data_dir: PathBuf) -> Self {
        let http = reqwest::Client::builder()
            // The recall_agent always talks to a 127.0.0.1 endpoint. On Windows
            // hosts with a local HTTP proxy (Clash, V2Ray, corporate proxy),
            // reqwest's default proxy detection routes loopback requests
            // through that proxy and the proxy synthesizes 5xx because it can
            // not reach the (already-local) target. See
            // `fact_stream::client::build_http_client` for the same fix.
            .no_proxy()
            .timeout(Duration::from_secs(30))
            .build()
            .expect("build reqwest client");
        Self {
            base_url,
            token,
            data_dir,
            http,
        }
    }

    /// Read the live endpoint + token from data_dir/cozmio/.
    pub fn new(data_dir: &Path) -> Result<Self, String> {
        let cozmio_dir = data_dir.join("cozmio");
        let endpoint = std::fs::read_to_string(cozmio_dir.join("api_endpoint"))
            .map_err(|e| format!("api_endpoint not readable: {}", e))?;
        let base_url = format!("http://{}", endpoint.trim());
        let token = std::fs::read_to_string(cozmio_dir.join("api_token"))
            .map_err(|e| format!("api_token not readable: {}", e))?
            .trim()
            .to_string();
        Ok(Self::with_base_url(base_url, token, data_dir.to_path_buf()))
    }

    /// Execute a tool call. Whitelist-checked. Retries 5xx/network errors up to 2 times.
    /// Returns ToolResponse with ok flag and JSON body. (read_screen with
    /// `with_image=true` carries the image as `image_base64` inside the JSON
    /// body — there is no separate bytes path any more.)
    pub async fn call(&mut self, tool_name: &str, args: &serde_json::Value) -> ToolResponse {
        if !ALLOWED_TOOLS.contains(&tool_name) {
            return ToolResponse {
                ok: false,
                body: serde_json::json!({"error": "tool_not_in_whitelist"}),
                image_bytes: None,
                duration_ms: 0,
                retry_count: 0,
                error: Some(format!("tool_not_in_whitelist: {}", tool_name)),
            };
        }

        let qs = build_query_string(args);
        let url = if qs.is_empty() {
            format!("{}/tools/{}", self.base_url, tool_name)
        } else {
            format!("{}/tools/{}?{}", self.base_url, tool_name, qs)
        };

        let max_retries: u32 = 2;
        let mut retry_count: u32 = 0;
        let mut token_reread_attempted = false;
        let t0 = Instant::now();

        loop {
            let send_result = self
                .http
                .get(&url)
                .header("Authorization", format!("Bearer {}", self.token))
                .send()
                .await;

            match send_result {
                Ok(resp) => {
                    let status = resp.status();
                    let duration_ms = t0.elapsed().as_millis() as u32;

                    if status.as_u16() == 401 && !token_reread_attempted {
                        token_reread_attempted = true;
                        if let Ok(t) =
                            std::fs::read_to_string(self.data_dir.join("cozmio").join("api_token"))
                        {
                            self.token = t.trim().to_string();
                        }
                        continue;
                    }

                    let status_code = status.as_u16();
                    let is_success = status.is_success();
                    let is_5xx = status.is_server_error();

                    // Read raw bytes first so we can surface the body excerpt
                    // even when it isn't JSON (proxy HTML, axum's plain-text
                    // query-deserialization errors, empty bodies, etc.).
                    let raw_bytes = resp.bytes().await.unwrap_or_default();
                    let parsed: Result<serde_json::Value, serde_json::Error> =
                        serde_json::from_slice(&raw_bytes);

                    if is_5xx && retry_count < max_retries {
                        let backoff = if retry_count == 0 {
                            Duration::from_millis(500)
                        } else {
                            Duration::from_millis(2000)
                        };
                        retry_count += 1;
                        tokio::time::sleep(backoff).await;
                        continue;
                    }

                    if is_success {
                        match parsed {
                            Ok(body) => {
                                return ToolResponse {
                                    ok: true,
                                    body,
                                    image_bytes: None,
                                    duration_ms,
                                    retry_count,
                                    error: None,
                                };
                            }
                            Err(e) => {
                                // 2xx but body wasn't JSON — surface the parse
                                // error and a clipped raw-body excerpt so the
                                // model and trace can both see what came back.
                                let excerpt = body_excerpt(&raw_bytes, 500);
                                let err_msg = format!(
                                    "parse_failed: {}: body={}",
                                    clip_str(&e.to_string(), 200),
                                    excerpt
                                );
                                return ToolResponse {
                                    ok: false,
                                    body: serde_json::json!({
                                        "error": "parse_failed",
                                        "raw_body": excerpt,
                                    }),
                                    image_bytes: None,
                                    duration_ms,
                                    retry_count,
                                    error: Some(err_msg),
                                };
                            }
                        }
                    }

                    // Non-2xx: tell the model what status came back, plus the
                    // server's structured error fields when available, plus a
                    // raw-body excerpt as a last resort for non-JSON bodies.
                    let (body, err_msg) = match parsed {
                        Ok(body) => {
                            let server_err =
                                body.get("error").and_then(|v| v.as_str()).unwrap_or("");
                            let server_detail =
                                body.get("detail").and_then(|v| v.as_str()).unwrap_or("");
                            let mut msg = format!("http_{}", status_code);
                            if !server_err.is_empty() {
                                msg.push_str(": ");
                                msg.push_str(server_err);
                            }
                            if !server_detail.is_empty() {
                                msg.push_str(": ");
                                msg.push_str(server_detail);
                            }
                            (body, msg)
                        }
                        Err(_) => {
                            let excerpt = body_excerpt(&raw_bytes, 500);
                            let msg = if excerpt.is_empty() {
                                format!("http_{}", status_code)
                            } else {
                                format!("http_{}: {}", status_code, excerpt)
                            };
                            (
                                serde_json::json!({
                                    "error": format!("http_{}", status_code),
                                    "raw_body": excerpt,
                                }),
                                msg,
                            )
                        }
                    };
                    return ToolResponse {
                        ok: false,
                        body,
                        image_bytes: None,
                        duration_ms,
                        retry_count,
                        error: Some(err_msg),
                    };
                }
                Err(e) => {
                    if retry_count < max_retries {
                        let backoff = if retry_count == 0 {
                            Duration::from_millis(500)
                        } else {
                            Duration::from_millis(2000)
                        };
                        retry_count += 1;
                        tokio::time::sleep(backoff).await;
                        continue;
                    }
                    return ToolResponse {
                        ok: false,
                        body: serde_json::json!({"error": "network_error"}),
                        image_bytes: None,
                        duration_ms: t0.elapsed().as_millis() as u32,
                        retry_count,
                        error: Some(e.to_string()),
                    };
                }
            }
        }
    }
}

fn build_query_string(args: &serde_json::Value) -> String {
    let Some(map) = args.as_object() else {
        return String::new();
    };
    map.iter()
        .map(|(k, v)| {
            let value_str = match v {
                serde_json::Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            format!("{}={}", k, urlencode(&value_str))
        })
        .collect::<Vec<_>>()
        .join("&")
}

/// Clip a UTF-8 string to at most `max_chars` characters (not bytes), preserving
/// codepoint boundaries so error strings containing non-ASCII don't panic.
fn clip_str(s: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i >= max_chars {
            out.push_str("...");
            break;
        }
        out.push(ch);
    }
    out
}

/// Build a human-readable excerpt of an HTTP response body, clipped to
/// `max_chars`. Bytes that aren't valid UTF-8 are replaced with U+FFFD.
fn body_excerpt(bytes: &[u8], max_chars: usize) -> String {
    let s = String::from_utf8_lossy(bytes);
    clip_str(s.trim(), max_chars)
}

fn urlencode(s: &str) -> String {
    // Minimal percent-encoding for typical query values (Chinese keywords incl).
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_client() -> RecallToolClient {
        RecallToolClient::with_base_url(
            "http://127.0.0.1:1".to_string(), // never reached for whitelist test
            "tok".to_string(),
            std::env::temp_dir(),
        )
    }

    #[tokio::test]
    async fn whitelist_rejects_unknown_tool_without_http_call() {
        let mut c = fake_client();
        let resp = c.call("delete_everything", &serde_json::json!({})).await;
        assert!(!resp.ok);
        assert_eq!(resp.duration_ms, 0, "no HTTP issued so duration is 0");
        assert_eq!(resp.retry_count, 0);
        assert!(
            resp.error
                .as_deref()
                .unwrap_or("")
                .contains("tool_not_in_whitelist"),
            "error must mention whitelist, got: {:?}",
            resp.error
        );
    }

    #[tokio::test]
    async fn whitelist_accepts_all_known_tools() {
        for name in ALLOWED_TOOLS {
            let mut c = RecallToolClient::with_base_url(
                "http://127.0.0.1:1".to_string(),
                "tok".to_string(),
                std::env::temp_dir(),
            );
            let resp = c.call(name, &serde_json::json!({})).await;
            assert!(
                resp.error
                    .as_deref()
                    .unwrap_or("")
                    .contains("tool_not_in_whitelist")
                    == false,
                "tool {} must not be rejected by whitelist",
                name
            );
        }
    }

    /// RP-2 (2026-05-25 plan §3.4): the 5 collapsed legacy tool names
    /// must be hard-rejected by the whitelist with `ok=false` and
    /// `error="tool_not_in_whitelist"`. No HTTP request fires for them
    /// (duration_ms stays 0). Guards against a future revert that
    /// silently re-adds them.
    #[tokio::test]
    async fn tool_client_rejects_old_tools() {
        let legacy = [
            "search_ocr",
            "list_segments",
            "read_segment",
            "get_screenshot",
            "get_neighbors",
        ];
        for name in legacy.iter() {
            let mut c = RecallToolClient::with_base_url(
                "http://127.0.0.1:1".to_string(),
                "tok".to_string(),
                std::env::temp_dir(),
            );
            let resp = c.call(name, &serde_json::json!({})).await;
            assert!(!resp.ok, "legacy tool {} must be rejected", name);
            assert_eq!(
                resp.duration_ms, 0,
                "legacy tool {} must not even open an HTTP connection",
                name
            );
            let err = resp.error.as_deref().unwrap_or("");
            assert!(
                err.contains("tool_not_in_whitelist"),
                "legacy tool {} must report tool_not_in_whitelist, got: {:?}",
                name,
                resp.error
            );
        }
    }

    #[test]
    fn build_query_string_orders_keys_and_encodes() {
        let args = serde_json::json!({"query": "7B 量化", "limit": 10});
        let qs = build_query_string(&args);
        // Two known fragments must appear (BTreeMap order preserves limit before query).
        assert!(
            qs.contains("limit=10"),
            "limit fragment present, got: {}",
            qs
        );
        assert!(
            qs.contains("query=7B%20"),
            "query is percent-encoded, got: {}",
            qs
        );
    }

    #[test]
    fn build_query_string_empty_for_non_object() {
        assert_eq!(build_query_string(&serde_json::json!(null)), "");
        assert_eq!(build_query_string(&serde_json::json!([1, 2, 3])), "");
    }

    #[test]
    fn new_returns_err_when_files_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let r = RecallToolClient::new(tmp.path());
        assert!(r.is_err());
    }

    #[test]
    fn new_succeeds_with_files_present() {
        let tmp = tempfile::tempdir().unwrap();
        let cozmio_dir = tmp.path().join("cozmio");
        std::fs::create_dir_all(&cozmio_dir).unwrap();
        std::fs::write(cozmio_dir.join("api_endpoint"), "127.0.0.1:9876").unwrap();
        std::fs::write(cozmio_dir.join("api_token"), "deadbeef").unwrap();
        let r = RecallToolClient::new(tmp.path());
        assert!(r.is_ok());
        let c = r.unwrap();
        assert!(c.base_url.starts_with("http://127.0.0.1"));
        assert_eq!(c.token, "deadbeef");
    }

    // ------------------------------------------------------------------------
    // Mock-server tests for the call() outcome surface.
    //
    // These cover the bug where any non-2xx response (or any 2xx with a
    // non-JSON body) collapsed to err="parse_failed", hiding both the HTTP
    // status code and the server-provided error/detail from the model.
    // The pattern mirrors fact_stream::client::tests — bind on 127.0.0.1:0,
    // serve a single handler, drive the client, then shut down.
    // ------------------------------------------------------------------------

    use axum::http::StatusCode as AxStatus;
    use axum::routing::get as ax_get;
    use axum::{Json as AxJson, Router};
    use serde_json::json;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;

    /// Spawn an axum mock on 127.0.0.1:0 with the supplied router and return
    /// (port, shutdown_tx). The caller drops the runtime to terminate.
    async fn spawn_mock(router: Router) -> (u16, tokio::sync::oneshot::Sender<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
        tokio::spawn(async move {
            axum::serve(listener, router)
                .with_graceful_shutdown(async {
                    let _ = shutdown_rx.await;
                })
                .await
                .ok();
        });
        // Brief delay so the listener is ready before the first request.
        tokio::time::sleep(Duration::from_millis(50)).await;
        (port, shutdown_tx)
    }

    /// Mock returns 400 + the same JSON shape the real handler emits for
    /// validation errors. Client must surface http_400 + error + detail
    /// instead of the historic opaque "parse_failed".
    #[tokio::test]
    async fn read_screen_non_2xx_surfaces_status_and_server_error() {
        let hits = Arc::new(AtomicU32::new(0));
        let hits_for_route = hits.clone();

        let app = Router::new().route(
            "/tools/read_screen",
            ax_get(move || {
                let hits = hits_for_route.clone();
                async move {
                    hits.fetch_add(1, Ordering::SeqCst);
                    (
                        AxStatus::BAD_REQUEST,
                        AxJson(json!({
                            "error": "exactly_one_required",
                            "detail": "exactly one of frame_id or segment_id is required"
                        })),
                    )
                }
            }),
        );

        let (port, shutdown) = spawn_mock(app).await;
        let mut client = RecallToolClient::with_base_url(
            format!("http://127.0.0.1:{port}"),
            "tok".into(),
            std::env::temp_dir(),
        );

        let resp = client.call("read_screen", &json!({})).await;

        let _ = shutdown.send(());

        assert!(!resp.ok, "non-2xx must mark ok=false");
        assert_eq!(hits.load(Ordering::SeqCst), 1, "request must reach mock");
        let err = resp.error.as_deref().unwrap_or("");
        assert!(
            err.contains("http_400"),
            "error must surface the HTTP status, got: {err}"
        );
        assert!(
            err.contains("exactly_one_required"),
            "error must surface the server's error field, got: {err}"
        );
        assert!(
            err.contains("exactly one of frame_id or segment_id is required"),
            "error must surface the server's detail field, got: {err}"
        );
        assert!(
            !err.starts_with("parse_failed"),
            "non-2xx must NOT be reported as parse_failed, got: {err}"
        );
    }

    /// Mock returns 200 + the exact JSON shape the real read_screen handler
    /// produces (frame mode). Client must mark ok=true and pass through.
    #[tokio::test]
    async fn read_screen_2xx_parses_real_response_shape() {
        let app = Router::new().route(
            "/tools/read_screen",
            ax_get(|| async {
                AxJson(json!({
                    "frame_id": "01HXMOCK01",
                    "ts_ms": 1_700_000_000_000_i64,
                    "process": "code.exe",
                    "window_title": "reactor.rs - VS Code",
                    "ocr_full_text": "alpha\nbeta",
                    "image_base64": null,
                }))
            }),
        );

        let (port, shutdown) = spawn_mock(app).await;
        let mut client = RecallToolClient::with_base_url(
            format!("http://127.0.0.1:{port}"),
            "tok".into(),
            std::env::temp_dir(),
        );

        let resp = client
            .call("read_screen", &json!({"frame_id": "01HXMOCK01"}))
            .await;

        let _ = shutdown.send(());

        assert!(resp.ok, "2xx must mark ok=true, error={:?}", resp.error);
        assert!(resp.error.is_none());
        assert_eq!(resp.body["frame_id"], "01HXMOCK01");
        assert_eq!(resp.body["process"], "code.exe");
        assert_eq!(resp.body["ocr_full_text"], "alpha\nbeta");
    }

    /// Mock returns 200 with a non-JSON body (e.g. an HTML page from a
    /// misconfigured local proxy). Client must report parse_failed AND
    /// include the body excerpt so the divergence is debuggable.
    #[tokio::test]
    async fn read_screen_2xx_with_non_json_body_reports_parse_failed_with_excerpt() {
        let app = Router::new().route(
            "/tools/read_screen",
            ax_get(|| async {
                (
                    AxStatus::OK,
                    [("content-type", "text/html")],
                    "<html>not json at all</html>",
                )
            }),
        );

        let (port, shutdown) = spawn_mock(app).await;
        let mut client = RecallToolClient::with_base_url(
            format!("http://127.0.0.1:{port}"),
            "tok".into(),
            std::env::temp_dir(),
        );

        let resp = client
            .call("read_screen", &json!({"frame_id": "01HX"}))
            .await;

        let _ = shutdown.send(());

        assert!(!resp.ok);
        let err = resp.error.as_deref().unwrap_or("");
        assert!(
            err.starts_with("parse_failed:"),
            "2xx + non-JSON must be parse_failed, got: {err}"
        );
        assert!(
            err.contains("not json at all"),
            "parse_failed error must include body excerpt, got: {err}"
        );
    }

    #[test]
    fn clip_str_clips_unicode_safely() {
        // Non-ASCII chars must not panic on byte-boundary slicing.
        let s = "中文测试字符串非常长".repeat(50);
        let clipped = clip_str(&s, 5);
        // 5 chars of "中文测试字" plus the "..." marker
        assert_eq!(clipped, "中文测试字...");
    }

    #[test]
    fn body_excerpt_handles_invalid_utf8() {
        let bytes = vec![b'h', b'i', 0xFF, 0xFE];
        let out = body_excerpt(&bytes, 100);
        // Should not panic; replacement char appears for the invalid bytes.
        assert!(out.starts_with("hi"));
    }
}
