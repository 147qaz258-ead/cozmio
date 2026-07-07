//! Migration: import existing memory/*.md files into memory_entries table.
//! RP-10: One-time import, idempotent via content_hash dedup.
//!
//! Gated behind `untranslated` feature because it depends on memory_entries_store.

use std::path::Path;

use super::memory_entries_store::write_entry;
use super::memory_entry::MemoryEntry;

/// Migrate all existing memory/*.md files into memory_entries table.
///
/// Idempotent: content_hash dedup means re-running won't create duplicates.
/// Returns (migrated_count, skipped_count) on success.
pub fn migrate_memory_files(data_dir: &Path) -> Result<(usize, usize), String> {
    let memory_dir = data_dir.join("memory");
    if !memory_dir.exists() {
        log::debug!("[migration] no memory/ directory, nothing to migrate");
        return Ok((0, 0));
    }

    let mut migrated = 0usize;
    let mut skipped = 0usize;

    // Read all .md files in memory/ directory (non-recursive for now)
    let entries =
        std::fs::read_dir(&memory_dir).map_err(|e| format!("Failed to read memory dir: {e}"))?;

    for entry in entries {
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                log::warn!("[migration] skipping unreadable dir entry: {e}");
                skipped += 1;
                continue;
            }
        };

        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("md") {
            continue;
        }

        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unknown");

        let content = match std::fs::read_to_string(&path) {
            Ok(c) => c,
            Err(e) => {
                log::warn!("[migration] failed to read {}: {e}", path.display());
                skipped += 1;
                continue;
            }
        };

        // Skip empty files
        if content.trim().is_empty() {
            log::debug!("[migration] skipping empty file: {file_name}");
            skipped += 1;
            continue;
        }

        // Determine source tag from filename
        let source = match file_name {
            "identity.md" => "migration:identity",
            "working.md" => "migration:working",
            "hot_context.md" => "migration:hot_context",
            _ => "migration:file",
        };

        let tags = vec![file_name.replace(".md", "")];
        let provenance = format!("file:memory/{file_name}");

        // Get file modification time as timestamp
        let timestamp = path
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or_else(|| {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs() as i64
            });

        let mut mem_entry = MemoryEntry::new(source, timestamp, &content, tags);
        mem_entry.provenance = Some(provenance);

        match write_entry(data_dir, &mem_entry) {
            Ok(result) => {
                use super::memory_entry::WriteStatus;
                match result.status {
                    WriteStatus::Written => {
                        log::debug!("[migration] migrated {file_name} -> entry {}", result.id);
                        migrated += 1;
                    }
                    WriteStatus::Deduplicated => {
                        log::debug!("[migration] skipped duplicate: {file_name}");
                        skipped += 1;
                    }
                    WriteStatus::EmptyContent => {
                        log::debug!("[migration] skipped empty content: {file_name}");
                        skipped += 1;
                    }
                    WriteStatus::ValidationError(e) => {
                        log::warn!("[migration] validation error for {file_name}: {e}");
                        skipped += 1;
                    }
                }
            }
            Err(e) => {
                log::warn!("[migration] failed to write {file_name}: {e}");
                skipped += 1;
            }
        }
    }

    log::info!("[migration] complete: {migrated} migrated, {skipped} skipped");
    Ok((migrated, skipped))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_data_dir() -> tempfile::TempDir {
        tempfile::TempDir::new().unwrap()
    }

    #[test]
    fn migrate_empty_dir() {
        let dir = temp_data_dir();
        let (migrated, skipped) = migrate_memory_files(dir.path()).unwrap();
        assert_eq!(migrated, 0);
        assert_eq!(skipped, 0);
    }

    #[test]
    fn migrate_no_memory_dir() {
        let dir = temp_data_dir();
        // No memory/ subdir at all — should return (0, 0) without error
        let (migrated, skipped) = migrate_memory_files(dir.path()).unwrap();
        assert_eq!(migrated, 0);
        assert_eq!(skipped, 0);
    }

    #[test]
    fn migrate_single_file() {
        let dir = temp_data_dir();
        let memory_dir = dir.path().join("memory");
        fs::create_dir_all(&memory_dir).unwrap();
        fs::write(memory_dir.join("identity.md"), "# Identity\nSome content").unwrap();

        let (migrated, skipped) = migrate_memory_files(dir.path()).unwrap();
        assert_eq!(migrated, 1);
        assert_eq!(skipped, 0);
    }

    #[test]
    fn migrate_skips_empty_file() {
        let dir = temp_data_dir();
        let memory_dir = dir.path().join("memory");
        fs::create_dir_all(&memory_dir).unwrap();
        fs::write(memory_dir.join("empty.md"), "   \n  ").unwrap();

        let (migrated, skipped) = migrate_memory_files(dir.path()).unwrap();
        assert_eq!(migrated, 0);
        assert_eq!(skipped, 1);
    }

    #[test]
    fn migrate_is_idempotent() {
        let dir = temp_data_dir();
        let memory_dir = dir.path().join("memory");
        fs::create_dir_all(&memory_dir).unwrap();
        fs::write(memory_dir.join("working.md"), "Working content").unwrap();

        let (m1, _) = migrate_memory_files(dir.path()).unwrap();
        let (m2, s2) = migrate_memory_files(dir.path()).unwrap();

        assert_eq!(m1, 1);
        assert_eq!(m2, 0); // Second run shouldn't migrate anything new
        assert!(s2 > 0); // Should be skipped as duplicate
    }

    #[test]
    fn migrate_skips_non_md_files() {
        let dir = temp_data_dir();
        let memory_dir = dir.path().join("memory");
        fs::create_dir_all(&memory_dir).unwrap();
        fs::write(memory_dir.join("data.json"), "{}").unwrap();
        fs::write(memory_dir.join("notes.md"), "Some notes").unwrap();

        let (migrated, _) = migrate_memory_files(dir.path()).unwrap();
        assert_eq!(migrated, 1); // Only the .md file
    }

    #[test]
    fn migrate_multiple_files() {
        let dir = temp_data_dir();
        let memory_dir = dir.path().join("memory");
        fs::create_dir_all(&memory_dir).unwrap();
        fs::write(memory_dir.join("identity.md"), "Identity content").unwrap();
        fs::write(memory_dir.join("working.md"), "Working content").unwrap();
        fs::write(memory_dir.join("hot_context.md"), "Hot context").unwrap();

        let (migrated, skipped) = migrate_memory_files(dir.path()).unwrap();
        assert_eq!(migrated, 3);
        assert_eq!(skipped, 0);
    }

    #[test]
    fn migrate_assigns_source_by_filename() {
        let dir = temp_data_dir();
        let memory_dir = dir.path().join("memory");
        fs::create_dir_all(&memory_dir).unwrap();
        fs::write(memory_dir.join("identity.md"), "Identity content").unwrap();
        fs::write(memory_dir.join("custom.md"), "Custom content").unwrap();

        // Run migration
        let (migrated, _) = migrate_memory_files(dir.path()).unwrap();
        assert_eq!(migrated, 2);

        // Verify source tags in DB
        let conn = super::super::memory_entries_store::open_entries_db(dir.path()).unwrap();
        let identity_source: String = conn
            .query_row(
                "SELECT source FROM memory_entries WHERE source = 'migration:identity'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(identity_source, "migration:identity");

        let custom_source: String = conn
            .query_row(
                "SELECT source FROM memory_entries WHERE source = 'migration:file'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(custom_source, "migration:file");
    }
}
