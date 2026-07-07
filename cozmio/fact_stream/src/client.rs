use std::path::{Path, PathBuf};

use reqwest::blocking::Client;
use serde::Deserialize;

use super::schema::{TriggerReason, VisualRef, WindowSnapshot};

pub struct FactStreamClient {
    http: Client,
    endpoint: String,
    token: String,
}

#[derive(Deserialize)]
struct TimelineResponse {
    snapshots: Vec<WindowSnapshot>,
}

impl FactStreamClient {
    pub fn from_data_dir(data_dir: &Path) -> Result<Self, String> {
        let endpoint = std::fs::read_to_string(endpoint_path(data_dir))
            .map_err(|e| format!("failed to read api endpoint: {e}"))?
            .trim()
            .to_string();
        if endpoint.is_empty() {
            return Err("api endpoint file is empty".to_string());
        }

        // Inline token_path logic to avoid circular dependency with cozmio_query
        let token = std::fs::read_to_string(data_dir.join("cozmio").join("api_token"))
            .map_err(|e| format!("failed to read api token: {e}"))?
            .trim()
            .to_string();
        if token.is_empty() {
            return Err("api token file is empty".to_string());
        }

        let http = build_http_client()?;

        Ok(Self {
            http,
            endpoint: format!("http://{endpoint}"),
            token,
        })
    }

    /// Build a client against an explicit `http://host:port` endpoint and token.
    /// Used by tests to point at a mock server. Production code uses
    /// [`FactStreamClient::from_data_dir`].
    #[cfg(test)]
    pub fn with_base_url(endpoint: String, token: String) -> Result<Self, String> {
        let http = build_http_client()?;
        Ok(Self {
            http,
            endpoint,
            token,
        })
    }

    pub fn recent_activity_text(
        &self,
        window_title: &str,
        process_name: &str,
    ) -> Result<String, String> {
        let now = chrono::Local::now().timestamp();
        let from = now - 300;
        let url = format!("{}/timeline?from={from}&to={now}&limit=64", self.endpoint);
        let response = self
            .http
            .get(url)
            .bearer_auth(&self.token)
            .send()
            .map_err(|e| format!("fact stream timeline request failed: {e}"))?;

        if !response.status().is_success() {
            return Err(format!(
                "fact stream timeline request returned {}",
                response.status()
            ));
        }

        let payload: TimelineResponse = response
            .json()
            .map_err(|e| format!("failed to decode fact stream timeline response: {e}"))?;

        Ok(render_recent_activity(
            &payload.snapshots,
            window_title,
            process_name,
            now,
        ))
    }
}

fn endpoint_path(data_dir: &Path) -> PathBuf {
    data_dir.join("cozmio").join("api_endpoint")
}

/// Build the reqwest client used to talk to the local fact_stream HTTP API.
///
/// `no_proxy()` is critical: cozmio's API only ever lives at `127.0.0.1:<port>`.
/// On Windows, reqwest's default behavior is to honor the IE/system proxy
/// (e.g. `127.0.0.1:7897` set by Clash/V2Ray-style local proxies). Even when
/// the system bypass list contains `127.*`, reqwest 0.12 does not always
/// translate IE bypass syntax correctly, so localhost requests get routed
/// through the proxy and the proxy answers `502 Bad Gateway` because it
/// cannot reach our (already-local) target. Disabling proxy detection here
/// guarantees the request goes straight to the loopback listener.
fn build_http_client() -> Result<Client, String> {
    Client::builder()
        .no_proxy()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .map_err(|e| format!("failed to build fact stream client: {e}"))
}

fn render_recent_activity(
    snapshots: &[WindowSnapshot],
    window_title: &str,
    process_name: &str,
    now: i64,
) -> String {
    let mut lines = vec![
        format!("current_window_title: {}", clip(window_title, 120)),
        format!("current_process_name: {}", clip(process_name, 80)),
        "recent_window_activity_last_5m:".to_string(),
    ];

    let relevant: Vec<&WindowSnapshot> = snapshots.iter().rev().take(8).collect();
    if relevant.is_empty() {
        lines.push("- no_recent_snapshots".to_string());
        return lines.join("\n");
    }

    for snapshot in relevant.into_iter().rev() {
        let age_seconds = now.saturating_sub(snapshot.timestamp).max(0);
        let visual = match &snapshot.visual_ref {
            Some(VisualRef::Png { path }) => format!("png={path}"),
            Some(VisualRef::Jpeg { path }) => format!("jpeg={path}"),
            Some(VisualRef::VideoSegment { path, offset_ms }) => {
                format!("video_segment={path}@{offset_ms}ms")
            }
            Some(VisualRef::OcrText { model, .. }) => format!("ocr_text_model={model}"),
            None => "visual=none".to_string(),
        };
        lines.push(format!(
            "- age_seconds={} trigger={:?} window=\"{}\" process=\"{}\" pid={} {}",
            age_seconds,
            snapshot.trigger_reason,
            clip(&snapshot.window_title, 100),
            clip(&snapshot.process_name, 60),
            snapshot.pid,
            visual,
        ));
    }

    lines.join("\n")
}

fn clip(value: &str, max_chars: usize) -> String {
    let clipped: String = value.chars().take(max_chars).collect();
    if value.chars().count() > max_chars {
        format!("{}...", clipped)
    } else {
        clipped
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::ScreenRect;

    #[test]
    fn render_recent_activity_handles_empty() {
        let text = render_recent_activity(&[], "Claude Code", "Code.exe", 1000);
        assert!(text.contains("recent_window_activity_last_5m:"));
        assert!(text.contains("no_recent_snapshots"));
    }

    #[test]
    fn render_recent_activity_includes_snapshot_lines() {
        let snapshots = vec![WindowSnapshot {
            id: "snap-1".into(),
            timestamp: 995,
            timestamp_ms: 995000,
            trigger_reason: TriggerReason::WindowChange,
            window_title: "Claude Code".into(),
            process_name: "Code.exe".into(),
            pid: 123,
            cwd: None,
            screen_rect: ScreenRect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            visual_ref: Some(VisualRef::Png {
                path: "snap-1.png".into(),
            }),
        }];

        let text = render_recent_activity(&snapshots, "Claude Code", "Code.exe", 1000);
        assert!(text.contains("trigger=WindowChange"));
        assert!(text.contains("png=snap-1.png"));
    }

    /// Regression test for "fact stream timeline request returned 502 Bad Gateway".
    ///
    /// On Windows machines with a local HTTP proxy enabled (Clash, V2Ray,
    /// corporate proxy, etc.), reqwest's default proxy detection routed our
    /// `http://127.0.0.1:<port>/timeline` requests through that proxy, which
    /// then synthesized a 502 because it could not reach the (loopback) target.
    /// The fix is `Client::builder().no_proxy()` in `build_http_client`. This
    /// test sets `HTTP_PROXY` to a deliberately broken address and proves the
    /// request still lands on the local mock server (i.e. proxy was bypassed).
    #[test]
    #[serial_test::serial]
    fn timeline_request_bypasses_system_proxy() {
        use axum::{routing::get, Json, Router};
        use serde_json::json;
        use std::sync::atomic::{AtomicU32, Ordering};
        use std::sync::Arc;

        // Force a broken proxy via env. If `no_proxy()` is missing, reqwest
        // will try to reach this address and the request will fail (or, on
        // some hosts, return 5xx from a real proxy). With `no_proxy()` the
        // env is ignored and the request goes straight to 127.0.0.1.
        let prev_http = std::env::var("HTTP_PROXY").ok();
        let prev_https = std::env::var("HTTPS_PROXY").ok();
        let prev_all = std::env::var("ALL_PROXY").ok();
        std::env::set_var("HTTP_PROXY", "http://127.0.0.1:1");
        std::env::set_var("HTTPS_PROXY", "http://127.0.0.1:1");
        std::env::set_var("ALL_PROXY", "http://127.0.0.1:1");

        let hits = Arc::new(AtomicU32::new(0));
        let hits_for_route = hits.clone();

        // Multi-thread runtime so the spawned server keeps making progress
        // while the blocking reqwest call is in flight on this test thread.
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();

        let (port, server_shutdown) = rt.block_on(async move {
            let app = Router::new().route(
                "/timeline",
                get(move || {
                    let hits = hits_for_route.clone();
                    async move {
                        hits.fetch_add(1, Ordering::SeqCst);
                        Json(json!({
                            "snapshots": [],
                            "count": 0,
                            "from_ts": 0,
                            "to_ts": 0,
                            "truncated": false
                        }))
                    }
                }),
            );
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
            tokio::spawn(async move {
                axum::serve(listener, app)
                    .with_graceful_shutdown(async {
                        let _ = shutdown_rx.await;
                    })
                    .await
                    .ok();
            });
            // Give the server a tick to be ready
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            (port, shutdown_tx)
        });

        let client = FactStreamClient::with_base_url(
            format!("http://127.0.0.1:{port}"),
            "test-token".into(),
        )
        .expect("build client");

        let result = client.recent_activity_text("title", "process.exe");

        // Restore env before assertions so a panic doesn't leak state to other tests.
        match prev_http {
            Some(v) => std::env::set_var("HTTP_PROXY", v),
            None => std::env::remove_var("HTTP_PROXY"),
        }
        match prev_https {
            Some(v) => std::env::set_var("HTTPS_PROXY", v),
            None => std::env::remove_var("HTTPS_PROXY"),
        }
        match prev_all {
            Some(v) => std::env::set_var("ALL_PROXY", v),
            None => std::env::remove_var("ALL_PROXY"),
        }
        let _ = server_shutdown.send(());
        // Drop the runtime explicitly after the request finishes.
        drop(rt);

        assert!(
            result.is_ok(),
            "expected 200 from loopback (proxy bypassed); got {:?}",
            result
        );
        assert_eq!(
            hits.load(Ordering::SeqCst),
            1,
            "request did not reach the loopback server — system proxy was not bypassed"
        );
    }
}
