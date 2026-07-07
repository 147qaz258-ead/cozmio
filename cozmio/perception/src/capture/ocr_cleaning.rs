//! Mechanical OCR cleaning for world projection (Silver layer).
//!
//! Allowed operations (all mechanical, no semantic judgment):
//! - Drop empty text lines
//! - Preserve raw confidence and source row id
//! - Group lines into regions using bounding box proximity
//! - Sort within region by geometry (y then x)
//! - Exclude lines below confidence threshold from Gold output
//!   while counting them in audit
//!
//! Forbidden operations:
//! - Deciding user intent
//! - Deciding task stage
//! - Deciding text importance
//! - Summarizing content in code

/// One OCR line with its full provenance.
#[derive(Debug, Clone)]
pub struct OcrLine {
    /// The recognized text. May be empty (dropped during cleaning).
    pub text: String,
    /// Raw OCR confidence (0.0..1.0).
    pub confidence: f64,
    /// Bounding box: (x1, y1, x2, y2) in pixel coordinates.
    pub bbox: (i32, i32, i32, i32),
    /// Source frame ID from the database.
    pub source_frame_id: String,
    /// Source row ID from the database (for Bronze traceability).
    pub source_rowid: i64,
}

/// Result of cleaning: one region of spatially grouped OCR lines.
#[derive(Debug, Clone)]
pub struct CleanedOcrRegion {
    /// Lines in this region, sorted by (y, x).
    pub lines: Vec<OcrLine>,
}

/// Audit counters for a cleaning pass. Purely mechanical tallies.
#[derive(Debug, Clone, Default)]
pub struct OcrCleaningAudit {
    /// Total lines fed in.
    pub total_input: usize,
    /// Lines dropped because text was empty/whitespace.
    pub dropped_empty: usize,
    /// Lines excluded from Gold output due to low confidence.
    /// These are still counted here for audit but not rendered.
    pub excluded_low_confidence: usize,
    /// Lines that passed all filters and appear in regions.
    pub kept_in_gold: usize,
    /// Number of regions formed.
    pub region_count: usize,
}

/// Threshold in pixels for vertical proximity: two lines whose y-ranges
/// overlap or are within this gap belong to the same region.
const REGION_Y_GAP: i32 = 15;

/// Minimum x-overlap fraction (of the narrower box's width) for two lines
/// to be considered in the same column. Below this, they are separate
/// regions (e.g., two-column layout).
const COLUMN_X_OVERLAP_FRAC: f64 = 0.3;

/// Clean OCR lines for world projection.
///
/// 1. Drop lines with empty/whitespace-only text.
/// 2. Group remaining lines into regions by bounding box proximity.
/// 3. Within each region, sort by (bbox_y1, bbox_x1).
/// 4. Return regions + audit counters.
///
/// The confidence floor is applied at render time (not here) so that
/// Bronze retains all data. This function only does spatial grouping
/// and empty-text removal.
pub fn clean_ocr_lines(lines: Vec<OcrLine>) -> (Vec<CleanedOcrRegion>, OcrCleaningAudit) {
    let mut audit = OcrCleaningAudit {
        total_input: lines.len(),
        ..Default::default()
    };

    // Step 1: drop empty text.
    let non_empty: Vec<OcrLine> = lines
        .into_iter()
        .filter(|l| !l.text.trim().is_empty())
        .collect();
    audit.dropped_empty = audit.total_input - non_empty.len();

    if non_empty.is_empty() {
        audit.kept_in_gold = 0;
        audit.region_count = 0;
        return (Vec::new(), audit);
    }

    // Step 2: group into regions by bounding box proximity.
    let regions = group_into_regions(non_empty);
    audit.region_count = regions.len();

    // Count lines kept (all non-empty lines go into regions; confidence
    // filtering happens at render time).
    audit.kept_in_gold = regions.iter().map(|r| r.lines.len()).sum();

    (regions, audit)
}

/// Filter regions for Gold output: exclude lines below confidence floor.
///
/// Returns the text joined by newlines, suitable for the world projection.
/// Lines below the floor are excluded from output but their count is
/// returned in the audit.
pub fn render_regions_for_gold(
    regions: &[CleanedOcrRegion],
    confidence_floor: f64,
) -> (String, OcrCleaningAudit) {
    let mut audit = OcrCleaningAudit::default();
    let mut output_lines: Vec<String> = Vec::new();

    for region in regions {
        for line in &region.lines {
            audit.total_input += 1;
            if line.text.trim().is_empty() {
                audit.dropped_empty += 1;
                continue;
            }
            if line.confidence < confidence_floor {
                audit.excluded_low_confidence += 1;
                continue;
            }
            audit.kept_in_gold += 1;
            output_lines.push(line.text.clone());
        }
    }
    audit.region_count = regions.len();

    (output_lines.join("\n"), audit)
}

/// Group lines into regions using bounding box proximity.
///
/// Two lines belong to the same region if:
/// - Their y-ranges overlap or are within `REGION_Y_GAP` of each other, AND
/// - Their x-ranges have sufficient overlap (same column) OR they are
///   vertically adjacent (stacked text).
///
/// This prevents two-column text from interleaving while keeping
/// multi-line paragraphs in the same region.
fn group_into_regions(mut lines: Vec<OcrLine>) -> Vec<CleanedOcrRegion> {
    if lines.is_empty() {
        return Vec::new();
    }

    // Pre-sort by y then x for deterministic grouping.
    lines.sort_by(|a, b| a.bbox.1.cmp(&b.bbox.1).then(a.bbox.0.cmp(&b.bbox.0)));

    let mut regions: Vec<Vec<OcrLine>> = Vec::new();

    for line in lines {
        let mut merged_into: Option<usize> = None;

        for (i, region) in regions.iter().enumerate() {
            if can_merge_into_region(&line, region) {
                merged_into = Some(i);
                break;
            }
        }

        match merged_into {
            Some(i) => regions[i].push(line),
            None => regions.push(vec![line]),
        }
    }

    // Sort lines within each region by (y, x).
    for region in &mut regions {
        region.sort_by(|a, b| a.bbox.1.cmp(&b.bbox.1).then(a.bbox.0.cmp(&b.bbox.0)));
    }

    regions
        .into_iter()
        .map(|lines| CleanedOcrRegion { lines })
        .collect()
}

/// Check if a line can merge into an existing region.
///
/// The line must be vertically close to at least one line in the region
/// AND either share x-overlap or be stacked directly below/above.
fn can_merge_into_region(line: &OcrLine, region: &[OcrLine]) -> bool {
    for existing in region {
        if vertically_close(line, existing) && horizontally_aligned(line, existing) {
            return true;
        }
    }
    false
}

/// Two lines are vertically close if their y-ranges overlap or are
/// within `REGION_Y_GAP` pixels.
fn vertically_close(a: &OcrLine, b: &OcrLine) -> bool {
    let a_top = a.bbox.1;
    let a_bot = a.bbox.3;
    let b_top = b.bbox.1;
    let b_bot = b.bbox.3;

    // Overlapping or within gap.
    a_top <= b_bot + REGION_Y_GAP && b_top <= a_bot + REGION_Y_GAP
}

/// Two lines are horizontally aligned if their x-ranges have sufficient
/// overlap (same column) or if one is entirely within the other's x-range.
fn horizontally_aligned(a: &OcrLine, b: &OcrLine) -> bool {
    let a_left = a.bbox.0;
    let a_right = a.bbox.2;
    let b_left = b.bbox.0;
    let b_right = b.bbox.2;

    let overlap = (a_right.min(b_right) - a_left.max(b_left)).max(0) as f64;
    let a_width = (a_right - a_left).max(1) as f64;
    let b_width = (b_right - b_left).max(1) as f64;
    let min_width = a_width.min(b_width);

    overlap / min_width >= COLUMN_X_OVERLAP_FRAC
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_line(text: &str, confidence: f64, x1: i32, y1: i32, x2: i32, y2: i32) -> OcrLine {
        OcrLine {
            text: text.to_string(),
            confidence,
            bbox: (x1, y1, x2, y2),
            source_frame_id: "frame_001".to_string(),
            source_rowid: 0,
        }
    }

    #[test]
    fn empty_text_dropped() {
        let lines = vec![
            make_line("hello", 0.9, 0, 0, 100, 20),
            make_line("", 0.8, 0, 30, 100, 50),
            make_line("   ", 0.7, 0, 60, 100, 80),
            make_line("world", 0.95, 0, 90, 100, 110),
        ];
        let (regions, audit) = clean_ocr_lines(lines);
        assert_eq!(audit.total_input, 4);
        assert_eq!(audit.dropped_empty, 2);
        assert_eq!(audit.kept_in_gold, 2);
        // The two non-empty lines should be in regions.
        let all_text: Vec<&str> = regions
            .iter()
            .flat_map(|r| r.lines.iter().map(|l| l.text.as_str()))
            .collect();
        assert!(all_text.contains(&"hello"));
        assert!(all_text.contains(&"world"));
    }

    #[test]
    fn two_columns_not_interleaved() {
        // Left column: lines at x=0..200
        // Right column: lines at x=300..500
        // Same y-range, but different x — should be separate regions.
        let lines = vec![
            make_line("left_line_1", 0.9, 0, 0, 200, 20),
            make_line("right_line_1", 0.9, 300, 0, 500, 20),
            make_line("left_line_2", 0.9, 0, 30, 200, 50),
            make_line("right_line_2", 0.9, 300, 30, 500, 50),
        ];
        let (regions, audit) = clean_ocr_lines(lines);
        assert_eq!(audit.region_count, 2, "two columns should form 2 regions");

        // Verify each region contains only one column.
        for region in &regions {
            let x_coords: Vec<i32> = region.lines.iter().map(|l| l.bbox.0).collect();
            let all_left = x_coords.iter().all(|&x| x < 250);
            let all_right = x_coords.iter().all(|&x| x >= 250);
            assert!(
                all_left || all_right,
                "region should not mix columns: {:?}",
                x_coords
            );
        }
    }

    #[test]
    fn stacked_lines_same_region() {
        // Multi-line paragraph: same x-range, stacked vertically.
        let lines = vec![
            make_line("line 1", 0.9, 100, 0, 400, 20),
            make_line("line 2", 0.9, 100, 25, 400, 45),
            make_line("line 3", 0.9, 100, 50, 400, 70),
        ];
        let (regions, audit) = clean_ocr_lines(lines);
        assert_eq!(audit.region_count, 1, "stacked lines should form 1 region");
        assert_eq!(regions[0].lines.len(), 3);
    }

    #[test]
    fn confidence_floor_excludes_from_gold() {
        let regions = vec![CleanedOcrRegion {
            lines: vec![
                make_line("high_conf", 0.95, 0, 0, 100, 20),
                make_line("low_conf", 0.3, 0, 30, 100, 50),
                make_line("mid_conf", 0.6, 0, 60, 100, 80),
            ],
        }];
        let (text, audit) = render_regions_for_gold(&regions, 0.5);
        assert!(text.contains("high_conf"));
        assert!(
            !text.contains("low_conf"),
            "low confidence should be excluded"
        );
        assert!(text.contains("mid_conf"));
        assert_eq!(audit.excluded_low_confidence, 1);
        assert_eq!(audit.kept_in_gold, 2);
    }

    #[test]
    fn confidence_floor_default_05() {
        // Lines at exactly 0.5 should pass (>= floor, not >).
        let regions = vec![CleanedOcrRegion {
            lines: vec![
                make_line("at_floor", 0.5, 0, 0, 100, 20),
                make_line("below", 0.49, 0, 30, 100, 50),
            ],
        }];
        let (text, audit) = render_regions_for_gold(&regions, 0.5);
        assert!(text.contains("at_floor"));
        assert!(!text.contains("below"));
        assert_eq!(audit.kept_in_gold, 1);
        assert_eq!(audit.excluded_low_confidence, 1);
    }

    #[test]
    fn empty_input_returns_empty() {
        let (regions, audit) = clean_ocr_lines(vec![]);
        assert!(regions.is_empty());
        assert_eq!(audit.total_input, 0);
        assert_eq!(audit.region_count, 0);
    }

    #[test]
    fn all_empty_text_returns_empty() {
        let lines = vec![
            make_line("", 0.9, 0, 0, 100, 20),
            make_line("  ", 0.8, 0, 30, 100, 50),
        ];
        let (regions, audit) = clean_ocr_lines(lines);
        assert!(regions.is_empty());
        assert_eq!(audit.dropped_empty, 2);
        assert_eq!(audit.kept_in_gold, 0);
    }

    #[test]
    fn sorted_within_region() {
        // Lines added in reverse order; after cleaning they should be
        // sorted by (y, x).
        let lines = vec![
            make_line("third", 0.9, 0, 60, 100, 80),
            make_line("first", 0.9, 0, 0, 100, 20),
            make_line("second", 0.9, 0, 30, 100, 50),
        ];
        let (regions, _) = clean_ocr_lines(lines);
        assert_eq!(regions.len(), 1);
        let texts: Vec<&str> = regions[0].lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(texts, vec!["first", "second", "third"]);
    }

    #[test]
    fn renders_only_high_confidence_in_gold() {
        // Full pipeline: clean then render with confidence floor.
        let lines = vec![
            make_line("visible", 0.9, 0, 0, 200, 20),
            make_line("noise", 0.2, 210, 0, 400, 20),
            make_line("also_visible", 0.8, 0, 30, 200, 50),
        ];
        let (regions, clean_audit) = clean_ocr_lines(lines);
        assert_eq!(clean_audit.total_input, 3);
        assert_eq!(clean_audit.dropped_empty, 0);

        let (text, gold_audit) = render_regions_for_gold(&regions, 0.5);
        assert!(text.contains("visible"));
        assert!(text.contains("also_visible"));
        assert!(!text.contains("noise"));
        assert_eq!(gold_audit.excluded_low_confidence, 1);
    }
}
