use std::path::Path;

use serde::{Deserialize, Serialize};

/// Record of a dream loop run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DreamRunRecord {
    pub run_id: String,
    pub run_at: String,
    pub spine_rewritten: bool,
    pub branches_compacted: Vec<String>,
    pub dream_narrative_path: Option<String>,
    pub skill_candidates_written: Vec<String>,
    pub sleep_summaries_consumed: usize,
}

/// Save a dream run record.
pub fn save_dream_record(
    data_dir: &Path,
    date_str: &str,
    record: &DreamRunRecord,
) -> Result<(), String> {
    let paths = super::paths::MemoryRuntimePaths::from_app_paths(
        &crate::utils::paths::AppPaths::new(data_dir),
    );
    let dream_path = paths.dream_path(date_str);

    if let Some(parent) = dream_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create dream dir failed: {e}"))?;
    }

    // Write dream narrative
    let narrative = build_dream_narrative(record);
    let tmp_path = dream_path.with_extension("md.tmp");
    std::fs::write(&tmp_path, &narrative).map_err(|e| format!("write dream tmp failed: {e}"))?;
    std::fs::rename(&tmp_path, &dream_path).map_err(|e| format!("rename dream failed: {e}"))?;

    Ok(())
}

/// Build a human-readable dream narrative from a run record.
fn build_dream_narrative(record: &DreamRunRecord) -> String {
    let mut lines = vec![
        format!("# Dream — {}", record.run_at),
        String::new(),
        format!("Run ID: {}", record.run_id),
        format!(
            "Spine rewritten: {}",
            if record.spine_rewritten { "yes" } else { "no" }
        ),
        format!(
            "Branches compacted: {}",
            if record.branches_compacted.is_empty() {
                "none".to_string()
            } else {
                record.branches_compacted.join(", ")
            }
        ),
        format!(
            "Skill candidates: {}",
            if record.skill_candidates_written.is_empty() {
                "none".to_string()
            } else {
                record.skill_candidates_written.join(", ")
            }
        ),
        format!(
            "Sleep summaries consumed: {}",
            record.sleep_summaries_consumed
        ),
    ];

    if let Some(path) = &record.dream_narrative_path {
        lines.push(format!("Narrative: {path}"));
    }

    lines.join("\n")
}

/// Read a dream narrative from disk.
pub fn read_dream(data_dir: &Path, date_str: &str) -> Option<String> {
    let paths = super::paths::MemoryRuntimePaths::from_app_paths(
        &crate::utils::paths::AppPaths::new(data_dir),
    );
    std::fs::read_to_string(paths.dream_path(date_str)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_dream_record_creates_file() {
        let dir = tempfile::tempdir().unwrap();
        let paths = super::super::paths::MemoryRuntimePaths::from_app_paths(
            &crate::utils::paths::AppPaths::new(dir.path()),
        );
        paths.ensure_dirs().unwrap();

        let record = DreamRunRecord {
            run_id: "dream-001".to_string(),
            run_at: "2026-06-01T03:00:00Z".to_string(),
            spine_rewritten: true,
            branches_compacted: vec!["projects/cozmio.md".to_string()],
            dream_narrative_path: None,
            skill_candidates_written: vec![],
            sleep_summaries_consumed: 3,
        };
        save_dream_record(dir.path(), "2026-06-01", &record).unwrap();

        let dream = read_dream(dir.path(), "2026-06-01").unwrap();
        assert!(dream.contains("Dream"));
        assert!(dream.contains("spine_rewritten"));
    }

    #[test]
    fn read_dream_returns_none_when_missing() {
        let dir = tempfile::tempdir().unwrap();
        assert!(read_dream(dir.path(), "2026-06-01").is_none());
    }

    #[test]
    fn dream_narrative_contains_compacted_branches() {
        let record = DreamRunRecord {
            run_id: "d1".to_string(),
            run_at: "2026-06-01".to_string(),
            spine_rewritten: false,
            branches_compacted: vec!["a.md".to_string(), "b.md".to_string()],
            dream_narrative_path: None,
            skill_candidates_written: vec!["skill-1.md".to_string()],
            sleep_summaries_consumed: 0,
        };
        let narrative = build_dream_narrative(&record);
        assert!(narrative.contains("a.md, b.md"));
        assert!(narrative.contains("skill-1.md"));
    }
}
