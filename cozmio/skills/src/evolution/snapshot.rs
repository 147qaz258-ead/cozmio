use std::fs;
use std::path::{Path, PathBuf};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::ledger::{string_source_ref, SkillUsageLedger};
use super::schemas::SKILL_SNAPSHOT_SCHEMA_VERSION;
use super::types::{SkillRootKind, SkillSnapshotManifest, SkillUsageEvent};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillSnapshotFile {
    pub source_rel_path: String,
    pub snapshot_rel_path: String,
    pub size_bytes: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillSnapshotLedgerView {
    pub ledger_path: String,
    pub line_count: usize,
    pub byte_cursor: u64,
    pub tail_event_ids: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct SkillSnapshotStore {
    data_dir: PathBuf,
    snapshot_root: PathBuf,
    ledger: SkillUsageLedger,
}

impl SkillSnapshotStore {
    pub fn new(data_dir: impl Into<PathBuf>, ledger: SkillUsageLedger) -> Self {
        let data_dir = data_dir.into();
        let snapshot_root = data_dir.join("memory").join("skills").join(".snapshots");
        Self {
            data_dir,
            snapshot_root,
            ledger,
        }
    }

    pub fn create_snapshot(
        &self,
        actor: &str,
        mode: &str,
    ) -> Result<SkillSnapshotManifest, String> {
        if mode == "dry_run" || mode == "review" {
            return Err("dry_run and review modes must not create snapshots".to_string());
        }

        let snapshot_id = format!("{}-{}", Utc::now().format("%Y%m%dT%H%M%SZ"), Uuid::new_v4());
        let snapshot_dir = self.snapshot_root.join(&snapshot_id);
        let files_dir = snapshot_dir.join("files");
        fs::create_dir_all(&files_dir)
            .map_err(|err| format!("failed to create snapshot directory: {err}"))?;

        let skills_root = self.skills_root();
        let mut skill_files = Vec::new();
        if skills_root.exists() {
            collect_snapshot_files(&skills_root, &skills_root, &files_dir, &mut skill_files)?;
        }

        skill_files.sort_by(|a, b| a.source_rel_path.cmp(&b.source_rel_path));

        let metadata_refs = skill_files
            .iter()
            .filter(|file| file.source_rel_path.ends_with("/metadata.json"))
            .map(|file| file.source_rel_path.clone())
            .collect();
        let index_refs: Vec<String> = skill_files
            .iter()
            .filter(|file| {
                file.source_rel_path == "index.json" || file.source_rel_path == "index.md"
            })
            .map(|file| file.source_rel_path.clone())
            .collect();
        let ledger_cursor = self.ledger.cursor()?;
        let mut source_refs = vec![string_source_ref(
            "ledger_cursor",
            format!("{}#byte={}", ledger_cursor.path, ledger_cursor.byte_cursor),
        )];
        let mut tail_event_refs: Vec<_> = self
            .ledger
            .read_all()?
            .into_iter()
            .rev()
            .take(20)
            .map(|event| string_source_ref("ledger_event", event.event_id))
            .collect();
        tail_event_refs.reverse();
        source_refs.extend(tail_event_refs);

        let manifest = SkillSnapshotManifest {
            schema_version: SKILL_SNAPSHOT_SCHEMA_VERSION,
            snapshot_id: snapshot_id.clone(),
            created_at: Utc::now().to_rfc3339(),
            root_kind: SkillRootKind::UserRuntime,
            snapshot_path: normalize_path(&snapshot_dir),
            skill_file_refs: skill_files
                .iter()
                .map(|file| file.source_rel_path.clone())
                .collect(),
            metadata_refs,
            index_ref: index_refs.first().cloned(),
            ledger_cursor: Some(format!(
                "{}#lines={};byte={};actor={actor};mode={mode}",
                ledger_cursor.path, ledger_cursor.line_count, ledger_cursor.byte_cursor
            )),
            source_refs,
        };

        let manifest_path = snapshot_dir.join("manifest.json");
        write_json_pretty(&manifest_path, &manifest)?;
        Ok(manifest)
    }

    pub fn read_manifest(&self, snapshot_id: &str) -> Result<SkillSnapshotManifest, String> {
        let path = self.snapshot_root.join(snapshot_id).join("manifest.json");
        let content = fs::read_to_string(&path)
            .map_err(|err| format!("failed to read snapshot manifest: {err}"))?;
        serde_json::from_str(&content).map_err(|err| format!("invalid snapshot manifest: {err}"))
    }

    pub fn rollback(
        &self,
        snapshot_id: &str,
        actor: &str,
    ) -> Result<SkillSnapshotManifest, String> {
        let manifest = self.read_manifest(snapshot_id)?;
        let skills_root = self.skills_root();
        fs::create_dir_all(&skills_root)
            .map_err(|err| format!("failed to create skills root for rollback: {err}"))?;

        for source_rel_path in &manifest.skill_file_refs {
            let snapshot_path = self
                .snapshot_root
                .join(snapshot_id)
                .join("files")
                .join(source_rel_path);
            let target_path = skills_root.join(source_rel_path);
            if let Some(parent) = target_path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|err| format!("failed to create rollback parent: {err}"))?;
            }
            fs::copy(&snapshot_path, &target_path)
                .map_err(|err| format!("failed to restore {source_rel_path}: {err}"))?;
        }

        let mut rolled_back = SkillUsageEvent::rollback("skill_library", snapshot_id);
        rolled_back.note = Some(format!("actor:{actor}"));
        self.ledger.append(&rolled_back)?;

        let mut restored =
            SkillUsageEvent::restored("skill_library", format!("snapshot:{snapshot_id}"));
        restored.note = Some(format!("actor:{actor}"));
        self.ledger.append(&restored)?;

        Ok(manifest)
    }

    fn skills_root(&self) -> PathBuf {
        self.data_dir.join("memory").join("skills")
    }
}

pub fn apply_patch_with_expected_hash(
    path: &Path,
    expected_sha256: &str,
    new_content: &[u8],
) -> Result<(String, String), String> {
    let current = fs::read(path).map_err(|err| format!("failed to read patch target: {err}"))?;
    let old_hash = sha256_hex(&current);
    if old_hash != expected_sha256 {
        return Err(format!(
            "expected hash mismatch: expected {expected_sha256}, found {old_hash}"
        ));
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("failed to create patch parent directory: {err}"))?;
    }
    fs::write(path, new_content).map_err(|err| format!("failed to write patch target: {err}"))?;
    Ok((old_hash, sha256_hex(new_content)))
}

fn collect_snapshot_files(
    root: &Path,
    current: &Path,
    files_dir: &Path,
    out: &mut Vec<SkillSnapshotFile>,
) -> Result<(), String> {
    for entry in
        fs::read_dir(current).map_err(|err| format!("failed to scan skills root: {err}"))?
    {
        let entry = entry.map_err(|err| format!("failed to read skills entry: {err}"))?;
        let path = entry.path();
        let file_name = entry.file_name();
        if file_name.to_string_lossy() == ".snapshots" {
            continue;
        }
        if path.is_dir() {
            collect_snapshot_files(root, &path, files_dir, out)?;
            continue;
        }
        if !path.is_file() {
            continue;
        }

        let rel = path
            .strip_prefix(root)
            .map_err(|err| format!("failed to compute snapshot relative path: {err}"))?;
        let rel_string = rel.to_string_lossy().replace('\\', "/");
        let target = files_dir.join(rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("failed to create snapshot file parent: {err}"))?;
        }
        let bytes =
            fs::read(&path).map_err(|err| format!("failed to read snapshot source file: {err}"))?;
        fs::write(&target, &bytes)
            .map_err(|err| format!("failed to write snapshot file: {err}"))?;
        out.push(SkillSnapshotFile {
            source_rel_path: rel_string.clone(),
            snapshot_rel_path: format!("files/{rel_string}"),
            size_bytes: bytes.len() as u64,
            sha256: sha256_hex(&bytes),
        });
    }
    Ok(())
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

fn normalize_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn write_json_pretty<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("failed to create JSON parent directory: {err}"))?;
    }
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|err| format!("failed to serialize JSON: {err}"))?;
    fs::write(path, bytes).map_err(|err| format!("failed to write JSON: {err}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skills::evolution::types::{SkillUsageEvent, SkillUsageEventKind};

    #[test]
    fn apply_patch_requires_expected_hash() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("SKILL.md");
        fs::write(&path, "old").unwrap();
        let old_hash = sha256_hex(b"old");

        let result = apply_patch_with_expected_hash(&path, &old_hash, b"new").unwrap();

        assert_eq!(result.0, old_hash);
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        assert!(apply_patch_with_expected_hash(&path, "wrong", b"bad").is_err());
    }

    #[test]
    fn snapshot_captures_files_metadata_index_and_ledger_view() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path();
        let skills = data_dir.join("memory").join("skills");
        fs::create_dir_all(skills.join("alpha")).unwrap();
        fs::write(skills.join("alpha").join("SKILL.md"), "# Alpha").unwrap();
        fs::write(skills.join("alpha").join("metadata.json"), "{}").unwrap();
        fs::write(skills.join("index.json"), "[]").unwrap();
        let ledger = SkillUsageLedger::new(skills.join("usage.jsonl"));
        ledger
            .append(&SkillUsageEvent::new("alpha", SkillUsageEventKind::Used))
            .unwrap();

        let store = SkillSnapshotStore::new(data_dir, ledger);
        let manifest = store.create_snapshot("test", "apply").unwrap();

        assert!(manifest
            .skill_file_refs
            .iter()
            .any(|file| file == "alpha/SKILL.md"));
        assert_eq!(manifest.metadata_refs, vec!["alpha/metadata.json"]);
        assert_eq!(manifest.index_ref, Some("index.json".to_string()));
        assert!(manifest
            .ledger_cursor
            .as_deref()
            .is_some_and(|cursor| cursor.contains("lines=1")));
    }

    #[test]
    fn rollback_restores_files_and_appends_audit_events() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path();
        let skills = data_dir.join("memory").join("skills");
        fs::create_dir_all(skills.join("alpha")).unwrap();
        let skill_path = skills.join("alpha").join("SKILL.md");
        let metadata_path = skills.join("alpha").join("metadata.json");
        fs::write(&skill_path, "before").unwrap();
        fs::write(&metadata_path, "{\"v\":1}").unwrap();
        let ledger = SkillUsageLedger::new(skills.join("usage.jsonl"));
        ledger
            .append(&SkillUsageEvent::new("alpha", SkillUsageEventKind::Patched))
            .unwrap();
        let store = SkillSnapshotStore::new(data_dir, ledger.clone());
        let manifest = store.create_snapshot("test", "apply").unwrap();

        fs::write(&skill_path, "after").unwrap();
        fs::write(&metadata_path, "{\"v\":2}").unwrap();
        let before_lines = ledger.cursor().unwrap().line_count;
        store.rollback(&manifest.snapshot_id, "test").unwrap();

        assert_eq!(fs::read_to_string(&skill_path).unwrap(), "before");
        assert_eq!(fs::read_to_string(&metadata_path).unwrap(), "{\"v\":1}");
        let events = ledger.read_all().unwrap();
        assert_eq!(events.len(), before_lines + 2);
        assert_eq!(
            events[events.len() - 2].event_kind,
            SkillUsageEventKind::RolledBack
        );
        assert_eq!(
            events.last().unwrap().event_kind,
            SkillUsageEventKind::Restored
        );
    }

    #[test]
    fn dry_run_and_review_do_not_create_snapshots() {
        let tmp = tempfile::tempdir().unwrap();
        let skills = tmp.path().join("memory").join("skills");
        let ledger = SkillUsageLedger::new(skills.join("usage.jsonl"));
        let store = SkillSnapshotStore::new(tmp.path(), ledger);

        assert!(store.create_snapshot("test", "dry_run").is_err());
        assert!(store.create_snapshot("test", "review").is_err());
    }
}
