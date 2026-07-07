use super::*;

fn mkfile(dir: &Path, rel: &str, content: &str) {
    let p = dir.join(rel);
    if let Some(d) = p.parent() {
        fs::create_dir_all(d).unwrap();
    }
    fs::write(&p, content).unwrap();
}
fn mkdir(dir: &Path, rel: &str, files: &[&str]) {
    let d = dir.join(rel);
    fs::create_dir_all(&d).unwrap();
    for f in files {
        fs::write(d.join(f), format!("content of {f}")).unwrap();
    }
}

#[test]
fn delete_old_dirs_renames_when_new_path_has_data() {
    let tmp = tempfile::tempdir().unwrap();
    mkdir(tmp.path(), "fact_stream", &["event1.json"]);
    mkdir(
        tmp.path(),
        "perception/events/fact_stream",
        &["event1.json"],
    );

    let r = delete_old_paths(tmp.path()).unwrap();
    assert_eq!(r.renamed, 1);
    assert!(!tmp.path().join("fact_stream").exists());
    let migrating = tmp.path().join(".migrating");
    assert!(migrating.exists());
    let entries: Vec<_> = fs::read_dir(&migrating).unwrap().collect();
    assert_eq!(entries.len(), 1);
    let name = entries[0].as_ref().unwrap().file_name();
    assert!(name.to_string_lossy().starts_with("fact_stream."));
}

#[test]
fn delete_old_dirs_skips_when_old_missing() {
    let tmp = tempfile::tempdir().unwrap();
    let r = delete_old_paths(tmp.path()).unwrap();
    assert_eq!(r.renamed, 0);
    assert_eq!(r.skipped, OLD_DIRECTORIES.len());
    assert_eq!(r.failed, 0);
}

#[test]
fn delete_old_dirs_skips_when_new_path_empty() {
    let tmp = tempfile::tempdir().unwrap();
    mkdir(tmp.path(), "fact_stream", &["data.json"]);
    fs::create_dir_all(tmp.path().join("perception/events/fact_stream")).unwrap();

    let r = delete_old_paths(tmp.path()).unwrap();
    assert_eq!(r.renamed, 0);
    assert!(tmp.path().join("fact_stream").exists());
}

#[test]
fn delete_old_dirs_skips_when_new_path_missing() {
    let tmp = tempfile::tempdir().unwrap();
    mkdir(tmp.path(), "trace-ledger", &["log1.txt"]);

    let r = delete_old_paths(tmp.path()).unwrap();
    assert_eq!(r.renamed, 0);
    assert!(tmp.path().join("trace-ledger").exists());
}

#[test]
fn delete_old_dirs_writes_audit_report() {
    let tmp = tempfile::tempdir().unwrap();
    delete_old_paths(tmp.path()).unwrap();
    let p = tmp.path().join("output/audit/path_deletion_report.json");
    assert!(p.exists());
    let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(&p).unwrap()).unwrap();
    assert!(v["steps"].is_array());
    assert!(v["renamed"].is_number());
}

#[test]
fn delete_old_dirs_handles_collision() {
    let tmp = tempfile::tempdir().unwrap();
    mkdir(tmp.path(), "archive", &["old_data.txt"]);
    mkdir(tmp.path(), "output/audit/archive", &["new_data.txt"]);

    let r1 = delete_old_paths(tmp.path()).unwrap();
    assert_eq!(r1.renamed, 1);

    mkdir(tmp.path(), "archive", &["more_data.txt"]);

    let r2 = delete_old_paths(tmp.path()).unwrap();
    assert_eq!(r2.renamed, 1);

    let migrating = tmp.path().join(".migrating");
    let entries: Vec<_> = fs::read_dir(&migrating).unwrap().collect();
    assert_eq!(entries.len(), 2);
}

#[test]
fn delete_old_dirs_idempotent() {
    let tmp = tempfile::tempdir().unwrap();
    mkdir(tmp.path(), "gui_uia", &["element.json"]);
    mkdir(tmp.path(), "perception/interaction", &["element.json"]);

    let r1 = delete_old_paths(tmp.path()).unwrap();
    assert_eq!(r1.renamed, 1);

    let r2 = delete_old_paths(tmp.path()).unwrap();
    assert_eq!(r2.renamed, 0);
}

#[test]
fn cleanup_removes_old_entries() {
    let tmp = tempfile::tempdir().unwrap();
    let migrating = tmp.path().join(".migrating");
    fs::create_dir_all(&migrating).unwrap();

    let old_entry = migrating.join("fact_stream.20260618T000000Z");
    fs::create_dir_all(&old_entry).unwrap();
    mkfile(&old_entry, "data.json", "old data");

    let eight_days_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(8 * 86400);
    let ft = filetime::FileTime::from_system_time(eight_days_ago);
    filetime::set_file_mtime(&old_entry, ft).unwrap();

    let r = cleanup_expired_migrations(tmp.path()).unwrap();
    assert_eq!(r.removed.len(), 1);
    assert_eq!(r.removed[0].name, "fact_stream.20260618T000000Z");
    assert!(!old_entry.exists());
    assert!(!migrating.exists());
}

#[test]
fn cleanup_keeps_recent_entries() {
    let tmp = tempfile::tempdir().unwrap();
    let migrating = tmp.path().join(".migrating");
    fs::create_dir_all(&migrating).unwrap();

    let recent = migrating.join("archive.20260625T000000Z");
    fs::create_dir_all(&recent).unwrap();
    mkfile(&recent, "data.txt", "recent");

    let one_day_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(86400);
    let ft = filetime::FileTime::from_system_time(one_day_ago);
    filetime::set_file_mtime(&recent, ft).unwrap();

    let r = cleanup_expired_migrations(tmp.path()).unwrap();
    assert!(r.removed.is_empty());
    assert!(recent.exists());
}

#[test]
fn cleanup_noop_when_no_migrating_dir() {
    let tmp = tempfile::tempdir().unwrap();
    let r = cleanup_expired_migrations(tmp.path()).unwrap();
    assert!(r.removed.is_empty());
}

#[test]
fn cleanup_handles_mix_of_old_and_new() {
    let tmp = tempfile::tempdir().unwrap();
    let migrating = tmp.path().join(".migrating");
    fs::create_dir_all(&migrating).unwrap();

    let old_entry = migrating.join("world.20260610T000000Z");
    fs::create_dir_all(&old_entry).unwrap();
    mkfile(&old_entry, "data.md", "old");
    let old_time = std::time::SystemTime::now() - std::time::Duration::from_secs(10 * 86400);
    filetime::set_file_mtime(&old_entry, filetime::FileTime::from_system_time(old_time)).unwrap();

    let recent = migrating.join("gui_uia.20260625T000000Z");
    fs::create_dir_all(&recent).unwrap();
    mkfile(&recent, "data.json", "recent");

    let r = cleanup_expired_migrations(tmp.path()).unwrap();
    assert_eq!(r.removed.len(), 1);
    assert!(!old_entry.exists());
    assert!(recent.exists());
    assert!(migrating.exists());
}

#[test]
fn dir_has_data_returns_true_for_nonempty() {
    let tmp = tempfile::tempdir().unwrap();
    mkdir(tmp.path(), "sub", &["file.txt"]);
    assert!(dir_has_data(&tmp.path().join("sub")));
}

#[test]
fn dir_has_data_returns_false_for_empty() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path().join("empty");
    fs::create_dir_all(&d).unwrap();
    assert!(!dir_has_data(&d));
}

#[test]
fn dir_has_data_returns_false_for_nonexistent() {
    assert!(!dir_has_data(Path::new("/nonexistent/path")));
}

#[test]
fn dir_has_data_returns_false_for_file() {
    let tmp = tempfile::tempdir().unwrap();
    mkfile(tmp.path(), "afile.txt", "hi");
    assert!(!dir_has_data(&tmp.path().join("afile.txt")));
}

#[test]
fn old_directories_have_distinct_names() {
    let mut seen = std::collections::HashSet::new();
    for &(name, _) in OLD_DIRECTORIES {
        assert!(seen.insert(name), "duplicate old dir name: {}", name);
    }
}
