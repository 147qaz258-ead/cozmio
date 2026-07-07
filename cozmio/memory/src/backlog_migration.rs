//! Legacy buffer migration to time-segmented backlog.
//!
//! When legacy single-file buffers exist under `memory/packets/buffers/`,
//! this module splits them into backlog segments organized by
//! source_kind + date, preserving the original file under
//! `memory/packets/legacy_buffers/<timestamp>/`.
//!
//! Anchor: `docs/superpowers/plans/2026-06-02-stage1-12b-model-arbitration-and-time-segmented-compression-backlog-plan.md` RP-8

#![allow(deprecated)]

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::packet::{self, CanonicalPacket};

/// Report from a legacy buffer migration run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationReport {
    pub migrated_at: String,
    pub legacy_buffers_found: usize,
    pub segments_created: usize,
    pub total_bytes_migrated: u64,
    pub buffers: Vec<BufferMigrationEntry>,
}

/// Per-buffer migration entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BufferMigrationEntry {
    pub source_kind: String,
    pub legacy_path: String,
    pub byte_count_before: u64,
    pub segments_created: usize,
    pub bytes_migrated: u64,
    pub date_source: String,
}

/// Migrate legacy single-file buffers to time-segmented backlog.
///
/// Steps:
/// 1. Detect non-empty legacy buffers under `memory/packets/buffers/`.
/// 2. Split them into backlog segments by source_kind + current date.
/// 3. Preserve legacy files under `memory/packets/legacy_buffers/<timestamp>/`.
/// 4. Write migration report.
/// 5. Do NOT delete original until segments and report are written.
pub fn migrate_legacy_buffers(data_dir: &Path) -> Result<MigrationReport, String> {
    let paths = super::paths::MemoryRuntimePaths::from_app_paths(
        &crate::utils::paths::AppPaths::new(data_dir),
    );
    let buffers_dir = &paths.packet_buffers_dir;

    if !buffers_dir.exists() {
        return Ok(empty_report());
    }

    let legacy_files: Vec<(String, PathBuf)> =
        ["world-session", "world-day", "world-current", "model-trace"]
            .iter()
            .filter_map(|kind| {
                let path = buffers_dir.join(format!("{}.md", kind));
                if path.exists() {
                    if let Ok(meta) = std::fs::metadata(&path) {
                        if meta.len() > 0 {
                            return Some((kind.to_string(), path));
                        }
                    }
                }
                None
            })
            .collect();

    if legacy_files.is_empty() {
        return Ok(empty_report());
    }

    let timestamp = chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let archive_dir = paths.legacy_buffers_dir.join(&timestamp);
    std::fs::create_dir_all(&archive_dir)
        .map_err(|e| format!("create legacy archive dir failed: {e}"))?;

    let mut report = MigrationReport {
        migrated_at: chrono::Utc::now().to_rfc3339(),
        legacy_buffers_found: legacy_files.len(),
        segments_created: 0,
        total_bytes_migrated: 0,
        buffers: Vec::new(),
    };

    for (source_kind, legacy_path) in &legacy_files {
        match migrate_single_buffer(&paths, &archive_dir, source_kind, legacy_path) {
            Ok(entry) => {
                report.segments_created += entry.segments_created;
                report.total_bytes_migrated += entry.bytes_migrated;
                report.buffers.push(entry);
            }
            Err(e) => {
                log::warn!("[backlog_migration] migrate {} failed: {e}", source_kind);
                report.buffers.push(BufferMigrationEntry {
                    source_kind: source_kind.clone(),
                    legacy_path: legacy_path.to_string_lossy().to_string(),
                    byte_count_before: 0,
                    segments_created: 0,
                    bytes_migrated: 0,
                    date_source: format!("error: {e}"),
                });
            }
        }
    }

    // Write migration report
    let report_path = archive_dir.join("migration_report.json");
    let json = serde_json::to_string_pretty(&report)
        .map_err(|e| format!("serialize migration report: {e}"))?;
    std::fs::write(&report_path, &json).map_err(|e| format!("write migration report: {e}"))?;

    log::info!(
        "[backlog_migration] report written: {} buffers → {} segments",
        report.legacy_buffers_found,
        report.segments_created
    );

    Ok(report)
}

/// Migrate a single legacy buffer file into backlog segments.
fn migrate_single_buffer(
    paths: &super::paths::MemoryRuntimePaths,
    archive_dir: &Path,
    source_kind: &str,
    legacy_path: &Path,
) -> Result<BufferMigrationEntry, String> {
    let content =
        std::fs::read_to_string(legacy_path).map_err(|e| format!("read legacy buffer: {e}"))?;
    let byte_count_before = content.len() as u64;

    if byte_count_before == 0 {
        return Ok(BufferMigrationEntry {
            source_kind: source_kind.to_string(),
            legacy_path: legacy_path.to_string_lossy().to_string(),
            byte_count_before: 0,
            segments_created: 0,
            bytes_migrated: 0,
            date_source: "empty".to_string(),
        });
    }

    // Parse packets from the legacy buffer
    // Legacy format: <!-- packet_id:... source_paths:... content_hash:... estimated_tokens:... -->\n<body>\n\n
    let packets = parse_legacy_buffer(source_kind, &content);

    let mut segments_created = 0;
    let mut bytes_migrated = 0u64;

    for packet in &packets {
        match packet::append_to_backlog_segment(&paths.packet_backlog_dir, packet) {
            Ok(result) => {
                bytes_migrated += packet.body.len() as u64;
                if result.is_new_segment {
                    segments_created += 1;
                }
            }
            Err(e) => {
                log::warn!(
                    "[backlog_migration] append packet {} to backlog failed: {e}",
                    packet.packet_id
                );
            }
        }
    }

    // Archive the legacy file (copy, don't delete yet)
    let archive_path = archive_dir.join(format!("{}.md", source_kind));
    std::fs::copy(legacy_path, &archive_path).map_err(|e| format!("archive legacy buffer: {e}"))?;

    // Now clear the legacy buffer to prevent re-processing
    std::fs::write(legacy_path, "").map_err(|e| format!("clear legacy buffer: {e}"))?;

    Ok(BufferMigrationEntry {
        source_kind: source_kind.to_string(),
        legacy_path: legacy_path.to_string_lossy().to_string(),
        byte_count_before,
        segments_created,
        bytes_migrated,
        date_source: "migration".to_string(),
    })
}

/// Parse packets from a legacy buffer file.
///
/// Legacy format uses HTML comment headers:
/// ```text
/// <!-- packet_id:... source_paths:... content_hash:... estimated_tokens:... -->
/// <body>
///
/// ```
fn parse_legacy_buffer(source_kind: &str, content: &str) -> Vec<CanonicalPacket> {
    let mut packets = Vec::new();
    let re = regex::Regex::new(
        r"<!-- packet_id:(\S+) source_paths:([^\s]*) content_hash:(\S+) estimated_tokens:(\d+) -->",
    )
    .unwrap();

    let entries: Vec<&str> = content
        .split("\n\n")
        .filter(|s| !s.trim().is_empty())
        .collect();

    for entry in entries {
        if let Some(caps) = re.captures(entry) {
            let packet_id = caps[1].to_string();
            let source_paths_str = caps[2].to_string();
            let content_hash = caps[3].to_string();
            let estimated_tokens: u32 = caps[4].parse().unwrap_or(0);

            // Extract body (everything after the header line)
            let body = if let Some(header_end) = entry.find("-->\n") {
                entry[header_end + 4..].trim().to_string()
            } else {
                entry.to_string()
            };

            if body.is_empty() {
                continue;
            }

            let source_paths: Vec<String> = source_paths_str
                .split(',')
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .collect();

            let source_refs = super::compression_slice::extract_source_refs_from_text(&body);

            packets.push(CanonicalPacket {
                packet_id,
                created_at: chrono::Utc::now().to_rfc3339(),
                source_kind: source_kind.to_string(),
                source_paths,
                source_refs,
                time_start: None,
                time_end: None,
                body,
                content_hash,
                estimated_tokens,
            });
        }
    }

    packets
}

fn empty_report() -> MigrationReport {
    MigrationReport {
        migrated_at: chrono::Utc::now().to_rfc3339(),
        legacy_buffers_found: 0,
        segments_created: 0,
        total_bytes_migrated: 0,
        buffers: Vec::new(),
    }
}

/// Public helper to extract source refs from text (re-exported for migration).
pub fn extract_source_refs(text: &str) -> Vec<String> {
    super::compression_slice::extract_source_refs_from_text(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_report_when_no_buffers() {
        let dir = tempfile::tempdir().unwrap();
        let report = migrate_legacy_buffers(dir.path()).unwrap();
        assert_eq!(report.legacy_buffers_found, 0);
        assert_eq!(report.segments_created, 0);
    }

    #[test]
    fn parse_legacy_buffer_extracts_packets() {
        let content = r#"<!-- packet_id:test-001 source_paths:session.md content_hash:abc123 estimated_tokens:10 -->
# Session Content
Some text here

<!-- packet_id:test-002 source_paths:day.md content_hash:def456 estimated_tokens:20 -->
# Day Content
More text here

"#;
        let packets = parse_legacy_buffer("world-session", content);
        assert_eq!(packets.len(), 2);
        assert_eq!(packets[0].packet_id, "test-001");
        assert_eq!(packets[0].source_kind, "world-session");
        assert_eq!(packets[0].content_hash, "abc123");
        assert_eq!(packets[0].estimated_tokens, 10);
        assert!(packets[0].body.contains("Session Content"));
        assert_eq!(packets[1].packet_id, "test-002");
    }

    #[test]
    fn parse_legacy_buffer_skips_empty() {
        let content = r#"<!-- packet_id:test-001 source_paths: session.md content_hash:abc123 estimated_tokens:10 -->


"#;
        let packets = parse_legacy_buffer("world-session", content);
        assert_eq!(packets.len(), 0);
    }

    #[test]
    fn migrate_creates_segments_and_archive() {
        let dir = tempfile::tempdir().unwrap();
        let data_dir = dir.path();
        let paths = super::super::paths::MemoryRuntimePaths::from_app_paths(
            &crate::utils::paths::AppPaths::new(data_dir),
        );
        paths.ensure_dirs().unwrap();

        // Write a legacy buffer
        let legacy_content = r#"<!-- packet_id:test-001 source_paths:session.md content_hash:abc123 estimated_tokens:10 -->
# Session Content
Some text here

<!-- packet_id:test-002 source_paths:session.md content_hash:def456 estimated_tokens:20 -->
# More Content
Other text

"#;
        let legacy_path = paths.packet_buffers_dir.join("world-session.md");
        std::fs::write(&legacy_path, legacy_content).unwrap();

        let report = migrate_legacy_buffers(data_dir).unwrap();
        assert_eq!(report.legacy_buffers_found, 1);
        assert!(report.segments_created > 0);
        assert!(report.total_bytes_migrated > 0);

        // Legacy buffer should be cleared
        let cleared = std::fs::read_to_string(&legacy_path).unwrap();
        assert!(cleared.is_empty());

        // Archive should exist
        let archive_entries: Vec<_> = std::fs::read_dir(&paths.legacy_buffers_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .collect();
        assert!(!archive_entries.is_empty());

        // Backlog segments should exist
        let pending = packet::list_pending_backlog_segments(&paths.packet_backlog_dir).unwrap();
        assert!(!pending.is_empty());
    }
}
