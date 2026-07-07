//! Mechanical noise diagnostics for OCR rows (Silver layer).
//!
//! Purely mechanical counting — no semantic judgment.
//! Does NOT delete or modify any rows; just counts and categorizes.
//!
//! Noise categories:
//! - single_symbol_rows: text length == 1
//! - very_short_rows: text length <= 3
//! - tiny_bbox_rows: bbox area < 100 pixels
//! - low_confidence_rows: confidence < 0.5
//! - rows_near_window_border: within 20px of typical window border
//! - scrollbar_like_rows: narrow vertical bbox (width < 10, height > 50)

/// Configuration thresholds for noise diagnostics.
///
/// All thresholds are mechanical constants, not semantic judgments.
/// They can be adjusted without changing the counting logic.
#[derive(Debug, Clone)]
pub struct NoiseConfig {
    /// Maximum text length to count as "single symbol" (default 1).
    pub max_symbol_length: usize,
    /// Maximum text length to count as "very short" (default 3).
    pub max_short_length: usize,
    /// Minimum bbox area (in pixels²) to NOT be "tiny" (default 100.0).
    pub tiny_bbox_area: f64,
    /// Confidence below this is "low confidence" (default 0.5).
    pub confidence_floor: f64,
    /// Distance from bbox edge to screen edge to count as "near border" (default 20.0).
    pub border_margin_px: f64,
    /// Maximum width (in pixels) for a bbox to be considered "scrollbar-like" (default 10.0).
    pub scrollbar_max_width: f64,
    /// Minimum height (in pixels) for a bbox to be considered "scrollbar-like" (default 50.0).
    pub scrollbar_min_height: f64,
}

impl Default for NoiseConfig {
    fn default() -> Self {
        Self {
            max_symbol_length: 1,
            max_short_length: 3,
            tiny_bbox_area: 100.0,
            confidence_floor: 0.5,
            border_margin_px: 20.0,
            scrollbar_max_width: 10.0,
            scrollbar_min_height: 50.0,
        }
    }
}

/// Input row for noise diagnostics.
///
/// This is a minimal view of an OCR row, containing only the fields
/// needed for mechanical noise counting. No semantic interpretation.
#[derive(Debug, Clone)]
pub struct OcrRowForDiag {
    /// The recognized text.
    pub text: String,
    /// Raw OCR confidence (0.0..1.0).
    pub confidence: f64,
    /// Bounding box: (x1, y1, x2, y2) in pixel coordinates.
    pub bbox: (i32, i32, i32, i32),
}

impl OcrRowForDiag {
    /// Create from an `OcrHitFact`.
    pub fn from_hit(hit: &crate::types::OcrHitFact) -> Self {
        Self {
            text: hit.text.clone(),
            confidence: hit.confidence,
            bbox: (hit.bbox_x1, hit.bbox_y1, hit.bbox_x2, hit.bbox_y2),
        }
    }

    /// Create from an `OcrLine` (ocr_cleaning module).
    pub fn from_line(line: &super::ocr_cleaning::OcrLine) -> Self {
        Self {
            text: line.text.clone(),
            confidence: line.confidence,
            bbox: line.bbox,
        }
    }

    /// Bbox width in pixels.
    fn width(&self) -> i32 {
        (self.bbox.2 - self.bbox.0).max(0)
    }

    /// Bbox height in pixels.
    fn height(&self) -> i32 {
        (self.bbox.3 - self.bbox.1).max(0)
    }

    /// Bbox area in pixels².
    fn area(&self) -> f64 {
        self.width() as f64 * self.height() as f64
    }
}

/// Diagnostic counts for OCR noise categories.
///
/// All fields are mechanical tallies. A row can appear in multiple categories
/// (e.g., a single-symbol row is also a very-short row).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NoiseDiagnostics {
    /// Total rows examined.
    pub total_rows: usize,
    /// Rows with text length == 1.
    pub single_symbol_rows: usize,
    /// Rows with text length <= 3.
    pub very_short_rows: usize,
    /// Rows with bbox area < tiny_bbox_area threshold.
    pub tiny_bbox_rows: usize,
    /// Rows with confidence < confidence_floor.
    pub low_confidence_rows: usize,
    /// Rows near the window border (within border_margin_px of bbox edges).
    pub rows_near_window_border: usize,
    /// Rows with scrollbar-like geometry (narrow and tall).
    pub scrollbar_like_rows: usize,
    /// Rows not in any noise category (clean).
    pub clean_rows: usize,
}

/// Diagnose noise in OCR rows.
///
/// Purely mechanical counting — no semantic judgment.
/// Does NOT delete or modify any rows.
///
/// `window_size` is the (width, height) of the window/viewport in pixels.
/// If `None`, the "near window border" category is skipped (count = 0).
pub fn diagnose_noise(
    rows: &[OcrRowForDiag],
    config: &NoiseConfig,
    window_size: Option<(i32, i32)>,
) -> NoiseDiagnostics {
    let mut diag = NoiseDiagnostics {
        total_rows: rows.len(),
        ..Default::default()
    };

    let mut clean_count = 0usize;

    for row in rows {
        let mut is_noise = false;

        // 1. Single symbol
        if row.text.len() <= config.max_symbol_length {
            diag.single_symbol_rows += 1;
            is_noise = true;
        }

        // 2. Very short
        if row.text.len() <= config.max_short_length {
            diag.very_short_rows += 1;
            is_noise = true;
        }

        // 3. Tiny bbox
        if row.area() < config.tiny_bbox_area {
            diag.tiny_bbox_rows += 1;
            is_noise = true;
        }

        // 4. Low confidence
        if row.confidence < config.confidence_floor {
            diag.low_confidence_rows += 1;
            is_noise = true;
        }

        // 5. Near window border
        if let Some((win_w, win_h)) = window_size {
            if is_near_border(row, win_w, win_h, config.border_margin_px) {
                diag.rows_near_window_border += 1;
                is_noise = true;
            }
        }

        // 6. Scrollbar-like geometry
        if row.width() as f64 <= config.scrollbar_max_width
            && row.height() as f64 >= config.scrollbar_min_height
        {
            diag.scrollbar_like_rows += 1;
            is_noise = true;
        }

        if !is_noise {
            clean_count += 1;
        }
    }

    diag.clean_rows = clean_count;
    diag
}

/// Check if a row's bbox is near the window border.
///
/// "Near" means any bbox edge is within `margin_px` of the corresponding
/// window edge (left, top, right, or bottom).
fn is_near_border(row: &OcrRowForDiag, win_w: i32, win_h: i32, margin_px: f64) -> bool {
    let margin = margin_px as i32;
    row.bbox.0 <= margin           // near left
        || row.bbox.1 <= margin    // near top
        || row.bbox.2 >= win_w - margin  // near right
        || row.bbox.3 >= win_h - margin // near bottom
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_row(text: &str, confidence: f64, x1: i32, y1: i32, x2: i32, y2: i32) -> OcrRowForDiag {
        OcrRowForDiag {
            text: text.to_string(),
            confidence,
            bbox: (x1, y1, x2, y2),
        }
    }

    #[test]
    fn empty_input() {
        let diag = diagnose_noise(&[], &NoiseConfig::default(), None);
        assert_eq!(diag.total_rows, 0);
        assert_eq!(diag.clean_rows, 0);
    }

    #[test]
    fn single_symbol_rows() {
        let rows = vec![
            make_row("x", 0.9, 0, 0, 10, 10),
            make_row("hello world", 0.9, 0, 0, 100, 20),
        ];
        let diag = diagnose_noise(&rows, &NoiseConfig::default(), None);
        assert_eq!(diag.total_rows, 2);
        assert_eq!(diag.single_symbol_rows, 1);
        assert_eq!(diag.very_short_rows, 1); // "x" is also very short
    }

    #[test]
    fn very_short_rows() {
        let rows = vec![
            make_row("ab", 0.9, 0, 0, 50, 20),
            make_row("hello", 0.9, 0, 0, 100, 20),
        ];
        let diag = diagnose_noise(&rows, &NoiseConfig::default(), None);
        assert_eq!(diag.very_short_rows, 1);
        assert_eq!(diag.single_symbol_rows, 0); // "ab" is not single symbol
    }

    #[test]
    fn tiny_bbox_rows() {
        // Area = 9*10 = 90 < 100
        let rows = vec![
            make_row("tiny", 0.9, 0, 0, 9, 10),
            make_row("big", 0.9, 0, 0, 100, 100), // area = 10000
        ];
        let diag = diagnose_noise(&rows, &NoiseConfig::default(), None);
        assert_eq!(diag.tiny_bbox_rows, 1);
    }

    #[test]
    fn low_confidence_rows() {
        let rows = vec![
            make_row("low", 0.3, 0, 0, 100, 20),
            make_row("high", 0.9, 0, 0, 100, 20),
            make_row("at_floor", 0.5, 0, 0, 100, 20), // exactly at floor, not below
        ];
        let diag = diagnose_noise(&rows, &NoiseConfig::default(), None);
        assert_eq!(diag.low_confidence_rows, 1);
    }

    #[test]
    fn near_border_rows() {
        // Window 1920x1080, margin 20px
        let rows = vec![
            make_row("left_border", 0.9, 0, 100, 50, 120), // x1=0, near left
            make_row("top_border", 0.9, 100, 0, 150, 20),  // y1=0, near top
            make_row("right_border", 0.9, 1900, 100, 1920, 120), // x2=1920, near right
            make_row("bottom_border", 0.9, 100, 1060, 150, 1080), // y2=1080, near bottom
            make_row("center", 0.9, 500, 500, 600, 520),   // not near any border
        ];
        let diag = diagnose_noise(&rows, &NoiseConfig::default(), Some((1920, 1080)));
        assert_eq!(diag.rows_near_window_border, 4);
    }

    #[test]
    fn scrollbar_like_rows() {
        // Width=5 (< 10), Height=100 (> 50) -> scrollbar-like
        let rows = vec![
            make_row("|", 0.9, 100, 0, 105, 100),
            make_row("text", 0.9, 0, 0, 100, 20), // width=100, not scrollbar-like
        ];
        let diag = diagnose_noise(&rows, &NoiseConfig::default(), None);
        assert_eq!(diag.scrollbar_like_rows, 1);
    }

    #[test]
    fn clean_rows_count() {
        // A row with long text, good confidence, normal bbox, not near border
        let rows = vec![
            make_row("This is a normal line of text", 0.95, 100, 100, 500, 120),
            make_row("x", 0.3, 0, 0, 5, 100), // multiple noise categories
        ];
        let diag = diagnose_noise(&rows, &NoiseConfig::default(), Some((1920, 1080)));
        assert_eq!(diag.total_rows, 2);
        assert_eq!(diag.clean_rows, 1);
    }

    #[test]
    fn custom_config() {
        let config = NoiseConfig {
            max_symbol_length: 2,
            max_short_length: 5,
            tiny_bbox_area: 200.0,
            confidence_floor: 0.7,
            border_margin_px: 50.0,
            scrollbar_max_width: 15.0,
            scrollbar_min_height: 30.0,
        };
        let rows = vec![
            make_row("ab", 0.9, 0, 0, 100, 20), // len=2, single with custom config
            make_row("hi", 0.6, 0, 0, 100, 20), // low confidence with custom config
        ];
        let diag = diagnose_noise(&rows, &config, None);
        assert_eq!(diag.single_symbol_rows, 2);
        assert_eq!(diag.low_confidence_rows, 1);
    }

    #[test]
    fn multiple_categories_overlap() {
        // A row that is: single symbol, very short, tiny bbox, low confidence, scrollbar-like
        let rows = vec![make_row("x", 0.1, 0, 0, 5, 100)];
        let diag = diagnose_noise(&rows, &NoiseConfig::default(), Some((1920, 1080)));
        assert_eq!(diag.single_symbol_rows, 1);
        assert_eq!(diag.very_short_rows, 1);
        // area = 5*100 = 500, which is NOT < tiny_bbox_area default (100), so tiny_bbox_rows = 0
        assert_eq!(diag.tiny_bbox_rows, 0);
        assert_eq!(diag.low_confidence_rows, 1);
        assert_eq!(diag.scrollbar_like_rows, 1); // width=5, height=100
        assert_eq!(diag.clean_rows, 0);
    }

    #[test]
    fn from_hit_conversion() {
        use crate::types::OcrHitFact;
        let hit = OcrHitFact {
            frame_id: "frame_001".to_string(),
            text: "hello".to_string(),
            bbox_x1: 10,
            bbox_y1: 20,
            bbox_x2: 110,
            bbox_y2: 40,
            confidence: 0.85,
            source: "paddle".to_string(),
        };
        let row = OcrRowForDiag::from_hit(&hit);
        assert_eq!(row.text, "hello");
        assert_eq!(row.confidence, 0.85);
        assert_eq!(row.bbox, (10, 20, 110, 40));
    }
}
