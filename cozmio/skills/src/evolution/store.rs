//! Runtime skill store for user skills.
//!
//! Product runtime root:
//! `<data_dir>/memory/skills/<slug>/SKILL.md`
//!
//! Legacy bridge:
//! `<data_dir>/memory/skills/*.md` can be read as legacy entries, but this
//! store never rewrites those files.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::schemas::SKILL_METADATA_SCHEMA_VERSION;
use super::types::{
    SkillId, SkillLifecycle, SkillMetadata, SkillRootKind, SkillSourceRef, SkillSourceStatus,
};

const SKILL_FILE_NAME: &str = "SKILL.md";
const METADATA_FILE_NAME: &str = "metadata.json";
const MAX_SLUG_BYTES: usize = 128;
const MAX_SKILL_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone)]
pub struct SkillStore {
    data_dir: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StoredSkill {
    pub slug: String,
    pub skill_path: PathBuf,
    pub metadata_path: PathBuf,
    pub metadata: SkillMetadata,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SkillWriteRequest {
    pub slug: String,
    pub body: String,
    pub source_refs: Vec<SkillSourceRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum SkillStoreEntryKind {
    Runtime,
    LegacyMarkdown,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SkillStoreEntry {
    pub slug: String,
    pub kind: SkillStoreEntryKind,
    pub skill_path: PathBuf,
    pub metadata_path: Option<PathBuf>,
    pub size_bytes: u64,
    pub current_hash: String,
}

#[derive(Debug)]
pub enum SkillStoreError {
    InvalidSlug(String),
    InvalidBody(String),
    Io {
        path: PathBuf,
        source: io::Error,
    },
    Json {
        path: PathBuf,
        source: serde_json::Error,
    },
    MissingSkill(String),
}

impl std::fmt::Display for SkillStoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidSlug(message) => write!(f, "invalid skill slug: {message}"),
            Self::InvalidBody(message) => write!(f, "invalid skill body: {message}"),
            Self::Io { path, source } => write!(f, "{}: {}", path.display(), source),
            Self::Json { path, source } => write!(f, "{}: {}", path.display(), source),
            Self::MissingSkill(slug) => write!(f, "skill not found: {slug}"),
        }
    }
}

impl std::error::Error for SkillStoreError {}

type Result<T> = std::result::Result<T, SkillStoreError>;

impl SkillStore {
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        Self {
            data_dir: data_dir.into(),
        }
    }

    pub fn runtime_root(&self) -> PathBuf {
        self.data_dir.join("memory").join("skills")
    }

    pub fn skill_dir(&self, slug: &str) -> Result<PathBuf> {
        let slug = validate_slug(slug)?;
        Ok(self.runtime_root().join(slug))
    }

    pub fn skill_path(&self, slug: &str) -> Result<PathBuf> {
        Ok(self.skill_dir(slug)?.join(SKILL_FILE_NAME))
    }

    pub fn metadata_path(&self, slug: &str) -> Result<PathBuf> {
        Ok(self.skill_dir(slug)?.join(METADATA_FILE_NAME))
    }

    pub fn write_skill(&self, request: SkillWriteRequest) -> Result<StoredSkill> {
        let slug = validate_slug(&request.slug)?;
        validate_body(&request.body)?;

        let skill_dir = self.skill_dir(&slug)?;
        fs::create_dir_all(&skill_dir).map_err(|source| SkillStoreError::Io {
            path: skill_dir.clone(),
            source,
        })?;

        let skill_path = skill_dir.join(SKILL_FILE_NAME);
        let metadata_path = skill_dir.join(METADATA_FILE_NAME);
        let now = Utc::now().to_rfc3339();
        let current_hash = sha256_hex(request.body.as_bytes());
        let source_status = source_status_from_refs(&request.source_refs);
        let metadata = SkillMetadata {
            schema_version: SKILL_METADATA_SCHEMA_VERSION,
            skill_id: SkillId::new(slug.clone()),
            root_kind: SkillRootKind::UserRuntime,
            display_name: display_name_from_slug(&slug),
            description: None,
            relative_path: relative_runtime_path(&slug, SKILL_FILE_NAME),
            lifecycle: SkillLifecycle::Active,
            pinned: false,
            created_at: now.clone(),
            updated_at: now,
            last_used_at: None,
            use_count: 0,
            view_count: 0,
            patch_count: 0,
            tags: Vec::new(),
            source_refs: request.source_refs,
            source_status,
            current_hash: current_hash.clone(),
            superseded_by: None,
            supersedes: Vec::new(),
        };

        let size_bytes = request.body.len() as u64;
        fs::write(&skill_path, request.body.as_bytes()).map_err(|source| SkillStoreError::Io {
            path: skill_path.clone(),
            source,
        })?;

        let metadata_json =
            serde_json::to_vec_pretty(&metadata).map_err(|source| SkillStoreError::Json {
                path: metadata_path.clone(),
                source,
            })?;
        fs::write(&metadata_path, metadata_json).map_err(|source| SkillStoreError::Io {
            path: metadata_path.clone(),
            source,
        })?;

        Ok(StoredSkill {
            slug,
            skill_path,
            metadata_path,
            metadata,
            size_bytes,
        })
    }

    pub fn read_skill_body(&self, slug: &str) -> Result<String> {
        let slug = validate_slug(slug)?;
        let runtime_path = self.skill_path(&slug)?;
        if runtime_path.exists() {
            return read_to_string(&runtime_path);
        }

        let legacy_path = self.legacy_skill_path(&slug)?;
        if legacy_path.exists() {
            return read_to_string(&legacy_path);
        }

        Err(SkillStoreError::MissingSkill(slug))
    }

    pub fn read_metadata(&self, slug: &str) -> Result<Option<SkillMetadata>> {
        let path = self.metadata_path(slug)?;
        if !path.exists() {
            return Ok(None);
        }
        let bytes = fs::read(&path).map_err(|source| SkillStoreError::Io {
            path: path.clone(),
            source,
        })?;
        serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|source| SkillStoreError::Json { path, source })
    }

    pub fn list_entries(&self) -> Result<Vec<SkillStoreEntry>> {
        let root = self.runtime_root();
        if !root.exists() {
            return Ok(Vec::new());
        }

        let mut entries = Vec::new();
        let read_dir = fs::read_dir(&root).map_err(|source| SkillStoreError::Io {
            path: root.clone(),
            source,
        })?;

        for entry in read_dir.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let Some(slug) = path.file_name().and_then(|value| value.to_str()) else {
                    continue;
                };
                if validate_slug(slug).is_err() {
                    continue;
                }
                let skill_path = path.join(SKILL_FILE_NAME);
                if skill_path.exists() {
                    entries.push(entry_for_path(
                        slug,
                        SkillStoreEntryKind::Runtime,
                        skill_path,
                        Some(path.join(METADATA_FILE_NAME)),
                    )?);
                }
                continue;
            }

            if path.extension().and_then(|value| value.to_str()) == Some("md") {
                let Some(slug) = path.file_stem().and_then(|value| value.to_str()) else {
                    continue;
                };
                if validate_slug(slug).is_err() {
                    continue;
                }
                entries.push(entry_for_path(
                    slug,
                    SkillStoreEntryKind::LegacyMarkdown,
                    path.clone(),
                    None,
                )?);
            }
        }

        entries.sort_by(|left, right| {
            left.slug
                .cmp(&right.slug)
                .then_with(|| left.skill_path.cmp(&right.skill_path))
        });
        Ok(entries)
    }

    pub fn legacy_skill_path(&self, slug: &str) -> Result<PathBuf> {
        let slug = validate_slug(slug)?;
        Ok(self.runtime_root().join(format!("{slug}.md")))
    }
}

pub fn validate_slug(slug: &str) -> Result<String> {
    if slug.is_empty() {
        return Err(SkillStoreError::InvalidSlug(
            "slug must not be empty".to_string(),
        ));
    }
    if slug.len() > MAX_SLUG_BYTES {
        return Err(SkillStoreError::InvalidSlug(format!(
            "slug must be at most {MAX_SLUG_BYTES} bytes"
        )));
    }
    if Path::new(slug).is_absolute() {
        return Err(SkillStoreError::InvalidSlug(
            "absolute paths are not allowed".to_string(),
        ));
    }
    if Path::new(slug).components().any(|component| {
        !matches!(component, Component::Normal(_)) || component.as_os_str() != slug
    }) {
        return Err(SkillStoreError::InvalidSlug(
            "path components are not allowed".to_string(),
        ));
    }
    if !slug
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    {
        return Err(SkillStoreError::InvalidSlug(
            "only ASCII letters, numbers, '-' and '_' are allowed".to_string(),
        ));
    }
    Ok(slug.to_string())
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    hex::encode(digest)
}

fn validate_body(body: &str) -> Result<()> {
    if body.trim().is_empty() {
        return Err(SkillStoreError::InvalidBody(
            "body must not be empty".to_string(),
        ));
    }
    if body.len() > MAX_SKILL_BYTES {
        return Err(SkillStoreError::InvalidBody(format!(
            "body must be at most {MAX_SKILL_BYTES} bytes"
        )));
    }
    Ok(())
}

fn read_to_string(path: &Path) -> Result<String> {
    fs::read_to_string(path).map_err(|source| SkillStoreError::Io {
        path: path.to_path_buf(),
        source,
    })
}

fn entry_for_path(
    slug: &str,
    kind: SkillStoreEntryKind,
    skill_path: PathBuf,
    metadata_path: Option<PathBuf>,
) -> Result<SkillStoreEntry> {
    let bytes = fs::read(&skill_path).map_err(|source| SkillStoreError::Io {
        path: skill_path.clone(),
        source,
    })?;
    Ok(SkillStoreEntry {
        slug: slug.to_string(),
        kind,
        skill_path,
        metadata_path,
        size_bytes: bytes.len() as u64,
        current_hash: sha256_hex(&bytes),
    })
}

fn relative_runtime_path(slug: &str, file_name: &str) -> String {
    format!("memory/skills/{slug}/{file_name}")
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

fn source_status_from_refs(source_refs: &[SkillSourceRef]) -> SkillSourceStatus {
    if source_refs.is_empty() {
        return SkillSourceStatus::Missing;
    }

    let first = source_refs[0].status;
    if source_refs
        .iter()
        .all(|source_ref| source_ref.status == first)
    {
        first
    } else {
        SkillSourceStatus::Mixed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_slug_and_rejects_path_traversal() {
        assert_eq!(validate_slug("build-helper").unwrap(), "build-helper");
        assert!(validate_slug("../escape").is_err());
        assert!(validate_slug("nested/skill").is_err());
        assert!(validate_slug("C:\\escape").is_err());
        assert!(validate_slug("/escape").is_err());
        assert!(validate_slug("bad.skill").is_err());
    }

    #[test]
    fn writes_skill_and_metadata_under_slug_directory() {
        let temp = tempfile::tempdir().unwrap();
        let store = SkillStore::new(temp.path());
        let stored = store
            .write_skill(SkillWriteRequest {
                slug: "daily-build".to_string(),
                body: "# Daily Build\n\nRun the focused checks.".to_string(),
                source_refs: vec![SkillSourceRef {
                    source_ref: "trace:1".to_string(),
                    source_kind: "trace".to_string(),
                    display_path: None,
                    timestamp_range: None,
                    content_hash: None,
                    status: SkillSourceStatus::Available,
                    redaction_ref: None,
                }],
            })
            .unwrap();

        assert_eq!(
            stored.skill_path,
            temp.path()
                .join("memory")
                .join("skills")
                .join("daily-build")
                .join("SKILL.md")
        );
        assert!(stored.skill_path.exists());
        assert!(stored.metadata_path.exists());

        let metadata = store.read_metadata("daily-build").unwrap().unwrap();
        assert_eq!(metadata.skill_id, SkillId::new("daily-build"));
        assert_eq!(metadata.relative_path, "memory/skills/daily-build/SKILL.md");
        assert_eq!(metadata.lifecycle, SkillLifecycle::Active);
        assert_eq!(metadata.source_refs.len(), 1);
    }

    #[test]
    fn reads_legacy_markdown_without_rewriting_it() {
        let temp = tempfile::tempdir().unwrap();
        let store = SkillStore::new(temp.path());
        let root = store.runtime_root();
        fs::create_dir_all(&root).unwrap();
        let legacy = root.join("legacy-helper.md");
        fs::write(&legacy, "# Legacy\n\nOld shape.").unwrap();

        let before = fs::metadata(&legacy).unwrap().modified().unwrap();
        let body = store.read_skill_body("legacy-helper").unwrap();
        let after = fs::metadata(&legacy).unwrap().modified().unwrap();

        assert!(body.contains("Old shape"));
        assert_eq!(before, after);
        assert!(!root.join("legacy-helper").join("SKILL.md").exists());
        assert!(!root.join("legacy-helper").join("metadata.json").exists());
    }

    #[test]
    fn lists_runtime_and_legacy_entries() {
        let temp = tempfile::tempdir().unwrap();
        let store = SkillStore::new(temp.path());
        store
            .write_skill(SkillWriteRequest {
                slug: "runtime-one".to_string(),
                body: "# Runtime\n\nCurrent shape.".to_string(),
                source_refs: Vec::new(),
            })
            .unwrap();
        fs::write(store.runtime_root().join("legacy-one.md"), "# Legacy").unwrap();

        let entries = store.list_entries().unwrap();
        assert_eq!(entries.len(), 2);
        assert!(entries
            .iter()
            .any(|entry| entry.kind == SkillStoreEntryKind::Runtime));
        assert!(entries
            .iter()
            .any(|entry| entry.kind == SkillStoreEntryKind::LegacyMarkdown));
    }
}
