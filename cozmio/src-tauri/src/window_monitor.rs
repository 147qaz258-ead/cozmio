use cozmio_core::{capture_all, CaptureAllResult, WindowInfo};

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
}

impl WindowMonitor {
    pub fn new() -> Self {
        WindowMonitor {
            last_window_title: String::new(),
        }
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
