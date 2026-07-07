//! Windows OCR engine using Windows.Media.Ocr via the `windows` crate.
//!
//! Replaces the PaddleOCR Python daemon. Outputs line-level text (OcrLine),
//! eliminating the word-level fragmentation of DB/DBNet detectors.
//!
//! RP-7: Dual-engine strategy (en-US + zh-Hans-CN) to prevent fullwidth
//! garbage when the Chinese language pack processes English text. Each line
//! is routed to the engine that matches its script: CJK -> zh-Hans-CN,
//! ASCII/latin -> en-US. Heuristic confidence replaces the old hardcoded 1.0
//! so the cleaning pipeline's 0.5 floor actually filters noise.
//!
//! In windows 0.58, WinRT async operations use `.get()` (blocking) instead of
//! `.await`. The function is therefore synchronous despite calling "Async" APIs.

use std::path::{Path, PathBuf};

use crate::types::OcrHitFact;

// ---------------------------------------------------------------------------
// Platform-independent logic (testable on all platforms)
// ---------------------------------------------------------------------------

/// Compute heuristic confidence for an OCR line based on text content
/// and bounding box dimensions.
///
/// This replaces the old hardcoded 1.0 so the cleaning pipeline's
/// 0.5 confidence floor actually filters noise.
///
/// Rules:
/// - Fullwidth ASCII characters -> 0.4 (language model error marker)
/// - Single character + tiny bbox (<15px wide) -> 0.3 (UI chrome noise)
/// - Multi-character word (2+ chars) -> 0.8 (normal confidence)
/// - Single character, normal size -> 0.6 (uncertain)
pub fn heuristic_confidence(word: &str, bbox_width: f64, _bbox_height: f64) -> f64 {
    // Fullwidth ASCII -> language model error marker
    if is_fullwidth_ascii(word) {
        return 0.4;
    }

    let char_count = word.chars().count();

    // Single character + tiny bbox -> UI chrome noise (x, square, dash)
    if char_count == 1 && bbox_width < 15.0 {
        return 0.3;
    }

    // Normal multi-character word
    if char_count >= 2 {
        return 0.8;
    }

    // Single character, normal size
    0.6
}

/// Detect fullwidth ASCII characters in a string.
///
/// Fullwidth characters are produced when the zh-Hans-CN OCR engine
/// processes English text. For example: A->Ａ, 1->１, (->（.
/// These are in the Unicode range U+FF01..U+FF5E (fullwidth ! to ~)
/// plus U+FF08/U+FF09 (fullwidth parentheses) and U+3000 (ideographic space).
pub fn is_fullwidth_ascii(s: &str) -> bool {
    s.chars().any(|c| {
        ('\u{FF01}'..='\u{FF5E}').contains(&c) // Fullwidth ! to ~
        || c == '\u{FF08}' || c == '\u{FF09}' // Fullwidth ( )
        || c == '\u{3000}' // Ideographic space
    })
}

/// Check if a line contains any CJK characters.
fn line_contains_cjk(text: &str) -> bool {
    text.chars().any(|c| {
        // CJK Unified Ideographs: U+4E00..U+9FFF
        // CJK Unified Ideographs Extension A: U+3400..U+4DBF
        // CJK Compatibility Ideographs: U+F900..U+FAFF
        ('\u{4E00}'..='\u{9FFF}').contains(&c)
            || ('\u{3400}'..='\u{4DBF}').contains(&c)
            || ('\u{F900}'..='\u{FAFF}').contains(&c)
            || ('\u{3000}'..='\u{303F}').contains(&c) // CJK Symbols and Punctuation
                                                      // NOTE: Fullwidth Forms (U+FF00..U+FFEF) deliberately excluded.
                                                      // The zh engine produces fullwidth ASCII (e.g. "Ｈｅｌｌｏ") when it
                                                      // misrecognizes English text. These are NOT CJK — they are ASCII
                                                      // equivalents and must not trigger CJK-path selection in merge.
    })
}

/// Merge results from en-US and zh-Hans-CN engines.
///
/// For each line position, pick the result from the engine whose language
/// matches the line's dominant script:
/// - CJK characters present -> zh-Hans-CN result (better CJK recognition)
/// - Pure ASCII/Latin -> en-US result (no fullwidth garbage)
///
/// Lines are matched by vertical position (y1) with a tolerance of 10px.
/// Unmatched lines from either engine are included as-is.
fn merge_ocr_results(
    en_lines: Vec<OcrHitFact>,
    zh_lines: Option<Vec<OcrHitFact>>,
) -> Vec<OcrHitFact> {
    let Some(zh_lines) = zh_lines else {
        return en_lines; // No Chinese engine, use English only
    };

    if zh_lines.is_empty() {
        return en_lines;
    }

    // Tolerance: 10px vertical gap for matching the same text line.
    const Y_TOLERANCE: i32 = 10;
    // Simple O(n*m) merge -- OCR typically produces <100 lines per frame.
    let mut zh_used: Vec<bool> = vec![false; zh_lines.len()];

    let mut merged: Vec<OcrHitFact> = Vec::new();

    for en_line in &en_lines {
        // Find a zh line at the same vertical position.
        let best_zh_idx = zh_lines
            .iter()
            .enumerate()
            .filter(|(i, _)| !zh_used[*i])
            .filter(|(_, zh)| (zh.bbox_y1 - en_line.bbox_y1).unsigned_abs() < Y_TOLERANCE as u32)
            .min_by_key(|(_, zh)| (zh.bbox_y1 - en_line.bbox_y1).unsigned_abs())
            .map(|(i, _)| i);

        if let Some(zh_idx) = best_zh_idx {
            let zh_line = &zh_lines[zh_idx];
            zh_used[zh_idx] = true;

            // Pick the better result based on script content.
            if line_contains_cjk(&zh_line.text) {
                // CJK content -> zh engine is more accurate.
                merged.push(OcrHitFact {
                    source: "winocr:zh".to_string(),
                    ..zh_line.clone()
                });
            } else if line_contains_cjk(&en_line.text) {
                // en engine somehow produced CJK (unlikely but handle it).
                merged.push(en_line.clone());
            } else {
                // Pure ASCII/Latin -> en engine avoids fullwidth garbage.
                // But check: if en text has fullwidth chars, it's a
                // language-model error -- prefer zh if it's clean.
                if is_fullwidth_ascii(&en_line.text) && !is_fullwidth_ascii(&zh_line.text) {
                    merged.push(OcrHitFact {
                        source: "winocr:zh_fallback".to_string(),
                        ..zh_line.clone()
                    });
                } else {
                    merged.push(en_line.clone());
                }
            }
        } else {
            // No matching zh line -- use en result.
            merged.push(en_line.clone());
        }
    }

    // Add any zh lines that weren't matched (CJK-only content that
    // en-US didn't detect at all).
    for (i, zh_line) in zh_lines.iter().enumerate() {
        if !zh_used.get(i).copied().unwrap_or(false) {
            merged.push(OcrHitFact {
                source: "winocr:zh".to_string(),
                ..zh_line.clone()
            });
        }
    }

    // Sort by position for deterministic output.
    merged.sort_by(|a, b| a.bbox_y1.cmp(&b.bbox_y1).then(a.bbox_x1.cmp(&b.bbox_x1)));

    merged
}

// ---------------------------------------------------------------------------
// Windows-specific implementation
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod imp {
    use super::*;
    use windows::Foundation::Rect;
    use windows::Globalization::Language;
    use windows::Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapFrame, BitmapPixelFormat,
    };
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::{FileAccessMode, StorageFile};

    /// A pair of OCR engines: both optional, at least one must be available.
    ///
    /// On English Windows, only en-US is typically pre-installed.
    /// On Chinese Windows, only zh-Hans-CN is typically pre-installed.
    /// The pair works with whichever engine(s) are available.
    ///
    /// When both are available, lines are routed to the matching engine
    /// based on script detection (ASCII → en-US, CJK → zh-Hans-CN).
    /// When only one is available, all lines use that engine.
    pub struct OcrEnginePair {
        pub en_engine: Option<OcrEngine>,
        pub zh_engine: Option<OcrEngine>,
    }

    impl OcrEnginePair {
        /// Create a dual-engine pair. At least one language pack must be
        /// available. Per the RP-7 plan risk table:
        /// "en-US 语言包未安装 → create_engine_pair() 回退到单引擎（zh-Hans-CN），日志 warn"
        pub fn create() -> Result<Self, String> {
            let en_engine = Language::CreateLanguage(&"en-US".into())
                .ok()
                .and_then(|lang| OcrEngine::TryCreateFromLanguage(&lang).ok());

            let zh_engine = Language::CreateLanguage(&"zh-Hans-CN".into())
                .ok()
                .and_then(|lang| OcrEngine::TryCreateFromLanguage(&lang).ok());

            match (&en_engine, &zh_engine) {
                (Some(_), Some(_)) => {
                    log::info!("[WinOCR] dual engine ready: en-US + zh-Hans-CN");
                }
                (Some(_), None) => {
                    log::warn!(
                        "[WinOCR] zh-Hans-CN language pack not available, \
                         en-US only (Chinese text will not be recognized)"
                    );
                }
                (None, Some(_)) => {
                    log::error!(
                        "[WinOCR] 缺失 en-US 语言包会导致严重的英文识别错误 (l 变成 I, shell 变成 shetl 等)！\n\
                         请务必以管理员身份打开 PowerShell 并运行以下命令安装：\n\
                         Add-WindowsCapability -Online -Name Language.OCR~~~en-US~0.0.1.0"
                    );
                }
                (None, None) => {
                    return Err(
                        "no OCR language pack available: neither en-US nor zh-Hans-CN could be initialized".to_string()
                    );
                }
            }

            Ok(OcrEnginePair {
                en_engine,
                zh_engine,
            })
        }

        /// Run OCR on an image using available engine(s) and merge results.
        ///
        /// Strategy:
        /// - Both available: run both, merge by script (ASCII → en, CJK → zh)
        /// - Only one available: use that engine for all text
        pub fn recognize(
            &self,
            image_path: &Path,
            frame_id: &str,
        ) -> Result<Vec<OcrHitFact>, String> {
            // RP-8: Preprocess the image in-memory for better OCR accuracy.
            let ocr_path = match preprocess_and_save_temp(image_path, frame_id) {
                Ok(path) => path,
                Err(e) => {
                    log::warn!(
                        "[WinOCR] preprocessing failed for {}, using original: {e}",
                        image_path.display()
                    );
                    image_path.to_path_buf()
                }
            };

            // Single-engine fast path: skip merge overhead.
            match (&self.en_engine, &self.zh_engine) {
                (Some(en), None) => {
                    return self.recognize_with_engine(en, &ocr_path, frame_id);
                }
                (None, Some(zh)) => {
                    return self.recognize_with_engine(zh, &ocr_path, frame_id);
                }
                (Some(en), Some(zh)) => {
                    // Dual-engine path: run both and merge.
                    let en_result = self.recognize_with_engine(en, &ocr_path, frame_id)?;
                    let zh_result = self.recognize_with_engine(zh, &ocr_path, frame_id)?;
                    Ok(merge_ocr_results(en_result, Some(zh_result)))
                }
                (None, None) => {
                    // Should not happen — create() would have returned Err.
                    Err("no OCR engine available".to_string())
                }
            }
        }

        /// Run a single engine on an image and return line-level hits.
        fn recognize_with_engine(
            &self,
            engine: &OcrEngine,
            image_path: &Path,
            frame_id: &str,
        ) -> Result<Vec<OcrHitFact>, String> {
            let path_hstring: windows::core::HSTRING = image_path
                .to_str()
                .ok_or("image path is not valid UTF-8")?
                .into();

            let file = StorageFile::GetFileFromPathAsync(&path_hstring)
                .map_err(|e| format!("GetFileFromPathAsync failed: {e}"))?
                .get()
                .map_err(|e| format!("StorageFile open failed: {e}"))?;

            let stream = file
                .OpenAsync(FileAccessMode::Read)
                .map_err(|e| format!("OpenAsync failed: {e}"))?
                .get()
                .map_err(|e| format!("Open stream failed: {e}"))?;

            let decoder = BitmapDecoder::CreateAsync(&stream)
                .map_err(|e| format!("CreateAsync failed: {e}"))?
                .get()
                .map_err(|e| format!("BitmapDecoder create failed: {e}"))?;

            let frame: BitmapFrame = decoder
                .GetFrameAsync(0)
                .map_err(|e| format!("GetFrameAsync failed: {e}"))?
                .get()
                .map_err(|e| format!("GetFrame failed: {e}"))?;

            let bitmap = frame
                .GetSoftwareBitmapConvertedAsync(
                    BitmapPixelFormat::Bgra8,
                    BitmapAlphaMode::Premultiplied,
                )
                .map_err(|e| format!("GetSoftwareBitmapConvertedAsync failed: {e}"))?
                .get()
                .map_err(|e| format!("GetSoftwareBitmap failed: {e}"))?;

            let result = engine
                .RecognizeAsync(&bitmap)
                .map_err(|e| format!("RecognizeAsync failed: {e}"))?
                .get()
                .map_err(|e| format!("OcrEngine recognize failed: {e}"))?;

            let mut hits = Vec::new();
            let lines = result
                .Lines()
                .map_err(|e| format!("get Lines failed: {e}"))?;
            for line in lines {
                let text = line
                    .Text()
                    .map_err(|e| format!("get line Text failed: {e}"))?;
                let text = text.to_string();
                if text.trim().is_empty() {
                    continue;
                }
                // OcrLine has no BoundingRect in windows 0.58; compute from words.
                let rect = line_bounding_rect_from_words(&line);
                let bbox_width = rect.Width as f64;
                let bbox_height = rect.Height as f64;
                let confidence = heuristic_confidence(&text, bbox_width, bbox_height);
                hits.push(OcrHitFact {
                    frame_id: frame_id.to_string(),
                    text,
                    bbox_x1: rect.X as i32,
                    bbox_y1: rect.Y as i32,
                    bbox_x2: (rect.X + rect.Width) as i32,
                    bbox_y2: (rect.Y + rect.Height) as i32,
                    confidence,
                    source: "winocr".to_string(),
                });
            }
            Ok(hits)
        }
    }

    /// Compute the union bounding rect of all words in an OcrLine.
    fn line_bounding_rect_from_words(line: &windows::Media::Ocr::OcrLine) -> Rect {
        let words = match line.Words() {
            Ok(w) => w,
            Err(_) => {
                return Rect {
                    X: 0.0,
                    Y: 0.0,
                    Width: 0.0,
                    Height: 0.0,
                }
            }
        };
        let mut x1 = f32::MAX;
        let mut y1 = f32::MAX;
        let mut x2 = f32::MIN;
        let mut y2 = f32::MIN;
        for word in &words {
            if let Ok(r) = word.BoundingRect() {
                x1 = x1.min(r.X);
                y1 = y1.min(r.Y);
                x2 = x2.max(r.X + r.Width);
                y2 = y2.max(r.Y + r.Height);
            }
        }
        if x1 == f32::MAX {
            Rect {
                X: 0.0,
                Y: 0.0,
                Width: 0.0,
                Height: 0.0,
            }
        } else {
            Rect {
                X: x1,
                Y: y1,
                Width: x2 - x1,
                Height: y2 - y1,
            }
        }
    }

    /// Create a new OcrEnginePair. Public for use by OcrRunner.
    pub fn create_engine_pair() -> Result<OcrEnginePair, String> {
        OcrEnginePair::create()
    }

    /// RP-8: Load the image, apply OCR preprocessing (grayscale + 2x upscale
    /// + contrast enhancement), and save to a temp PNG file. Returns the path
    /// to the preprocessed file. Falls back to the original path on any error.
    fn preprocess_and_save_temp(image_path: &Path, frame_id: &str) -> Result<PathBuf, String> {
        let img = image::open(image_path)
            .map_err(|e| format!("image open for preprocessing failed: {e}"))?;

        let preprocessed = crate::capture::ocr_preprocessing::preprocess_for_ocr(img);

        let tmp_dir = std::env::temp_dir().join("cozmio_ocr_preprocessed");
        let _ = std::fs::create_dir_all(&tmp_dir);
        let tmp_path = tmp_dir.join(format!("{frame_id}_preprocessed.png"));

        preprocessed
            .save(&tmp_path)
            .map_err(|e| format!("preprocessed image save failed: {e}"))?;

        Ok(tmp_path)
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub struct OcrEnginePair;

    impl OcrEnginePair {
        pub fn create() -> Result<Self, String> {
            Err("WinOCR not available on this platform".into())
        }

        pub fn recognize(
            &self,
            _image_path: &Path,
            _frame_id: &str,
        ) -> Result<Vec<OcrHitFact>, String> {
            Err("WinOCR not available on this platform".into())
        }
    }

    pub fn create_engine_pair() -> Result<OcrEnginePair, String> {
        Err("WinOCR not available on this platform".into())
    }
}

pub use imp::create_engine_pair;
pub use imp::OcrEnginePair;

// ---------------------------------------------------------------------------
// Tests (platform-independent)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn make_hit(text: &str, x1: i32, y1: i32, x2: i32, y2: i32, confidence: f64) -> OcrHitFact {
        OcrHitFact {
            frame_id: "test".to_string(),
            text: text.to_string(),
            bbox_x1: x1,
            bbox_y1: y1,
            bbox_x2: x2,
            bbox_y2: y2,
            confidence,
            source: "winocr".to_string(),
        }
    }

    // -- heuristic_confidence tests --

    #[test]
    fn heuristic_confidence_fullwidth_ascii_gets_low_score() {
        // Fullwidth 'A' (U+FF21) should get 0.4
        let fw_a = "\u{FF21}";
        assert!(!fw_a.is_empty());
        let conf = heuristic_confidence(fw_a, 50.0, 20.0);
        assert!(
            (conf - 0.4).abs() < f64::EPSILON,
            "fullwidth ASCII should get 0.4, got {conf}"
        );
    }

    #[test]
    fn heuristic_confidence_fullwidth_digit_gets_low_score() {
        // Fullwidth '1' (U+FF11) should get 0.4
        let conf = heuristic_confidence("\u{FF11}", 30.0, 15.0);
        assert!(
            (conf - 0.4).abs() < f64::EPSILON,
            "fullwidth digit should get 0.4, got {conf}"
        );
    }

    #[test]
    fn heuristic_confidence_single_char_tiny_bbox_is_ui_noise() {
        // Single char + bbox < 15px wide -> 0.3
        let conf = heuristic_confidence("x", 10.0, 10.0);
        assert!(
            (conf - 0.3).abs() < f64::EPSILON,
            "single char tiny bbox should get 0.3, got {conf}"
        );
    }

    #[test]
    fn heuristic_confidence_multi_char_word_is_normal() {
        // 2+ chars -> 0.8
        let conf = heuristic_confidence("Hello", 50.0, 20.0);
        assert!(
            (conf - 0.8).abs() < f64::EPSILON,
            "multi-char word should get 0.8, got {conf}"
        );
    }

    #[test]
    fn heuristic_confidence_single_char_normal_size() {
        // Single char, normal bbox -> 0.6
        let conf = heuristic_confidence("A", 20.0, 20.0);
        assert!(
            (conf - 0.6).abs() < f64::EPSILON,
            "single char normal size should get 0.6, got {conf}"
        );
    }

    #[test]
    fn heuristic_confidence_cjk_multi_char() {
        // CJK text with 2+ chars should get 0.8 (not fullwidth, multi-char)
        let conf = heuristic_confidence("你好世界", 80.0, 20.0);
        assert!(
            (conf - 0.8).abs() < f64::EPSILON,
            "CJK multi-char should get 0.8, got {conf}"
        );
    }

    // -- is_fullwidth_ascii tests --

    #[test]
    fn is_fullwidth_ascii_detects_fullwidth_a() {
        assert!(is_fullwidth_ascii("\u{FF21}")); // Fullwidth A
    }

    #[test]
    fn is_fullwidth_ascii_detects_fullwidth_exclamation() {
        assert!(is_fullwidth_ascii("\u{FF01}")); // Fullwidth !
    }

    #[test]
    fn is_fullwidth_ascii_detects_fullwidth_parentheses() {
        assert!(is_fullwidth_ascii("\u{FF08}")); // Fullwidth (
        assert!(is_fullwidth_ascii("\u{FF09}")); // Fullwidth )
    }

    #[test]
    fn is_fullwidth_ascii_detects_ideographic_space() {
        assert!(is_fullwidth_ascii("\u{3000}"));
    }

    #[test]
    fn is_fullwidth_ascii_rejects_normal_ascii() {
        assert!(!is_fullwidth_ascii("Hello World 123"));
    }

    #[test]
    fn is_fullwidth_ascii_rejects_cjk() {
        assert!(!is_fullwidth_ascii("你好世界"));
    }

    #[test]
    fn is_fullwidth_ascii_detects_mixed_string() {
        // A string with both normal and fullwidth chars
        assert!(is_fullwidth_ascii("Hello\u{FF01}World")); // contains fullwidth !
    }

    // -- merge_ocr_results tests --

    #[test]
    fn merge_returns_en_only_when_no_zh() {
        let en_lines = vec![
            make_hit("Hello", 0, 0, 50, 20, 0.8),
            make_hit("World", 0, 25, 50, 45, 0.8),
        ];
        let merged = merge_ocr_results(en_lines.clone(), None);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].text, "Hello");
        assert_eq!(merged[1].text, "World");
    }

    #[test]
    fn merge_prefers_zh_for_cjk_lines() {
        let en_lines = vec![make_hit("Hello", 0, 0, 50, 20, 0.8)];
        let zh_lines = vec![make_hit("你好世界", 0, 0, 80, 20, 0.8)];
        let merged = merge_ocr_results(en_lines, Some(zh_lines));
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].text, "你好世界");
        assert_eq!(merged[0].source, "winocr:zh");
    }

    #[test]
    fn merge_prefers_en_for_ascii_lines() {
        let en_lines = vec![make_hit("Hello", 0, 0, 50, 20, 0.8)];
        let zh_lines = vec![
            make_hit("Ｈｅｌｌｏ", 0, 0, 80, 20, 0.4), // fullwidth garbage
        ];
        let merged = merge_ocr_results(en_lines, Some(zh_lines));
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].text, "Hello");
        // en result should be preferred (no fullwidth in en, fullwidth in zh)
    }

    #[test]
    fn merge_uses_zh_fallback_when_en_has_fullwidth() {
        // en produced fullwidth garbage, zh produced clean ASCII
        let en_lines = vec![
            make_hit("Ｈｅｌｌｏ", 0, 0, 80, 20, 0.4), // fullwidth
        ];
        let zh_lines = vec![
            make_hit("Hello", 0, 0, 50, 20, 0.8), // clean ASCII
        ];
        let merged = merge_ocr_results(en_lines, Some(zh_lines));
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].text, "Hello");
        assert_eq!(merged[0].source, "winocr:zh_fallback");
    }

    #[test]
    fn merge_adds_unmatched_zh_lines() {
        let en_lines = vec![];
        let zh_lines = vec![make_hit("你好", 0, 0, 50, 20, 0.8)];
        let merged = merge_ocr_results(en_lines, Some(zh_lines));
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].text, "你好");
        assert_eq!(merged[0].source, "winocr:zh");
    }

    #[test]
    fn merge_mixed_script_mixed_lines() {
        // Line 1: English UI text (y=0)
        // Line 2: Chinese content (y=25)
        let en_lines = vec![
            make_hit("File Edit View", 0, 0, 200, 20, 0.8),
            make_hit("???", 0, 25, 100, 45, 0.8), // en engine garbled CJK
        ];
        let zh_lines = vec![
            make_hit("Ｆｉｌｅ", 0, 0, 200, 20, 0.4), // zh engine garbled English
            make_hit("你好世界", 0, 25, 100, 45, 0.8), // zh engine correct CJK
        ];
        let merged = merge_ocr_results(en_lines, Some(zh_lines));
        assert_eq!(merged.len(), 2);
        // Line 1: en has fullwidth garbage, zh has fullwidth garbage too,
        // so en is used (neither is clean for English, but en text is the
        // "preferred" source for non-CJK content)
        assert_eq!(merged[0].text, "File Edit View");
        // Line 2: CJK -> zh
        assert_eq!(merged[1].text, "你好世界");
        assert_eq!(merged[1].source, "winocr:zh");
    }

    // -- line_contains_cjk tests --

    #[test]
    fn line_contains_cjk_detects_hanzi() {
        assert!(line_contains_cjk("你好"));
    }

    #[test]
    fn line_contains_cjk_detects_cjk_punctuation() {
        assert!(line_contains_cjk("、")); // U+3001
    }

    #[test]
    fn line_contains_cjk_rejects_ascii() {
        assert!(!line_contains_cjk("Hello World"));
    }

    #[test]
    fn line_contains_cjk_rejects_latin_diacritics() {
        assert!(!line_contains_cjk("caf\u{00E9}")); // cafe with accent
    }
}
