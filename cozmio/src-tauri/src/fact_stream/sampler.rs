use std::time::{Duration, Instant};

use super::schema::{ScreenRect, TriggerReason, VisualRef, WindowSnapshot};
use super::writer::FactStreamWriter;

pub struct Sampler {
    writer: FactStreamWriter,
    last_appended: Option<LastAppended>,
    heartbeat_interval: Duration,
}

struct LastAppended {
    window_title: String,
    process_name: String,
    timestamp_instant: Instant,
}

impl Sampler {
    pub fn new(writer: FactStreamWriter) -> Self {
        Self {
            writer,
            last_appended: None,
            heartbeat_interval: Duration::from_secs(30),
        }
    }

    pub fn process_capture(
        &mut self,
        window_title: &str,
        process_name: &str,
        pid: u32,
        cwd: Option<String>,
        screen_rect: ScreenRect,
        screenshot_bytes: Option<Vec<u8>>,
        now: Instant,
    ) -> std::io::Result<Option<WindowSnapshot>> {
        let elapsed = self
            .last_appended
            .as_ref()
            .map(|l| now.duration_since(l.timestamp_instant))
            .unwrap_or(Duration::MAX);

        let trigger = decide_trigger(
            self.last_appended.as_ref(),
            window_title,
            process_name,
            elapsed,
            self.heartbeat_interval,
        );

        let trigger = match trigger {
            Some(t) => t,
            None => return Ok(None),
        };

        let now_ts = chrono::Local::now().timestamp();
        let now_ts_ms = chrono::Local::now().timestamp_millis();

        let mut snapshot = WindowSnapshot {
            id: uuid::Uuid::new_v4().to_string(),
            timestamp: now_ts,
            timestamp_ms: now_ts_ms,
            trigger_reason: trigger.clone(),
            window_title: window_title.to_string(),
            process_name: process_name.to_string(),
            pid,
            cwd,
            screen_rect,
            visual_ref: None,
        };

        if trigger == TriggerReason::WindowChange {
            if let Some(bytes) = screenshot_bytes {
                match self
                    .writer
                    .write_visual(snapshot.timestamp, &snapshot.id, &bytes)
                {
                    Ok(path) => {
                        snapshot.visual_ref = Some(VisualRef::Png { path });
                    }
                    Err(e) => {
                        log::warn!("screenshot write failed for {}: {}", snapshot.id, e);
                    }
                }
            }
        }

        self.writer.append(&snapshot)?;

        self.last_appended = Some(LastAppended {
            window_title: window_title.to_string(),
            process_name: process_name.to_string(),
            timestamp_instant: now,
        });

        Ok(Some(snapshot))
    }
}

pub fn decide_trigger(
    last: Option<&LastAppended>,
    current_title: &str,
    current_process: &str,
    elapsed_since_last: Duration,
    heartbeat_interval: Duration,
) -> Option<TriggerReason> {
    match last {
        None => Some(TriggerReason::Bootstrap),
        Some(last) => {
            let title_changed = current_title != last.window_title;
            let process_changed = current_process != last.process_name;
            if title_changed || process_changed {
                Some(TriggerReason::WindowChange)
            } else if elapsed_since_last >= heartbeat_interval {
                Some(TriggerReason::Heartbeat)
            } else {
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn make_last(title: &str, process: &str) -> LastAppended {
        LastAppended {
            window_title: title.to_string(),
            process_name: process.to_string(),
            timestamp_instant: Instant::now(),
        }
    }

    #[test]
    fn test_decide_trigger_bootstrap() {
        let result = decide_trigger(
            None,
            "Chrome",
            "chrome.exe",
            Duration::MAX,
            Duration::from_secs(30),
        );
        assert_eq!(result, Some(TriggerReason::Bootstrap));
    }

    #[test]
    fn test_decide_trigger_window_change_title() {
        let last = make_last("Chrome", "chrome.exe");
        let result = decide_trigger(
            Some(&last),
            "VSCode",
            "chrome.exe",
            Duration::from_secs(5),
            Duration::from_secs(30),
        );
        assert_eq!(result, Some(TriggerReason::WindowChange));
    }

    #[test]
    fn test_decide_trigger_window_change_process() {
        let last = make_last("Chrome", "chrome.exe");
        let result = decide_trigger(
            Some(&last),
            "Chrome",
            "code.exe",
            Duration::from_secs(5),
            Duration::from_secs(30),
        );
        assert_eq!(result, Some(TriggerReason::WindowChange));
    }

    #[test]
    fn test_decide_trigger_heartbeat() {
        let last = make_last("Chrome", "chrome.exe");
        let result = decide_trigger(
            Some(&last),
            "Chrome",
            "chrome.exe",
            Duration::from_secs(35),
            Duration::from_secs(30),
        );
        assert_eq!(result, Some(TriggerReason::Heartbeat));
    }

    #[test]
    fn test_decide_trigger_no_trigger() {
        let last = make_last("Chrome", "chrome.exe");
        let result = decide_trigger(
            Some(&last),
            "Chrome",
            "chrome.exe",
            Duration::from_secs(10),
            Duration::from_secs(30),
        );
        assert_eq!(result, None);
    }

    #[test]
    fn test_sampler_produces_correct_trigger_sequence() {
        let tmp = tempfile::tempdir().unwrap();
        let storage = crate::fact_stream::storage::FactStreamStorage::new(tmp.path());
        let writer = FactStreamWriter::new(storage);
        let mut sampler = Sampler::new(writer);

        let rect = ScreenRect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };

        // T+0: bootstrap
        let now = Instant::now();
        let s0 = sampler
            .process_capture("Window A", "app_a.exe", 1, None, rect.clone(), None, now)
            .unwrap()
            .unwrap();
        assert_eq!(s0.trigger_reason, TriggerReason::Bootstrap);

        // T+5: window change
        let s1 = sampler
            .process_capture(
                "Window B",
                "app_b.exe",
                2,
                None,
                rect.clone(),
                Some(b"fake-png".to_vec()),
                now + Duration::from_secs(5),
            )
            .unwrap()
            .unwrap();
        assert_eq!(s1.trigger_reason, TriggerReason::WindowChange);
        assert!(s1.visual_ref.is_some());

        // T+35: heartbeat (same window, 30s+ elapsed)
        let s2 = sampler
            .process_capture(
                "Window B",
                "app_b.exe",
                2,
                None,
                rect.clone(),
                None,
                now + Duration::from_secs(35),
            )
            .unwrap()
            .unwrap();
        assert_eq!(s2.trigger_reason, TriggerReason::Heartbeat);
        assert!(s2.visual_ref.is_none());

        // T+40: window change
        let s3 = sampler
            .process_capture(
                "Window C",
                "app_c.exe",
                3,
                None,
                rect.clone(),
                Some(b"fake-png2".to_vec()),
                now + Duration::from_secs(40),
            )
            .unwrap()
            .unwrap();
        assert_eq!(s3.trigger_reason, TriggerReason::WindowChange);
        assert!(s3.visual_ref.is_some());
    }
}
