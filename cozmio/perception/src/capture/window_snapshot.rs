//! Lightweight window-snapshot capture and change detection.
//!
//! Extracted from the former `window_monitor.rs` so that all perception
//! capture code lives under `perception/capture/`. The full capture pipeline
//! (video recording, OCR, frame catalog) is in `supervisor.rs`; this module
//! provides only the lightweight "snapshot the current window" operation used
//! by the observer agent to decide whether to speak.

use cozmio_core::{capture_all, CaptureAllResult, WindowInfo};

/// A single snapshot of the foreground window plus its screenshot.
#[derive(Debug, Clone)]
pub struct WindowSnapshot {
    pub screenshot_base64: String,
    pub screenshot_width: u32,
    pub screenshot_height: u32,
    pub window_info: WindowInfo,
    pub timestamp: i64,
}

/// Capture the current foreground window and screenshot in one call.
pub fn capture_window() -> Result<WindowSnapshot, String> {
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

/// Simple title-based change detector. The observer agent uses this to decide
/// whether the foreground window has changed since its last check.
#[derive(Debug)]
pub struct WindowChangeDetector {
    last_window_title: String,
}

impl WindowChangeDetector {
    pub fn new() -> Self {
        WindowChangeDetector {
            last_window_title: String::new(),
        }
    }

    pub fn has_changed(&self, snapshot: &WindowSnapshot) -> bool {
        snapshot.window_info.title != self.last_window_title
    }

    pub fn update_last_title(&mut self, title: &str) {
        self.last_window_title = title.to_string();
    }
}

impl Default for WindowChangeDetector {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_window_change_detector_new() {
        let detector = WindowChangeDetector::new();
        assert!(detector.last_window_title.is_empty());
    }

    #[test]
    fn test_has_changed_initial() {
        let detector = WindowChangeDetector::new();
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
        assert!(detector.has_changed(&snapshot));
    }

    #[test]
    fn test_has_changed_same_title() {
        let mut detector = WindowChangeDetector::new();
        detector.update_last_title("Test Window");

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

        assert!(!detector.has_changed(&snapshot));
    }

    #[test]
    fn test_has_changed_different_title() {
        let mut detector = WindowChangeDetector::new();
        detector.update_last_title("Old Window");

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

        assert!(detector.has_changed(&snapshot));
    }

    #[test]
    fn test_update_last_title() {
        let mut detector = WindowChangeDetector::new();
        assert!(detector.last_window_title.is_empty());

        detector.update_last_title("New Title");
        assert_eq!(detector.last_window_title, "New Title");
    }
}
