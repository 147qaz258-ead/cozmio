//! HTTP client for the 5 screen-memory tools.
//!
//! Reads token from `<data_dir>/cozmio/api_token` and endpoint from
//! `<data_dir>/cozmio/api_endpoint`. All non-whitelisted tool names are
//! rejected before any HTTP request is sent.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const ALLOWED_TOOLS: &[&str] = &[
    "search_ocr",
    "list_segments",
    "read_segment",
    "get_screenshot",
    "get_neighbors",
    "read_memory",   // Curator read-only API shared with Recall
    "grep_memory",   // Curator read-only API shared with Recall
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
            .timeout(Duration::from_secs(30))
            .build()
            .expect("build reqwest client");
        Self { base_url, token, data_dir, http }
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
    /// Returns ToolResponse with ok flag, body, optional image_bytes (only get_screenshot).
    pub async fn call(
        &mut self,
        tool_name: &str,
        args: &serde_json::Value,
    ) -> ToolResponse {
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

        let max_retries: u32 = if tool_name == "get_screenshot" { 0 } else { 2 };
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
                        if let Ok(t) = std::fs::read_to_string(
                            self.data_dir.join("cozmio").join("api_token"),
                        ) {
                            self.token = t.trim().to_string();
                        }
                        continue;
                    }

                    if tool_name == "get_screenshot" && status.is_success() {
                        let bytes = resp.bytes().await.unwrap_or_default().to_vec();
                        let frame_id = args.get("frame_id").cloned().unwrap_or_default();
                        return ToolResponse {
                            ok: true,
                            body: serde_json::json!({"frame_id": frame_id}),
                            image_bytes: Some(bytes),
                            duration_ms,
                            retry_count,
                            error: None,
                        };
                    }

                    let is_5xx = status.is_server_error();
                    let body: serde_json::Value = resp
                        .json()
                        .await
                        .unwrap_or(serde_json::json!({"error": "parse_failed"}));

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

                    let ok = status.is_success();
                    let error = if !ok {
                        body.get("error")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string())
                            .or_else(|| Some(format!("http_status_{}", status.as_u16())))
                    } else {
                        None
                    };
                    return ToolResponse {
                        ok,
                        body,
                        image_bytes: None,
                        duration_ms,
                        retry_count,
                        error,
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
            "http://127.0.0.1:1".to_string(),  // never reached for whitelist test
            "tok".to_string(),
            std::env::temp_dir(),
        )
    }

    #[tokio::test]
    async fn whitelist_rejects_unknown_tool_without_http_call() {
        let mut c = fake_client();
        let resp = c
            .call("delete_everything", &serde_json::json!({}))
            .await;
        assert!(!resp.ok);
        assert_eq!(resp.duration_ms, 0, "no HTTP issued so duration is 0");
        assert_eq!(resp.retry_count, 0);
        assert!(
            resp.error.as_deref().unwrap_or("").contains("tool_not_in_whitelist"),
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
                resp.error.as_deref().unwrap_or("").contains("tool_not_in_whitelist") == false,
                "tool {} must not be rejected by whitelist",
                name
            );
        }
    }

    #[test]
    fn build_query_string_orders_keys_and_encodes() {
        let args = serde_json::json!({"query": "7B 量化", "limit": 10});
        let qs = build_query_string(&args);
        // Two known fragments must appear (BTreeMap order preserves limit before query).
        assert!(qs.contains("limit=10"), "limit fragment present, got: {}", qs);
        assert!(qs.contains("query=7B%20"), "query is percent-encoded, got: {}", qs);
    }

    #[test]
    fn build_query_string_empty_for_non_object() {
        assert_eq!(build_query_string(&serde_json::json!(null)), "");
        assert_eq!(build_query_string(&serde_json::json!([1,2,3])), "");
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
}
