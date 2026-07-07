//! Mechanical OCR line reconstruction: merge split detection boxes into
//! complete text lines.
//!
//! This module operates BEFORE ocr_cleaning, at the raw OCR row level.
//! It takes raw OCR boxes and merges those that were split by the OCR
//! engine into complete logical lines.
//!
//! Allowed operations (all mechanical, no semantic judgment):
//! - Normalize boxes into coordinates
//! - Group boxes into visual baselines using y-overlap and vertical center
//! - Sort by x within each baseline
//! - Merge adjacent boxes when horizontal gap is within threshold
//! - Preserve every source OCR row id in the reconstructed line
//! - Emit reconstruction audit counters
//!
//! Forbidden operations:
//! - Correcting recognized characters
//! - Deciding if text is "code" vs "natural language"
//! - Discarding source rows

/// One reconstructed text line, formed by merging one or more split OCR
/// detection boxes.
#[derive(Debug, Clone)]
pub struct ReconstructedLine {
    /// The merged text (boxes joined by space or no-space based on gap).
    pub text: String,
    /// Bounding box of the merged line (union of source boxes).
    pub bbox_x1: f64,
    pub bbox_y1: f64,
    pub bbox_x2: f64,
    pub bbox_y2: f64,
    /// Minimum confidence across all merged boxes.
    pub confidence: f64,
    /// Indices of all source input boxes that contributed to this line.
    /// Used for Bronze traceability.
    pub source_row_ids: Vec<usize>,
}

/// Audit counters for a reconstruction pass. Purely mechanical tallies.
#[derive(Debug, Clone, Default)]
pub struct ReconstructionAudit {
    /// Total input boxes.
    pub input_boxes: usize,
    /// Number of reconstructed lines (output).
    pub reconstructed_lines: usize,
    /// Number of boxes that were merged into multi-box lines.
    /// (A line from 3 boxes contributes 3 to this count.)
    pub merged_boxes: usize,
    /// Number of boxes containing a single symbol (1 visible char).
    pub single_symbol_boxes: usize,
    /// Number of lines that may be truncated (end with incomplete token).
    pub suspected_truncated_lines: usize,
}

/// Raw OCR input box before reconstruction.
#[derive(Debug, Clone)]
pub struct OcrBox {
    /// The recognized text.
    pub text: String,
    /// Bounding box coordinates (pixel values).
    pub bbox_x1: i32,
    pub bbox_y1: i32,
    pub bbox_x2: i32,
    pub bbox_y2: i32,
    /// OCR confidence (0.0..1.0).
    pub confidence: f64,
}

/// Minimum y-overlap fraction (of the shorter box's height) for two boxes
/// to be considered on the same baseline.
const BASELINE_Y_OVERLAP_FRAC: f64 = 0.4;

/// Maximum vertical center distance as a fraction of the median box height
/// for two boxes to be on the same baseline. This handles cases where
/// boxes have very different heights (e.g., subscript/superscript).
const BASELINE_CENTER_DIST_FRAC: f64 = 0.5;

/// Maximum horizontal gap (as a multiple of median character width) for
/// two adjacent boxes on the same baseline to be merged.
const MERGE_GAP_MULTIPLIER: f64 = 1.5;

/// Threshold for deciding space vs no-space join: if the gap is larger
/// than this fraction of median char width, insert a space.
const SPACE_JOIN_FRAC: f64 = 0.5;

/// Trailing characters that suggest a line might be truncated.
const TRUNCATED_SUFFIXES: &[&str] = &["...", "..", "->", "=>", "+", "-", "|"];

/// Reconstruct text lines from raw OCR boxes.
///
/// Algorithm:
/// 1. Filter out empty-text boxes.
/// 2. Group boxes into visual baselines (y-overlap + center distance).
/// 3. Within each baseline, sort by x.
/// 4. Merge adjacent boxes when horizontal gap <= 2x median char width.
/// 5. Emit reconstructed lines + audit counters.
///
/// Returns `(lines, audit)`.
pub fn reconstruct_lines(boxes: Vec<OcrBox>) -> (Vec<ReconstructedLine>, ReconstructionAudit) {
    let mut audit = ReconstructionAudit {
        input_boxes: boxes.len(),
        ..Default::default()
    };

    // Step 1: filter empty text, count single-symbol boxes.
    let indexed: Vec<(usize, OcrBox)> = boxes
        .into_iter()
        .enumerate()
        .filter(|(_, b)| !b.text.trim().is_empty())
        .collect();

    for (_, b) in &indexed {
        let visible_chars = b.text.chars().filter(|c| !c.is_whitespace()).count();
        if visible_chars == 1 {
            audit.single_symbol_boxes += 1;
        }
    }

    if indexed.is_empty() {
        return (Vec::new(), audit);
    }

    // Compute median character width for gap threshold.
    let median_char_width = compute_median_char_width(&indexed);

    // Step 2: group into baselines.
    let baselines = group_into_baselines(indexed);

    // Step 3-4: within each baseline, sort by x and merge adjacent.
    let mut lines: Vec<ReconstructedLine> = Vec::new();

    for baseline in baselines {
        let merged = merge_baseline(baseline, median_char_width);
        lines.extend(merged);
    }

    // Count merged boxes (boxes that ended up in multi-box lines).
    audit.merged_boxes = lines
        .iter()
        .filter(|l| l.source_row_ids.len() > 1)
        .map(|l| l.source_row_ids.len())
        .sum();

    // Count suspected truncated lines.
    audit.suspected_truncated_lines = lines
        .iter()
        .filter(|l| {
            let trimmed = l.text.trim_end();
            TRUNCATED_SUFFIXES.iter().any(|s| trimmed.ends_with(s))
        })
        .count();

    audit.reconstructed_lines = lines.len();

    (lines, audit)
}

/// Compute the median character width across all boxes.
///
/// Character width = box width / text length (in chars). Uses visible
/// (non-whitespace) char count to avoid inflated widths from leading
/// whitespace.
fn compute_median_char_width(indexed: &[(usize, OcrBox)]) -> f64 {
    let mut widths: Vec<f64> = indexed
        .iter()
        .filter_map(|(_, b)| {
            let char_count = b.text.chars().filter(|c| !c.is_whitespace()).count();
            if char_count > 0 {
                let box_width = (b.bbox_x2 - b.bbox_x1).max(1) as f64;
                Some(box_width / char_count as f64)
            } else {
                None
            }
        })
        .collect();

    if widths.is_empty() {
        return 8.0; // sensible default fallback
    }

    widths.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    widths[widths.len() / 2]
}

/// Group boxes into visual baselines.
///
/// Two boxes are on the same baseline if:
/// - Their y-ranges overlap by at least `BASELINE_Y_OVERLAP_FRAC` of the
///   shorter box's height, OR
/// - Their vertical centers are within `BASELINE_CENTER_DIST_FRAC` of the
///   median box height.
///
/// Uses union-find style transitive grouping: if A ~ B and B ~ C, then
/// A, B, C are all on the same baseline.
fn group_into_baselines(indexed: Vec<(usize, OcrBox)>) -> Vec<Vec<(usize, OcrBox)>> {
    if indexed.is_empty() {
        return Vec::new();
    }

    let n = indexed.len();
    let median_height = compute_median_height(&indexed);

    // Union-find: parent[i] = representative of baseline containing box i.
    let mut parent: Vec<usize> = (0..n).collect();

    for i in 0..n {
        for j in (i + 1)..n {
            if on_same_baseline(&indexed[i].1, &indexed[j].1, median_height) {
                union(&mut parent, i, j);
            }
        }
    }

    // Collect groups by representative.
    let mut groups: std::collections::HashMap<usize, Vec<(usize, OcrBox)>> =
        std::collections::HashMap::new();
    for (i, item) in indexed.into_iter().enumerate() {
        let rep = find(&mut parent, i);
        groups.entry(rep).or_default().push(item);
    }

    // Sort groups by their minimum y (topmost baseline first).
    let mut result: Vec<Vec<(usize, OcrBox)>> = groups.into_values().collect();
    result.sort_by(|a, b| {
        let a_min_y = a.iter().map(|(_, b)| b.bbox_y1).min().unwrap_or(0);
        let b_min_y = b.iter().map(|(_, b)| b.bbox_y1).min().unwrap_or(0);
        a_min_y.cmp(&b_min_y)
    });

    result
}

/// Compute median box height across indexed boxes.
fn compute_median_height(indexed: &[(usize, OcrBox)]) -> f64 {
    let mut heights: Vec<f64> = indexed
        .iter()
        .map(|(_, b)| (b.bbox_y2 - b.bbox_y1).max(1) as f64)
        .collect();
    if heights.is_empty() {
        return 20.0; // sensible default
    }
    heights.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    heights[heights.len() / 2]
}

/// Check if two boxes are on the same baseline.
fn on_same_baseline(a: &OcrBox, b: &OcrBox, median_height: f64) -> bool {
    let a_top = a.bbox_y1 as f64;
    let a_bot = a.bbox_y2 as f64;
    let b_top = b.bbox_y1 as f64;
    let b_bot = b.bbox_y2 as f64;

    let a_height = (a_bot - a_top).max(1.0);
    let b_height = (b_bot - b_top).max(1.0);
    let shorter = a_height.min(b_height);

    // Check y-overlap.
    let overlap = (a_bot.min(b_bot) - a_top.max(b_top)).max(0.0);
    if overlap >= shorter * BASELINE_Y_OVERLAP_FRAC {
        return true;
    }

    // Check vertical center distance.
    let a_center = (a_top + a_bot) / 2.0;
    let b_center = (b_top + b_bot) / 2.0;
    let center_dist = (a_center - b_center).abs();
    if center_dist <= median_height * BASELINE_CENTER_DIST_FRAC {
        return true;
    }

    false
}

/// Union-find: find with path compression.
fn find(parent: &mut [usize], i: usize) -> usize {
    if parent[i] != i {
        parent[i] = find(parent, parent[i]);
    }
    parent[i]
}

/// Union-find: union by setting one parent to the other's root.
fn union(parent: &mut [usize], a: usize, b: usize) {
    let ra = find(parent, a);
    let rb = find(parent, b);
    if ra != rb {
        parent[ra] = rb;
    }
}

/// Within a baseline, sort by x and merge adjacent boxes with small gaps.
fn merge_baseline(
    mut baseline: Vec<(usize, OcrBox)>,
    median_char_width: f64,
) -> Vec<ReconstructedLine> {
    if baseline.is_empty() {
        return Vec::new();
    }

    // Sort by x.
    baseline.sort_by(|a, b| a.1.bbox_x1.cmp(&b.1.bbox_x1));

    let gap_threshold = median_char_width * MERGE_GAP_MULTIPLIER;
    let space_threshold = median_char_width * SPACE_JOIN_FRAC;

    let mut lines: Vec<ReconstructedLine> = Vec::new();
    let mut current = start_line(&baseline[0]);

    for item in baseline.iter().skip(1) {
        let gap = (item.1.bbox_x1 - current.bbox_x2 as i32) as f64;

        if gap <= gap_threshold {
            // Merge: extend current line.
            let current_ends_cjk = current.text.chars().last().map_or(false, is_cjk);
            let next_starts_cjk = item.1.text.chars().next().map_or(false, is_cjk);

            // Don't add a space if both adjacent characters are CJK, regardless of gap
            let joiner = if gap > space_threshold && !(current_ends_cjk && next_starts_cjk) {
                " "
            } else {
                ""
            };
            current.text.push_str(joiner);
            current.text.push_str(&item.1.text);
            current.bbox_x2 = current.bbox_x2.max(item.1.bbox_x2 as f64);
            current.bbox_y1 = current.bbox_y1.min(item.1.bbox_y1 as f64);
            current.bbox_y2 = current.bbox_y2.max(item.1.bbox_y2 as f64);
            current.confidence = current.confidence.min(item.1.confidence);
            current.source_row_ids.push(item.0);
        } else {
            // Gap too large: finalize current, start new.
            lines.push(current);
            current = start_line(item);
        }
    }

    lines.push(current);
    lines
}

/// Check if a character is a CJK (Chinese, Japanese, Korean) character or punctuation.
fn is_cjk(c: char) -> bool {
    let u = c as u32;
    // Basic CJK Unified Ideographs block and some common extensions/punctuation
    (u >= 0x4E00 && u <= 0x9FFF) || 
    (u >= 0x3400 && u <= 0x4DBF) || 
    (u >= 0x20000 && u <= 0x2A6DF) ||
    (u >= 0x3000 && u <= 0x303F) || // CJK Symbols and Punctuation
    (u >= 0xFF00 && u <= 0xFFEF) // Halfwidth and Fullwidth Forms (e.g. fullwidth comma/period)
}

/// Start a new ReconstructedLine from a single (index, OcrBox) pair.
fn start_line(item: &(usize, OcrBox)) -> ReconstructedLine {
    ReconstructedLine {
        text: item.1.text.clone(),
        bbox_x1: item.1.bbox_x1 as f64,
        bbox_y1: item.1.bbox_y1 as f64,
        bbox_x2: item.1.bbox_x2 as f64,
        bbox_y2: item.1.bbox_y2 as f64,
        confidence: item.1.confidence,
        source_row_ids: vec![item.0],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_box(text: &str, x1: i32, y1: i32, x2: i32, y2: i32, confidence: f64) -> OcrBox {
        OcrBox {
            text: text.to_string(),
            bbox_x1: x1,
            bbox_y1: y1,
            bbox_x2: x2,
            bbox_y2: y2,
            confidence,
        }
    }

    #[test]
    fn empty_input_returns_empty() {
        let (lines, audit) = reconstruct_lines(vec![]);
        assert!(lines.is_empty());
        assert_eq!(audit.input_boxes, 0);
        assert_eq!(audit.reconstructed_lines, 0);
    }

    #[test]
    fn single_box_passthrough() {
        let boxes = vec![make_box("hello", 0, 0, 100, 20, 0.9)];
        let (lines, audit) = reconstruct_lines(boxes);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "hello");
        assert_eq!(lines[0].source_row_ids, vec![0]);
        assert_eq!(audit.input_boxes, 1);
        assert_eq!(audit.reconstructed_lines, 1);
        assert_eq!(audit.merged_boxes, 0);
    }

    #[test]
    fn empty_text_filtered() {
        let boxes = vec![
            make_box("hello", 0, 0, 100, 20, 0.9),
            make_box("", 0, 30, 100, 50, 0.8),
            make_box("  ", 0, 60, 100, 80, 0.7),
            make_box("world", 0, 90, 100, 110, 0.95),
        ];
        let (lines, audit) = reconstruct_lines(boxes);
        assert_eq!(audit.input_boxes, 4);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "hello");
        assert_eq!(lines[1].text, "world");
    }

    #[test]
    fn split_code_line_merged() {
        // Simulates OCR splitting "fn main() {" into three boxes:
        // "fn" "main(" ") {"
        let boxes = vec![
            make_box("fn", 10, 100, 40, 120, 0.9),
            make_box("main(", 48, 100, 120, 120, 0.85),
            make_box(") {", 128, 100, 170, 120, 0.88),
        ];
        let (lines, audit) = reconstruct_lines(boxes);
        assert_eq!(lines.len(), 1, "should merge into one line");
        assert_eq!(lines[0].source_row_ids, vec![0, 1, 2]);
        assert!(lines[0].text.contains("fn"));
        assert!(lines[0].text.contains("main("));
        assert!(lines[0].text.contains(") {"));
        assert_eq!(audit.merged_boxes, 3);
    }

    #[test]
    fn two_separate_lines_not_merged() {
        // Two lines far apart vertically.
        let boxes = vec![
            make_box("line1", 0, 0, 100, 20, 0.9),
            make_box("line2", 0, 200, 100, 220, 0.9),
        ];
        let (lines, audit) = reconstruct_lines(boxes);
        assert_eq!(lines.len(), 2);
        assert_eq!(audit.reconstructed_lines, 2);
    }

    #[test]
    fn lines_sorted_top_to_bottom_within_baseline() {
        // Two boxes on the same baseline, given in reverse x order.
        let boxes = vec![
            make_box("world", 108, 100, 208, 120, 0.9),
            make_box("hello", 0, 100, 100, 120, 0.9),
        ];
        let (lines, _) = reconstruct_lines(boxes);
        assert_eq!(lines.len(), 1);
        // Should be sorted: hello comes before world.
        assert!(lines[0].text.contains("hello"));
        assert!(lines[0].text.contains("world"));
        // hello should appear before world in the merged text.
        let hello_pos = lines[0].text.find("hello").unwrap();
        let world_pos = lines[0].text.find("world").unwrap();
        assert!(hello_pos < world_pos);
    }

    #[test]
    fn confidence_is_minimum_of_merged() {
        let boxes = vec![
            make_box("a", 0, 0, 50, 20, 0.95),
            make_box("b", 58, 0, 108, 20, 0.3),
        ];
        let (lines, _) = reconstruct_lines(boxes);
        assert_eq!(lines.len(), 1);
        assert!((lines[0].confidence - 0.3).abs() < f64::EPSILON);
    }

    #[test]
    fn single_symbol_boxes_counted() {
        let boxes = vec![
            make_box("+", 0, 0, 10, 20, 0.9),
            make_box("x", 20, 0, 30, 20, 0.8),
            make_box("hello world", 40, 0, 200, 20, 0.95),
        ];
        let (_, audit) = reconstruct_lines(boxes);
        assert_eq!(audit.single_symbol_boxes, 2);
    }

    #[test]
    fn truncated_lines_detected() {
        let boxes = vec![
            make_box("result->", 0, 0, 100, 20, 0.9),
            make_box("if (x...", 0, 30, 100, 50, 0.8),
            make_box("normal line", 0, 60, 100, 80, 0.9),
        ];
        let (_, audit) = reconstruct_lines(boxes);
        assert_eq!(audit.suspected_truncated_lines, 2);
    }

    #[test]
    fn large_horizontal_gap_not_merged() {
        // Two boxes on same baseline but far apart horizontally.
        let boxes = vec![
            make_box("left", 0, 100, 60, 120, 0.9),
            make_box("right", 500, 100, 560, 120, 0.9),
        ];
        let (lines, _) = reconstruct_lines(boxes);
        assert_eq!(lines.len(), 2, "should not merge with large gap");
    }

    #[test]
    fn bbox_union_correct() {
        let boxes = vec![
            make_box("a", 10, 50, 50, 70, 0.9),
            make_box("b", 60, 40, 100, 80, 0.8),
        ];
        let (lines, _) = reconstruct_lines(boxes);
        assert_eq!(lines.len(), 1);
        assert!((lines[0].bbox_x1 - 10.0).abs() < f64::EPSILON);
        assert!((lines[0].bbox_y1 - 40.0).abs() < f64::EPSILON);
        assert!((lines[0].bbox_x2 - 100.0).abs() < f64::EPSILON);
        assert!((lines[0].bbox_y2 - 80.0).abs() < f64::EPSILON);
    }

    #[test]
    fn source_row_ids_preserved_across_merge() {
        let boxes = vec![
            make_box("a", 0, 0, 20, 20, 0.9),     // index 0
            make_box("b", 28, 0, 48, 20, 0.8),    // index 1
            make_box("c", 56, 0, 76, 20, 0.7),    // index 2
            make_box("d", 200, 0, 220, 20, 0.95), // index 3 (far away)
        ];
        let (lines, _) = reconstruct_lines(boxes);
        assert_eq!(lines.len(), 2);
        // First line should contain indices 0, 1, 2.
        assert_eq!(lines[0].source_row_ids, vec![0, 1, 2]);
        // Second line should contain index 3.
        assert_eq!(lines[1].source_row_ids, vec![3]);
    }

    #[test]
    fn no_space_for_tight_gap() {
        // Two boxes with very small gap (likely parts of same word).
        let boxes = vec![
            make_box("hel", 0, 0, 30, 20, 0.9),
            make_box("lo", 32, 0, 55, 20, 0.9),
        ];
        let (lines, _) = reconstruct_lines(boxes);
        assert_eq!(lines.len(), 1);
        // Gap is 2px, median char width ~10px, so no space.
        assert_eq!(lines[0].text, "hello");
    }

    #[test]
    fn space_inserted_for_larger_gap() {
        // Two boxes with enough gap to warrant a space.
        let boxes = vec![
            make_box("hello", 0, 0, 50, 20, 0.9),
            make_box("world", 60, 0, 110, 20, 0.9),
        ];
        let (lines, _) = reconstruct_lines(boxes);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "hello world");
    }

    #[test]
    fn cjk_no_space_for_large_gap() {
        // Two CJK boxes with enough gap that would normally warrant a space.
        let boxes = vec![
            make_box("实", 0, 0, 20, 20, 0.9),
            make_box("现", 35, 0, 55, 20, 0.9), // gap = 15, which is > SPACE_JOIN_FRAC (10)
        ];
        let (lines, _) = reconstruct_lines(boxes);
        assert_eq!(lines.len(), 1);
        // Because both are CJK, there should be no space.
        assert_eq!(lines[0].text, "实现");
    }
}
