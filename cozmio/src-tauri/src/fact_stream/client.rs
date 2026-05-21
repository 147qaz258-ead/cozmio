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

        let token = std::fs::read_to_string(crate::agent_query_api::auth::token_path(data_dir))
            .map_err(|e| format!("failed to read api token: {e}"))?
            .trim()
            .to_string();
        if token.is_empty() {
            return Err("api token file is empty".to_string());
        }

        let http = Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .map_err(|e| format!("failed to build fact stream client: {e}"))?;

        Ok(Self {
            http,
            endpoint: format!("http://{endpoint}"),
            token,
        })
    }

    pub fn recent_activity_text(&self, window_title: &str, process_name: &str) -> Result<String, String> {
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

        Ok(render_recent_activity(&payload.snapshots, window_title, process_name, now))
    }
}

fn endpoint_path(data_dir: &Path) -> PathBuf {
    data_dir.join("cozmio").join("api_endpoint")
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
    use crate::fact_stream::schema::ScreenRect;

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
}
