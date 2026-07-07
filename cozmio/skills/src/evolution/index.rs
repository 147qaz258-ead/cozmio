//! Compact runtime skill index.
//!
//! The scanner only reads `<data_dir>/memory/skills` and intentionally ignores
//! repository/developer skill roots.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::schemas::SKILL_INDEX_SCHEMA_VERSION;
use super::store::{SkillStore, SkillStoreEntry, SkillStoreEntryKind, SkillStoreError};
use super::types::{
    SkillIndexEntry, SkillLifecycle, SkillMetadata, SkillRootKind, SkillSourceStatus,
};

const INDEX_FILE_NAME: &str = "index.json";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CompactSkillIndex {
    pub root: PathBuf,
    pub entries: Vec<SkillIndexEntry>,
    pub conflicts: Vec<RuntimeSlugConflict>,
    pub similar_candidates: Vec<SimilarSkillCandidate>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeSlugConflict {
    pub slug: String,
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SimilarSkillCandidate {
    pub left_slug: String,
    pub right_slug: String,
    pub reason: String,
}

#[derive(Debug)]
pub enum SkillIndexError {
    Store(SkillStoreError),
    Io {
        path: PathBuf,
        source: io::Error,
    },
    Json {
        path: PathBuf,
        source: serde_json::Error,
    },
}

impl std::fmt::Display for SkillIndexError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Store(source) => write!(f, "{source}"),
            Self::Io { path, source } => write!(f, "{}: {}", path.display(), source),
            Self::Json { path, source } => write!(f, "{}: {}", path.display(), source),
        }
    }
}

impl std::error::Error for SkillIndexError {}

impl From<SkillStoreError> for SkillIndexError {
    fn from(source: SkillStoreError) -> Self {
        Self::Store(source)
    }
}

type Result<T> = std::result::Result<T, SkillIndexError>;

#[derive(Debug, Clone)]
pub struct SkillIndex {
    store: SkillStore,
}

impl SkillIndex {
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        Self {
            store: SkillStore::new(data_dir),
        }
    }

    pub fn rebuild(&self) -> Result<CompactSkillIndex> {
        let root = self.store.runtime_root();
        let store_entries = self.store.list_entries()?;
        let conflicts = find_conflicts(&store_entries);
        let entries = store_entries
            .iter()
            .map(|entry| compact_entry(&self.store, entry))
            .collect::<Result<Vec<_>>>()?;
        let similar_candidates = find_similar_candidates(&store_entries);

        Ok(CompactSkillIndex {
            root,
            entries,
            conflicts,
            similar_candidates,
        })
    }

    pub fn write_compact_index(&self) -> Result<CompactSkillIndex> {
        let index = self.rebuild()?;
        let root = self.store.runtime_root();
        fs::create_dir_all(&root).map_err(|source| SkillIndexError::Io {
            path: root.clone(),
            source,
        })?;
        let path = root.join(INDEX_FILE_NAME);
        let json = serde_json::to_vec_pretty(&index).map_err(|source| SkillIndexError::Json {
            path: path.clone(),
            source,
        })?;
        fs::write(&path, json).map_err(|source| SkillIndexError::Io { path, source })?;
        Ok(index)
    }
}

fn compact_entry(store: &SkillStore, entry: &SkillStoreEntry) -> Result<SkillIndexEntry> {
    let metadata = match entry.kind {
        SkillStoreEntryKind::Runtime => store.read_metadata(&entry.slug)?,
        SkillStoreEntryKind::LegacyMarkdown => None,
    };

    Ok(match metadata {
        Some(metadata) => entry_from_metadata(entry, &metadata),
        None => SkillIndexEntry {
            schema_version: SKILL_INDEX_SCHEMA_VERSION,
            skill_id: super::types::SkillId::new(entry.slug.clone()),
            root_kind: SkillRootKind::UserRuntime,
            display_name: display_name_from_slug(&entry.slug),
            description: None,
            relative_path: normalize_path(&entry.skill_path),
            size_bytes: entry.size_bytes,
            updated_at: String::new(),
            lifecycle: SkillLifecycle::Active,
            pinned: false,
            last_used_at: None,
            use_count: 0,
            view_count: 0,
            source_status: SkillSourceStatus::Available,
            current_hash: entry.current_hash.clone(),
            tags: Vec::new(),
        },
    })
}

fn entry_from_metadata(entry: &SkillStoreEntry, metadata: &SkillMetadata) -> SkillIndexEntry {
    SkillIndexEntry {
        schema_version: SKILL_INDEX_SCHEMA_VERSION,
        skill_id: metadata.skill_id.clone(),
        root_kind: metadata.root_kind,
        display_name: metadata.display_name.clone(),
        description: metadata.description.clone(),
        relative_path: metadata.relative_path.clone(),
        size_bytes: entry.size_bytes,
        updated_at: metadata.updated_at.clone(),
        lifecycle: metadata.lifecycle,
        pinned: metadata.pinned,
        last_used_at: metadata.last_used_at.clone(),
        use_count: metadata.use_count,
        view_count: metadata.view_count,
        source_status: metadata.source_status,
        current_hash: metadata.current_hash.clone(),
        tags: metadata.tags.clone(),
    }
}

fn find_conflicts(entries: &[SkillStoreEntry]) -> Vec<RuntimeSlugConflict> {
    let mut by_slug: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for entry in entries {
        by_slug
            .entry(entry.slug.clone())
            .or_default()
            .push(normalize_path(&entry.skill_path));
    }

    by_slug
        .into_iter()
        .filter_map(|(slug, mut paths)| {
            if paths.len() < 2 {
                return None;
            }
            paths.sort();
            Some(RuntimeSlugConflict { slug, paths })
        })
        .collect()
}

fn find_similar_candidates(entries: &[SkillStoreEntry]) -> Vec<SimilarSkillCandidate> {
    let mut candidates = Vec::new();
    for (left_index, left) in entries.iter().enumerate() {
        for right in entries.iter().skip(left_index + 1) {
            if left.current_hash == right.current_hash {
                candidates.push(SimilarSkillCandidate {
                    left_slug: left.slug.clone(),
                    right_slug: right.slug.clone(),
                    reason: "same_body_hash".to_string(),
                });
                continue;
            }
            if slug_token_overlap(&left.slug, &right.slug) {
                candidates.push(SimilarSkillCandidate {
                    left_slug: left.slug.clone(),
                    right_slug: right.slug.clone(),
                    reason: "slug_token_overlap".to_string(),
                });
            }
        }
    }
    candidates
}

fn slug_token_overlap(left: &str, right: &str) -> bool {
    let left_tokens = slug_tokens(left);
    let right_tokens = slug_tokens(right);
    left_tokens
        .iter()
        .any(|token| token.len() >= 4 && right_tokens.contains(token))
}

fn slug_tokens(slug: &str) -> Vec<String> {
    slug.split(['-', '_'])
        .filter(|token| !token.is_empty())
        .map(|token| token.to_ascii_lowercase())
        .collect()
}

fn normalize_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn display_name_from_slug(slug: &str) -> String {
    slug.split(['-', '_'])
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => {
                    let mut word = first.to_uppercase().collect::<String>();
                    word.push_str(chars.as_str());
                    word
                }
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skills::evolution::store::{SkillStore, SkillWriteRequest};

    #[test]
    fn compact_index_excludes_full_skill_bodies() {
        let temp = tempfile::tempdir().unwrap();
        let store = SkillStore::new(temp.path());
        store
            .write_skill(SkillWriteRequest {
                slug: "compile-check".to_string(),
                body: "# Compile Check\n\nSECRET FULL BODY SHOULD NOT APPEAR".to_string(),
                source_refs: Vec::new(),
            })
            .unwrap();

        let index = SkillIndex::new(temp.path()).write_compact_index().unwrap();
        let encoded = serde_json::to_string(&index).unwrap();
        assert!(!encoded.contains("SECRET FULL BODY SHOULD NOT APPEAR"));
        assert!(encoded.contains("compile-check"));
    }

    #[test]
    fn reports_same_slug_runtime_and_legacy_conflict() {
        let temp = tempfile::tempdir().unwrap();
        let store = SkillStore::new(temp.path());
        store
            .write_skill(SkillWriteRequest {
                slug: "debug-flow".to_string(),
                body: "# Debug Flow\n\nRuntime body.".to_string(),
                source_refs: Vec::new(),
            })
            .unwrap();
        fs::write(store.runtime_root().join("debug-flow.md"), "# Legacy").unwrap();

        let index = SkillIndex::new(temp.path()).rebuild().unwrap();
        assert_eq!(index.conflicts.len(), 1);
        assert_eq!(index.conflicts[0].slug, "debug-flow");
        assert_eq!(index.conflicts[0].paths.len(), 2);
    }

    #[test]
    fn ignores_developer_agents_skills_root() {
        let temp = tempfile::tempdir().unwrap();
        let developer_root = temp.path().join(".agents").join("skills").join("dev-only");
        fs::create_dir_all(&developer_root).unwrap();
        fs::write(developer_root.join("SKILL.md"), "# Dev Only").unwrap();

        let index = SkillIndex::new(temp.path()).rebuild().unwrap();
        assert!(index.entries.is_empty());
        assert!(index.conflicts.is_empty());
    }

    #[test]
    fn similar_entries_are_candidates_not_winners() {
        let temp = tempfile::tempdir().unwrap();
        let store = SkillStore::new(temp.path());
        for slug in ["build-check", "build-review"] {
            store
                .write_skill(SkillWriteRequest {
                    slug: slug.to_string(),
                    body: format!("# {slug}\n\nDifferent body."),
                    source_refs: Vec::new(),
                })
                .unwrap();
        }

        let index = SkillIndex::new(temp.path()).rebuild().unwrap();
        assert_eq!(index.entries.len(), 2);
        assert_eq!(index.similar_candidates.len(), 1);
        assert_eq!(index.similar_candidates[0].reason, "slug_token_overlap");
    }
}
