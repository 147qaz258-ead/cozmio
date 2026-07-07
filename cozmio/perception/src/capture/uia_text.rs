//! UI Automation text extraction via IUIAutomation + TextPattern.
//!
//! Reads visible text from the foreground window. Returns line-level
//! structured text from the system's own representation -- no OCR
//! recognition errors. Falls back to reading child element Name
//! properties when TextPattern is unavailable.
//!
//! In windows 0.58:
//! - CUIAutomation is a GUID constant; use CoCreateInstance to create IUIAutomation.
//! - GetBoundingRectangles returns a SAFEARRAY of f64 (not a typed Rust iterator).
//! - CurrentName returns BSTR.
//! - Many UIA methods are marked unsafe.

use crate::types::OcrHitFact;

/// A single line of text extracted via UIA.
pub struct UiaTextLine {
    pub text: String,
    pub bbox_x1: i32,
    pub bbox_y1: i32,
    pub bbox_x2: i32,
    pub bbox_y2: i32,
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::time::Instant;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, CLSCTX_LOCAL_SERVER,
        COINIT_MULTITHREADED,
    };
    use windows::Win32::System::Ole::{
        SafeArrayAccessData, SafeArrayGetLBound, SafeArrayGetUBound, SafeArrayUnaccessData,
    };
    use windows::Win32::UI::Accessibility::*;

    const UIA_TIMEOUT_MS: u64 = 200;

    pub fn extract_uia_text(hwnd: isize) -> Option<Vec<UiaTextLine>> {
        let deadline = Instant::now() + std::time::Duration::from_millis(UIA_TIMEOUT_MS);

        // Initialize COM for this thread (ignore "already initialized" success codes).
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };

        let automation: IUIAutomation = unsafe {
            CoCreateInstance::<_, IUIAutomation>(
                &CUIAutomation,
                None,
                CLSCTX_INPROC_SERVER | CLSCTX_LOCAL_SERVER,
            )
        }
        .ok()?;

        let element = unsafe { automation.ElementFromHandle(HWND(hwnd as *mut _)) }.ok()?;

        if Instant::now() > deadline {
            return None;
        }

        let mut lines: Vec<UiaTextLine> = Vec::new();

        // Try TextPattern
        if let Ok(tp) =
            unsafe { element.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) }
        {
            if let Ok(ranges) = unsafe { tp.GetVisibleRanges() } {
                let count = unsafe { ranges.Length() }.ok().unwrap_or(0);
                for i in 0..count {
                    if Instant::now() > deadline {
                        return None;
                    }
                    if let Ok(range) = unsafe { ranges.GetElement(i) } {
                        if let Ok(text) = unsafe { range.GetText(10000) } {
                            let text = text.to_string();
                            if text.trim().is_empty() {
                                continue;
                            }
                            let mut x1: i32 = 0;
                            let mut y1: i32 = 0;
                            let mut x2: i32 = 0;
                            let mut y2: i32 = 0;
                            if let Ok(rects_sa) = unsafe { range.GetBoundingRectangles() } {
                                let rects_f64 = extract_f64_array_from_safearray(rects_sa);
                                if rects_f64.len() >= 4 {
                                    x1 = rects_f64[0] as i32;
                                    y1 = rects_f64[1] as i32;
                                    x2 = (rects_f64[0] + rects_f64[2]) as i32;
                                    y2 = (rects_f64[1] + rects_f64[3]) as i32;
                                }
                            }
                            lines.push(UiaTextLine {
                                text,
                                bbox_x1: x1,
                                bbox_y1: y1,
                                bbox_x2: x2,
                                bbox_y2: y2,
                            });
                        }
                    }
                }
            }
            if !lines.is_empty() {
                return Some(lines);
            }
        }

        // Fallback: read child element Name properties
        if Instant::now() > deadline {
            return None;
        }

        if let Ok(children) =
            unsafe { element.FindAll(TreeScope_Children, &automation.CreateTrueCondition().ok()?) }
        {
            let count = unsafe { children.Length() }.ok().unwrap_or(0);
            for i in 0..count {
                if Instant::now() > deadline {
                    return None;
                }
                if let Ok(child) = unsafe { children.GetElement(i) } {
                    let name = unsafe { child.CurrentName() }
                        .ok()
                        .map(|s| s.to_string())
                        .unwrap_or_default();
                    if name.trim().is_empty() {
                        continue;
                    }
                    let rect = unsafe { child.CurrentBoundingRectangle() }.ok();
                    let (x1, y1, x2, y2) = if let Some(r) = rect {
                        (r.left, r.top, r.right, r.bottom)
                    } else {
                        (0, 0, 0, 0)
                    };
                    lines.push(UiaTextLine {
                        text: name,
                        bbox_x1: x1,
                        bbox_y1: y1,
                        bbox_x2: x2,
                        bbox_y2: y2,
                    });
                }
            }
        }

        if lines.is_empty() {
            None
        } else {
            Some(lines)
        }
    }

    /// Extract a Vec<f64> from a SAFEARRAY returned by GetBoundingRectangles.
    ///
    /// The SAFEARRAY contains VT_R8 (f64) values in the order
    /// [x, y, width, height, x, y, width, height, ...] for each bounding rectangle.
    fn extract_f64_array_from_safearray(
        sa: *mut windows::Win32::System::Com::SAFEARRAY,
    ) -> Vec<f64> {
        unsafe {
            let lower = SafeArrayGetLBound(sa, 1).unwrap_or(0);
            let upper = SafeArrayGetUBound(sa, 1).unwrap_or(-1);
            if upper < lower {
                return Vec::new();
            }
            let len = (upper - lower + 1) as usize;
            let mut data_ptr: *mut core::ffi::c_void = core::ptr::null_mut();
            if SafeArrayAccessData(sa, &mut data_ptr).is_err() {
                return Vec::new();
            }
            let f64_ptr = data_ptr as *const f64;
            let result = std::slice::from_raw_parts(f64_ptr, len).to_vec();
            let _ = SafeArrayUnaccessData(sa);
            result
        }
    }

    /// Convert UIA lines to OcrHitFact with the given frame_id.
    pub fn uia_lines_to_ocr_hits(lines: &[UiaTextLine], frame_id: &str) -> Vec<OcrHitFact> {
        lines
            .iter()
            .map(|l| OcrHitFact {
                frame_id: frame_id.to_string(),
                text: l.text.clone(),
                bbox_x1: l.bbox_x1,
                bbox_y1: l.bbox_y1,
                bbox_x2: l.bbox_x2,
                bbox_y2: l.bbox_y2,
                confidence: 0.95,
                source: "uia".to_string(),
            })
            .collect()
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub fn extract_uia_text(_hwnd: isize) -> Option<Vec<UiaTextLine>> {
        None
    }

    pub fn uia_lines_to_ocr_hits(_lines: &[UiaTextLine], _frame_id: &str) -> Vec<OcrHitFact> {
        Vec::new()
    }
}

pub use imp::extract_uia_text;
pub use imp::uia_lines_to_ocr_hits;
