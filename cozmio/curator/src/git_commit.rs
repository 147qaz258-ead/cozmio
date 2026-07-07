//! Auto-commit wrapper around git2 for the Curator-managed memory dir.
//!
//! Behaviour:
//! 1. If <memory_root> is NOT a git repo → run `git init` equivalent (libgit2 init).
//! 2. Stage all changes (libgit2 index add_all + write).
//! 3. If nothing changed → no commit (return CommitResult::NothingToCommit).
//! 4. Otherwise create a commit on HEAD (or initial commit if repo is empty)
//!    with the supplied message and a fixed author identity.
//!
//! Failures: every error is surfaced as CommitResult::Failed but NOT propagated
//! upstream — git is a durability convenience, not a correctness requirement
//! (spec §10: "git commit 失败（不是关键路径）→ 写 memory 仍成功；只是没自动版本化").
//!
//! All blocking libgit2 calls are wrapped via tokio::task::spawn_blocking so
//! they don't stall the reactor's async runtime (plan Risk→Detection
//! "git auto-commit 阻塞 reactor").

use std::path::Path;

use git2::{IndexAddOption, Repository, Signature};

use crate::agent_contract::paths::CuratorPaths;

/// Fixed identity used for every Curator auto-commit. Spec §4.5 does not
/// require user identity (the audit trail is the commit message + run_id).
const AUTHOR_NAME: &str = "Cozmio Curator";
const AUTHOR_EMAIL: &str = "curator@cozmio.local";

#[derive(Debug)]
pub enum CommitResult {
    /// memory_root path does not exist; cannot init.
    NotARepo,
    /// Working tree is clean — nothing staged differs from HEAD's tree.
    NothingToCommit,
    /// A new commit was successfully created.
    Committed { oid: String },
    /// Some step failed; the reason is preserved for logging.
    Failed { reason: String },
}

/// Async entry: spawn_blocking the libgit2 work. Always returns; never panics.
pub async fn commit_if_changes(paths: &CuratorPaths, message: &str) -> CommitResult {
    let memory_root = paths.memory_root.clone();
    let msg = message.to_string();
    let join = tokio::task::spawn_blocking(move || commit_blocking(&memory_root, &msg)).await;

    match join {
        Ok(r) => r,
        Err(e) => {
            log::warn!("[memory_curator] git auto-commit task join failed: {}", e);
            CommitResult::Failed {
                reason: format!("join: {}", e),
            }
        }
    }
}

/// Synchronous path; safe to call from tests or from spawn_blocking.
pub fn commit_blocking(memory_root: &Path, message: &str) -> CommitResult {
    if !memory_root.exists() {
        return CommitResult::NotARepo;
    }

    let repo = match Repository::open(memory_root) {
        Ok(r) => r,
        Err(_) => {
            // Not a repo yet → init.
            match Repository::init(memory_root) {
                Ok(r) => r,
                Err(e) => {
                    log::warn!(
                        "[memory_curator] git init failed at {:?}: {}",
                        memory_root,
                        e
                    );
                    return CommitResult::Failed {
                        reason: format!("init: {}", e),
                    };
                }
            }
        }
    };

    // Stage everything.
    let mut index = match repo.index() {
        Ok(i) => i,
        Err(e) => {
            return CommitResult::Failed {
                reason: format!("index: {}", e),
            }
        }
    };
    if let Err(e) = index.add_all(["*"].iter(), IndexAddOption::DEFAULT, None) {
        return CommitResult::Failed {
            reason: format!("add_all: {}", e),
        };
    }
    if let Err(e) = index.write() {
        return CommitResult::Failed {
            reason: format!("index_write: {}", e),
        };
    }
    let tree_oid = match index.write_tree() {
        Ok(o) => o,
        Err(e) => {
            return CommitResult::Failed {
                reason: format!("write_tree: {}", e),
            }
        }
    };
    let tree = match repo.find_tree(tree_oid) {
        Ok(t) => t,
        Err(e) => {
            return CommitResult::Failed {
                reason: format!("find_tree: {}", e),
            }
        }
    };

    // Use a fixed identity so we don't need user git config to be present
    // (default-features=false git2 still reads config for system_signature).
    let sig = match Signature::now(AUTHOR_NAME, AUTHOR_EMAIL) {
        Ok(s) => s,
        Err(e) => {
            return CommitResult::Failed {
                reason: format!("signature: {}", e),
            }
        }
    };

    // If HEAD exists, parent is HEAD's commit; else this is the initial commit.
    let parent_commit = repo
        .head()
        .ok()
        .and_then(|h| h.target())
        .and_then(|oid| repo.find_commit(oid).ok());

    // Detect "nothing changed": compare new tree to HEAD's tree.
    if let Some(parent) = &parent_commit {
        if let Ok(parent_tree) = parent.tree() {
            if parent_tree.id() == tree.id() {
                return CommitResult::NothingToCommit;
            }
        }
    }

    let parents: Vec<&git2::Commit> = parent_commit.iter().collect();

    match repo.commit(Some("HEAD"), &sig, &sig, message, &tree, &parents) {
        Ok(oid) => CommitResult::Committed {
            oid: oid.to_string(),
        },
        Err(e) => CommitResult::Failed {
            reason: format!("commit: {}", e),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_contract::paths::CuratorPaths;
    use std::fs;

    fn setup_curator_paths(tmp: &Path) -> CuratorPaths {
        let p = CuratorPaths::from_app_paths(&cozmio_memory::utils::paths::AppPaths::new(tmp));
        p.ensure_dirs().unwrap();
        p
    }

    #[test]
    fn commit_blocking_inits_repo_when_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let p = setup_curator_paths(tmp.path());
        // Write a file to memory_root so first commit has content
        fs::write(
            p.memory_root.join("decisions").join("first.md"),
            "[frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W] hello",
        )
        .unwrap();
        let r = commit_blocking(&p.memory_root, "curator run TEST: first");
        match r {
            CommitResult::Committed { oid } => assert!(!oid.is_empty()),
            other => panic!("expected Committed, got {:?}", other),
        }
        assert!(p.memory_root.join(".git").is_dir());
    }

    #[test]
    fn commit_blocking_returns_nothing_to_commit_on_no_changes() {
        let tmp = tempfile::tempdir().unwrap();
        let p = setup_curator_paths(tmp.path());
        fs::write(
            p.memory_root.join("facts").join("a.md"),
            "[frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W] a",
        )
        .unwrap();
        let _ = commit_blocking(&p.memory_root, "curator run T1");
        // Second commit with no changes
        let r2 = commit_blocking(&p.memory_root, "curator run T2");
        assert!(
            matches!(r2, CommitResult::NothingToCommit),
            "expected NothingToCommit, got {:?}",
            r2
        );
    }

    #[test]
    fn commit_blocking_commits_subsequent_changes() {
        let tmp = tempfile::tempdir().unwrap();
        let p = setup_curator_paths(tmp.path());
        fs::write(
            p.memory_root.join("facts").join("a.md"),
            "[frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W] one",
        )
        .unwrap();
        let _ = commit_blocking(&p.memory_root, "curator run T1");
        fs::write(
            p.memory_root.join("facts").join("b.md"),
            "[frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8X] two",
        )
        .unwrap();
        let r = commit_blocking(&p.memory_root, "curator run T2: add b.md");
        assert!(
            matches!(r, CommitResult::Committed { .. }),
            "expected Committed, got {:?}",
            r
        );

        // Verify git log has 2 commits
        let repo = Repository::open(&p.memory_root).unwrap();
        let mut walk = repo.revwalk().unwrap();
        walk.push_head().unwrap();
        let count = walk.count();
        assert_eq!(count, 2, "expected 2 commits in log");
    }

    #[test]
    fn commit_blocking_returns_not_a_repo_when_dir_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let r = commit_blocking(&tmp.path().join("does/not/exist"), "x");
        assert!(
            matches!(r, CommitResult::NotARepo),
            "expected NotARepo, got {:?}",
            r
        );
    }

    #[test]
    fn commit_blocking_uses_fixed_identity() {
        let tmp = tempfile::tempdir().unwrap();
        let p = setup_curator_paths(tmp.path());
        fs::write(
            p.memory_root.join("preferences").join("p.md"),
            "[frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W] x",
        )
        .unwrap();
        let _ = commit_blocking(&p.memory_root, "curator run T-ident");
        let repo = Repository::open(&p.memory_root).unwrap();
        let head = repo.head().unwrap();
        let commit = head.peel_to_commit().unwrap();
        assert_eq!(commit.author().name(), Some(AUTHOR_NAME));
        assert_eq!(commit.author().email(), Some(AUTHOR_EMAIL));
    }

    #[test]
    fn commit_blocking_message_appears_in_log() {
        let tmp = tempfile::tempdir().unwrap();
        let p = setup_curator_paths(tmp.path());
        fs::write(
            p.memory_root.join("lessons").join("l.md"),
            "[frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W] x",
        )
        .unwrap();
        let msg = "curator run 01HX-TEST: wrote l.md";
        let _ = commit_blocking(&p.memory_root, msg);
        let repo = Repository::open(&p.memory_root).unwrap();
        let head = repo.head().unwrap();
        let commit = head.peel_to_commit().unwrap();
        assert_eq!(commit.message().unwrap_or(""), msg);
    }

    #[tokio::test]
    async fn commit_if_changes_async_wrapper_returns() {
        let tmp = tempfile::tempdir().unwrap();
        let p = setup_curator_paths(tmp.path());
        fs::write(
            p.memory_root.join("decisions").join("d.md"),
            "[frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W] x",
        )
        .unwrap();
        let r = commit_if_changes(&p, "curator run TEST-async").await;
        match r {
            CommitResult::Committed { oid } => assert!(!oid.is_empty()),
            other => panic!("expected Committed, got {:?}", other),
        }
    }
}
