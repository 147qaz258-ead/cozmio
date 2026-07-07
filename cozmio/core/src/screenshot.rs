use crate::error::CaptureError;
use crate::monitor::get_monitor_by_index;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Serialize;
use std::io::Cursor;

#[derive(Debug, Clone, Serialize)]
pub struct Screenshot {
    pub image_base64: String,
    pub monitor_index: u32,
    pub width: u32,
    pub height: u32,
    pub timestamp: i64,
}

impl Screenshot {
    pub fn capture(monitor_index: u32) -> Result<Option<Self>, CaptureError> {
        let monitor = get_monitor_by_index(monitor_index)?;

        let image = monitor
            .capture_image()
            .map_err(|e| CaptureError::ScreenshotFailed(e.to_string()))?;

        use std::sync::{Mutex, OnceLock};
        static LAST_LUMA: OnceLock<Mutex<Option<Vec<u8>>>> = OnceLock::new();
        let mutex = LAST_LUMA.get_or_init(|| Mutex::new(None));

        let dyn_image = ::image::DynamicImage::ImageRgba8(image.clone());
        let luma = dyn_image
            .resize_exact(16, 16, ::image::imageops::FilterType::Nearest)
            .into_luma8()
            .into_raw();
        {
            let mut last_opt = mutex.lock().unwrap();
            if let Some(last) = last_opt.as_ref() {
                let mut diff: u32 = 0;
                for (a, b) in last.iter().zip(luma.iter()) {
                    diff += (*a).abs_diff(*b) as u32;
                }
                if diff < 16 * 16 * 2 {
                    return Ok(None);
                }
            }
            *last_opt = Some(luma);
        }

        let mut buffer = Cursor::new(Vec::new());
        image
            .write_to(&mut buffer, ::image::ImageFormat::Png)
            .map_err(|e| CaptureError::EncodingError(e.to_string()))?;

        let image_base64 = STANDARD.encode(buffer.into_inner());
        let width = monitor.width() as u32;
        let height = monitor.height() as u32;
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;

        Ok(Some(Screenshot {
            image_base64,
            monitor_index,
            width,
            height,
            timestamp,
        }))
    }
}
