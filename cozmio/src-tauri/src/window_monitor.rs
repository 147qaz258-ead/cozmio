use cozmio_core::{capture_all, CaptureAllResult, WindowInfo};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

pub const MAX_TRUSTED_STAY_DURATION_SECS: u32 = 30 * 60;

pub fn format_stay_duration_for_model(seconds: u32) -> String {
    if seconds <= MAX_TRUSTED_STAY_DURATION_SECS {
        seconds.to_string()
    } else {
        format!(">{}_untrusted", MAX_TRUSTED_STAY_DURATION_SECS)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BufferedEntry {
    pub window_title: String,
    pub process_name: String,
    pub timestamp: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessBuffer {
    entries: VecDeque<BufferedEntry>,
    capacity: usize,
}

impl ProcessBuffer {
    pub fn new(capacity: usize) -> Self {
        ProcessBuffer {
            entries: VecDeque::new(),
            capacity,
        }
    }

    pub fn push(&mut self, entry: BufferedEntry) {
        if self.entries.len() >= self.capacity {
            self.entries.pop_front();
        }
        self.entries.push_back(entry);
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProcessContext {
    pub stay_duration_seconds: u32,
    pub switches_in_last_minute: u32,
    pub rapid_switch_intervals_under_5s: u32,
    pub foreground_changed_within_5s: bool,
}

#[derive(Debug, Clone)]
pub struct WindowSnapshot {
    pub screenshot_base64: String,
    pub screenshot_width: u32,
    pub screenshot_height: u32,
    pub window_info: WindowInfo,
    pub timestamp: i64,
}

#[derive(Debug)]
pub struct WindowMonitor {
    last_window_title: String,
    buffer: ProcessBuffer,
}

impl WindowMonitor {
    pub fn new() -> Self {
        WindowMonitor {
            last_window_title: String::new(),
            buffer: ProcessBuffer::new(1000),
        }
    }

    pub fn compute_context(
        &self,
        window_title: &str,
        _process_name: &str,
        timestamp: i64,
    ) -> ProcessContext {
        // Calculate using OLD buffer (before current entry is added)

        // stay_duration_seconds: scan buffer backwards to find the start of the
        // current continuous stay.  Walk from the tail; as long as the title
        // matches `window_title`, keep going.  The first entry that does NOT
        // match marks the boundary — the entry *after* it is where the
        // continuous stay began.  If every entry matches, the oldest entry is
        // the earliest evidence we have.
        let stay_duration_seconds = {
            let mut continuous_start: Option<i64> = None;
            for entry in self.buffer.entries.iter().rev() {
                if entry.window_title == window_title {
                    continuous_start = Some(entry.timestamp);
                } else {
                    break; // hit a different window — stop
                }
            }
            continuous_start
                .map(|start| (timestamp - start) as u32)
                .unwrap_or(0)
        };

        // switches_in_last_minute: scan buffer (excluding current), count entries with different window_titles in last 60s
        let sixty_secs_ago = timestamp - 60;
        let mut switches_in_last_minute = 0u32;
        let mut prev_title: Option<&str> = None;
        for entry in self
            .buffer
            .entries
            .iter()
            .filter(|e| e.timestamp >= sixty_secs_ago)
        {
            if let Some(prev) = prev_title {
                if entry.window_title != prev {
                    switches_in_last_minute += 1;
                }
            }
            prev_title = Some(&entry.window_title);
        }

        let mut rapid_switch_intervals_under_5s = 0u32;
        let mut switch_times: Vec<i64> = Vec::new();
        let mut prev_title_for_switch: Option<&str> = None;
        for entry in self
            .buffer
            .entries
            .iter()
            .filter(|e| e.timestamp >= sixty_secs_ago)
        {
            if let Some(prev) = prev_title_for_switch {
                if entry.window_title != prev {
                    switch_times.push(entry.timestamp);
                }
            }
            prev_title_for_switch = Some(&entry.window_title);
        }
        if switch_times.len() >= 2 {
            for i in 1..switch_times.len() {
                if switch_times[i] - switch_times[i - 1] < 5 {
                    rapid_switch_intervals_under_5s += 1;
                }
            }
        }

        let foreground_changed_within_5s = if let Some(last_entry) = self.buffer.entries.back() {
            last_entry.window_title != window_title && (timestamp - last_entry.timestamp) < 5
        } else {
            false
        };

        ProcessContext {
            stay_duration_seconds,
            switches_in_last_minute,
            rapid_switch_intervals_under_5s,
            foreground_changed_within_5s,
        }
    }

    pub fn push_snapshot(&mut self, window_title: String, process_name: String, timestamp: i64) {
        self.buffer.push(BufferedEntry {
            window_title,
            process_name,
            timestamp,
        });
    }

    pub fn capture(&self) -> Result<WindowSnapshot, String> {
        let result: CaptureAllResult = capture_all(1).map_err(|e| e.to_string())?;

        let screenshot = result.screenshot.ok_or("No screenshot available")?;
        let window_info = result.foreground_window.ok_or("No foreground window")?;

        Ok(WindowSnapshot {
            screenshot_base64: screenshot.image_base64,
            screenshot_width: screenshot.width,
            screenshot_height: screenshot.height,
            window_info,
            timestamp: result.timestamp,
        })
    }

    pub fn has_changed(&self, snapshot: &WindowSnapshot) -> bool {
        snapshot.window_info.title != self.last_window_title
    }

    pub fn update_last_title(&mut self, title: &str) {
        self.last_window_title = title.to_string();
    }
}

impl Default for WindowMonitor {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Sensing Gain: adaptive poll interval
// ---------------------------------------------------------------------------

/// Configuration bounds for adaptive poll interval.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SensingGainConfig {
    pub base_interval_secs: u64,
    pub min_interval_secs: u64,
    pub max_interval_secs: u64,
}

impl SensingGainConfig {
    pub fn from_base(base_interval_secs: u64) -> Self {
        SensingGainConfig {
            base_interval_secs,
            min_interval_secs: 1,
            max_interval_secs: (base_interval_secs * 4).min(30),
        }
    }
}

/// Compute the effective poll interval based on factual window activity.
///
/// Formula:
///   effective = base
///     - 1s per switch_in_last_minute (more switches → faster polling)
///     + 0.5s per 10s of stay_duration (stable window → slower polling)
///     bounded by [min, max]
///
/// Returns interval in seconds. No semantic labels — just math on factual counts.
pub fn compute_effective_poll_interval(
    config: &SensingGainConfig,
    context: &ProcessContext,
) -> u64 {
    let base = config.base_interval_secs as f64;

    // Faster when actively switching: -1s per switch (min 0 adjustment)
    let switch_adjustment = -(context.switches_in_last_minute as f64).min(3.0);

    // Slower when stable: +0.5s per 10s of stay duration (max +3s)
    let stay_adjustment = (context.stay_duration_seconds as f64 / 10.0 * 0.5).min(3.0);

    let effective = base + switch_adjustment + stay_adjustment;
    let bounded = effective
        .max(config.min_interval_secs as f64)
        .min(config.max_interval_secs as f64);
    bounded.round() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stay_duration_model_value_keeps_trusted_seconds() {
        assert_eq!(format_stay_duration_for_model(99), "99");
    }

    #[test]
    fn stay_duration_model_value_marks_untrusted_seconds() {
        assert_eq!(format_stay_duration_for_model(231098), ">1800_untrusted");
    }

    #[test]
    fn test_window_monitor_new() {
        let monitor = WindowMonitor::new();
        assert!(monitor.last_window_title.is_empty());
    }

    #[test]
    fn test_has_changed_initial() {
        let monitor = WindowMonitor::new();
        let snapshot = WindowSnapshot {
            screenshot_base64: String::new(),
            screenshot_width: 1920,
            screenshot_height: 1080,
            window_info: WindowInfo {
                hwnd: 1,
                title: "Test Window".to_string(),
                process_name: "test.exe".to_string(),
                process_id: 1234,
                monitor_index: 1,
                rect: cozmio_core::Rect {
                    x: 0,
                    y: 0,
                    width: 1920,
                    height: 1080,
                },
                is_foreground: true,
                is_visible: true,
                z_order: 0,
            },
            timestamp: 1234567890,
        };
        // Initially empty, so any title should be considered "changed"
        assert!(monitor.has_changed(&snapshot));
    }

    #[test]
    fn test_has_changed_same_title() {
        let mut monitor = WindowMonitor::new();
        monitor.update_last_title("Test Window");

        let snapshot = WindowSnapshot {
            screenshot_base64: String::new(),
            screenshot_width: 1920,
            screenshot_height: 1080,
            window_info: WindowInfo {
                hwnd: 1,
                title: "Test Window".to_string(),
                process_name: "test.exe".to_string(),
                process_id: 1234,
                monitor_index: 1,
                rect: cozmio_core::Rect {
                    x: 0,
                    y: 0,
                    width: 1920,
                    height: 1080,
                },
                is_foreground: true,
                is_visible: true,
                z_order: 0,
            },
            timestamp: 1234567890,
        };

        assert!(!monitor.has_changed(&snapshot));
    }

    #[test]
    fn test_has_changed_different_title() {
        let mut monitor = WindowMonitor::new();
        monitor.update_last_title("Old Window");

        let snapshot = WindowSnapshot {
            screenshot_base64: String::new(),
            screenshot_width: 1920,
            screenshot_height: 1080,
            window_info: WindowInfo {
                hwnd: 1,
                title: "New Window".to_string(),
                process_name: "test.exe".to_string(),
                process_id: 1234,
                monitor_index: 1,
                rect: cozmio_core::Rect {
                    x: 0,
                    y: 0,
                    width: 1920,
                    height: 1080,
                },
                is_foreground: true,
                is_visible: true,
                z_order: 0,
            },
            timestamp: 1234567890,
        };

        assert!(monitor.has_changed(&snapshot));
    }

    #[test]
    fn test_update_last_title() {
        let mut monitor = WindowMonitor::new();
        assert!(monitor.last_window_title.is_empty());

        monitor.update_last_title("New Title");
        assert_eq!(monitor.last_window_title, "New Title");
    }

    #[test]
    fn test_compute_context_stay_duration() {
        let mut monitor = WindowMonitor::new();

        // Buffer: [A@1000, B@1010]
        monitor.push_snapshot("Window A".to_string(), "proc.exe".to_string(), 1000);
        monitor.push_snapshot("Window B".to_string(), "proc.exe".to_string(), 1010);

        // Compute context for Window A at timestamp 1020.
        // Buffer tail is B@1010 — that's a different title, so continuous stay = 0
        // (Window A is not the most recent window in the buffer).
        let ctx = monitor.compute_context("Window A", "proc.exe", 1020);
        assert_eq!(ctx.stay_duration_seconds, 0);

        // Now push A back and ask again at 1030.
        // Buffer: [A@1000, B@1010, A@1025]
        monitor.push_snapshot("Window A".to_string(), "proc.exe".to_string(), 1025);
        let ctx = monitor.compute_context("Window A", "proc.exe", 1030);
        // Tail is A@1025, continuous run starts at 1025, so 1030-1025 = 5
        assert_eq!(ctx.stay_duration_seconds, 5);
    }

    #[test]
    fn test_stay_duration_continuous_run() {
        let mut monitor = WindowMonitor::new();

        // Buffer: [B@100, A@200, A@210, A@220]
        monitor.push_snapshot("Window B".to_string(), "proc.exe".to_string(), 100);
        monitor.push_snapshot("Window A".to_string(), "proc.exe".to_string(), 200);
        monitor.push_snapshot("Window A".to_string(), "proc.exe".to_string(), 210);
        monitor.push_snapshot("Window A".to_string(), "proc.exe".to_string(), 220);

        // Continuous run of A starts at 200. At timestamp 230: 230-200 = 30
        let ctx = monitor.compute_context("Window A", "proc.exe", 230);
        assert_eq!(ctx.stay_duration_seconds, 30);
    }

    #[test]
    fn test_compute_context_stay_duration_no_history() {
        let monitor = WindowMonitor::new();

        // No history for Window C, stay_duration should be 0
        let ctx = monitor.compute_context("Window C", "proc.exe", 1000);
        assert_eq!(ctx.stay_duration_seconds, 0);
    }

    #[test]
    fn test_compute_context_switches_in_last_minute() {
        let mut monitor = WindowMonitor::new();

        // Build buffer: A@1000, B@1010, A@1020, B@1030 (4 entries over 30 seconds)
        monitor.push_snapshot("Window A".to_string(), "proc.exe".to_string(), 1000);
        monitor.push_snapshot("Window B".to_string(), "proc.exe".to_string(), 1010);
        monitor.push_snapshot("Window A".to_string(), "proc.exe".to_string(), 1020);
        monitor.push_snapshot("Window B".to_string(), "proc.exe".to_string(), 1030);

        // At timestamp 1040, looking at last 60 seconds (timestamp >= 980)
        // Entries in window: all 4 (all within 60s)
        // Switches: A->B (1), B->A (2), A->B (3) = 3 switches
        let ctx = monitor.compute_context("Window C", "proc.exe", 1040);
        assert_eq!(ctx.switches_in_last_minute, 3);
    }

    #[test]
    fn test_compute_context_switches_only_count_different_titles() {
        let mut monitor = WindowMonitor::new();

        // Build buffer: A@1000, A@1010, A@1020 (same window, no switches)
        monitor.push_snapshot("Window A".to_string(), "proc.exe".to_string(), 1000);
        monitor.push_snapshot("Window A".to_string(), "proc.exe".to_string(), 1010);
        monitor.push_snapshot("Window A".to_string(), "proc.exe".to_string(), 1020);

        // No switches between different windows
        let ctx = monitor.compute_context("Window B", "proc.exe", 1030);
        assert_eq!(ctx.switches_in_last_minute, 0);
    }

    #[test]
    fn test_compute_context_counts_rapid_switch_intervals_under_5s() {
        let mut monitor = WindowMonitor::new();

        // Build rapid switching facts: A@1000, B@1002, A@1004, B@1006
        monitor.push_snapshot("Window A".to_string(), "proc.exe".to_string(), 1000);
        monitor.push_snapshot("Window B".to_string(), "proc.exe".to_string(), 1002);
        monitor.push_snapshot("Window A".to_string(), "proc.exe".to_string(), 1004);
        monitor.push_snapshot("Window B".to_string(), "proc.exe".to_string(), 1006);

        let ctx = monitor.compute_context("Window A", "proc.exe", 1010);
        assert_eq!(ctx.rapid_switch_intervals_under_5s, 2);
    }

    #[test]
    fn test_compute_context_counts_zero_rapid_switch_intervals_for_slow_switches() {
        let mut monitor = WindowMonitor::new();

        monitor.push_snapshot("Window A".to_string(), "proc.exe".to_string(), 1000);
        monitor.push_snapshot("Window B".to_string(), "proc.exe".to_string(), 1010);
        monitor.push_snapshot("Window A".to_string(), "proc.exe".to_string(), 1020);
        monitor.push_snapshot("Window B".to_string(), "proc.exe".to_string(), 1030);

        let ctx = monitor.compute_context("Window A", "proc.exe", 1040);
        assert_eq!(ctx.rapid_switch_intervals_under_5s, 0);
    }

    #[test]
    fn test_compute_context_foreground_changed_within_5s_true() {
        let mut monitor = WindowMonitor::new();

        // Buffer: A@1000, B@1010
        monitor.push_snapshot("Window A".to_string(), "proc.exe".to_string(), 1000);
        monitor.push_snapshot("Window B".to_string(), "proc.exe".to_string(), 1010);

        let ctx = monitor.compute_context("Window A", "proc.exe", 1012);
        assert!(ctx.foreground_changed_within_5s);
    }

    #[test]
    fn test_compute_context_foreground_changed_within_5s_false_too_slow() {
        let mut monitor = WindowMonitor::new();

        monitor.push_snapshot("Window A".to_string(), "proc.exe".to_string(), 1000);
        monitor.push_snapshot("Window B".to_string(), "proc.exe".to_string(), 1010);

        let ctx = monitor.compute_context("Window A", "proc.exe", 1020);
        assert!(!ctx.foreground_changed_within_5s);
    }

    #[test]
    fn test_compute_context_foreground_changed_within_5s_false_same_window() {
        let mut monitor = WindowMonitor::new();

        monitor.push_snapshot("Window A".to_string(), "proc.exe".to_string(), 1000);
        monitor.push_snapshot("Window B".to_string(), "proc.exe".to_string(), 1010);

        let ctx = monitor.compute_context("Window B", "proc.exe", 1012);
        assert!(!ctx.foreground_changed_within_5s);
    }

    #[test]
    fn test_compute_context_foreground_changed_within_5s_false_empty_buffer() {
        let monitor = WindowMonitor::new();
        let ctx = monitor.compute_context("Window A", "proc.exe", 1000);
        assert!(!ctx.foreground_changed_within_5s);
    }

    #[test]
    fn test_compute_context_foreground_changed_within_5s_true_single_entry() {
        let mut monitor = WindowMonitor::new();

        monitor.push_snapshot("Window B".to_string(), "proc.exe".to_string(), 1010);

        let ctx = monitor.compute_context("Window A", "proc.exe", 1012);
        assert!(ctx.foreground_changed_within_5s);
    }

    #[test]
    fn test_compute_context_rapid_switch_interval_uses_5s_threshold() {
        let mut monitor = WindowMonitor::new();

        // A@1000, B@1005, A@1010, B@1015
        monitor.push_snapshot("Window A".to_string(), "proc.exe".to_string(), 1000);
        monitor.push_snapshot("Window B".to_string(), "proc.exe".to_string(), 1005);
        monitor.push_snapshot("Window A".to_string(), "proc.exe".to_string(), 1010);
        monitor.push_snapshot("Window B".to_string(), "proc.exe".to_string(), 1015);

        let ctx = monitor.compute_context("Window A", "proc.exe", 1020);
        assert_eq!(ctx.rapid_switch_intervals_under_5s, 0);
    }

    // --- Sensing Gain tests ---

    #[test]
    fn sensing_gain_base_interval_no_activity() {
        let config = SensingGainConfig::from_base(3);
        let context = ProcessContext {
            stay_duration_seconds: 0,
            switches_in_last_minute: 0,
            rapid_switch_intervals_under_5s: 0,
            foreground_changed_within_5s: false,
        };
        assert_eq!(compute_effective_poll_interval(&config, &context), 3);
    }

    #[test]
    fn sensing_gain_decreases_with_fast_switching() {
        let config = SensingGainConfig::from_base(3);
        let context = ProcessContext {
            stay_duration_seconds: 0,
            switches_in_last_minute: 3,
            rapid_switch_intervals_under_5s: 2,
            foreground_changed_within_5s: true,
        };
        let interval = compute_effective_poll_interval(&config, &context);
        // base(3) - switches(3) + stay(0) = 0, clamped to min(1)
        assert_eq!(interval, 1);
    }

    #[test]
    fn sensing_gain_increases_with_stable_window() {
        let config = SensingGainConfig::from_base(3);
        let context = ProcessContext {
            stay_duration_seconds: 60,
            switches_in_last_minute: 0,
            rapid_switch_intervals_under_5s: 0,
            foreground_changed_within_5s: false,
        };
        let interval = compute_effective_poll_interval(&config, &context);
        // base(3) - switches(0) + stay(60/10 * 0.5 = 3.0) = 6, clamped to max(12)
        assert_eq!(interval, 6);
    }

    #[test]
    fn sensing_gain_respects_max_bound() {
        let config = SensingGainConfig {
            base_interval_secs: 3,
            min_interval_secs: 1,
            max_interval_secs: 5,
        };
        let context = ProcessContext {
            stay_duration_seconds: 300, // very stable
            switches_in_last_minute: 0,
            rapid_switch_intervals_under_5s: 0,
            foreground_changed_within_5s: false,
        };
        let interval = compute_effective_poll_interval(&config, &context);
        // base(3) + stay(300/10*0.5=15, capped at 3) = 6, clamped to max(5)
        assert_eq!(interval, 5);
    }

    #[test]
    fn sensing_gain_respects_min_bound() {
        let config = SensingGainConfig::from_base(3);
        let context = ProcessContext {
            stay_duration_seconds: 0,
            switches_in_last_minute: 10, // very active
            rapid_switch_intervals_under_5s: 5,
            foreground_changed_within_5s: true,
        };
        let interval = compute_effective_poll_interval(&config, &context);
        // base(3) - switches(min(10,3)=3) = 0, clamped to min(1)
        assert_eq!(interval, 1);
    }
}
