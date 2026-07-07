use super::*;
mod tests {
    use super::*;

    fn setup_test_files(root: &Path) {
        let days = root.join("state").join("world").join("days");
        std::fs::create_dir_all(&days).unwrap();
        std::fs::write(
            days.join("2026-06-07.md"),
            "# Day log\nWorked on recall agent\nFixed the bug\n",
        )
        .unwrap();
        std::fs::write(
            days.join("2026-06-08.md"),
            "# Today\nReviewed pull request\nMerged the PR\n",
        )
        .unwrap();

        let sessions = root.join("state").join("self").join("sessions");
        std::fs::create_dir_all(&sessions).unwrap();
        std::fs::write(
            sessions.join("session-01.md"),
            "Session notes\nrecall agent design\n",
        )
        .unwrap();

        let memory = root.join("memory");
        std::fs::create_dir_all(&memory).unwrap();
        std::fs::write(
            memory.join("MEMORY.md"),
            "# Project Memory\nRecall agent is important\n",
        )
        .unwrap();
        std::fs::write(memory.join("USER.md"), "# User\nPrefers dark mode\n").unwrap();
        std::fs::write(
            memory.join("workflow.md"),
            "# Workflow\nConfirm changes before deploy\n",
        )
        .unwrap();
        std::fs::write(memory.join("project.md"), "# Project\nDesktop app\n").unwrap();
        std::fs::write(
            memory.join("world.md"),
            "# World\nLocal Windows workstation\n",
        )
        .unwrap();
    }

    #[test]
    fn search_finds_matching_lines() {
        let dir = tempfile::tempdir().unwrap();
        setup_test_files(dir.path());

        let results = search_lexical(dir.path(), "recall agent", 10).unwrap();
        assert!(!results.is_empty());
        // All results should contain "recall agent" (case-insensitive)
        for r in &results {
            assert!(r.snippet.to_lowercase().contains("recall"));
        }
    }

    #[test]
    fn search_is_case_insensitive() {
        let dir = tempfile::tempdir().unwrap();
        setup_test_files(dir.path());

        let results = search_lexical(dir.path(), "RECALL AGENT", 10).unwrap();
        assert!(!results.is_empty());
    }

    #[test]
    fn search_returns_empty_for_no_match() {
        let dir = tempfile::tempdir().unwrap();
        setup_test_files(dir.path());

        let results = search_lexical(dir.path(), "zzz_nonexistent_zzz", 10).unwrap();
        assert!(results.is_empty());
    }

    #[test]
    fn search_returns_empty_for_empty_query() {
        let dir = tempfile::tempdir().unwrap();
        setup_test_files(dir.path());

        let results = search_lexical(dir.path(), "", 10).unwrap();
        assert!(results.is_empty());

        let results = search_lexical(dir.path(), "   ", 10).unwrap();
        assert!(results.is_empty());
    }

    #[test]
    fn search_respects_limit() {
        let dir = tempfile::tempdir().unwrap();
        setup_test_files(dir.path());

        let results = search_lexical(dir.path(), "recall", 1).unwrap();
        assert!(results.len() <= 1);
    }

    #[test]
    fn search_handles_missing_root() {
        let results = search_lexical(Path::new("/nonexistent_root"), "test", 10).unwrap();
        assert!(results.is_empty());
    }

    #[test]
    fn candidates_have_correct_origin() {
        let dir = tempfile::tempdir().unwrap();
        setup_test_files(dir.path());

        let results = search_lexical(dir.path(), "recall", 10).unwrap();
        for r in &results {
            assert_eq!(r.origin, CandidateOrigin::Lexical);
        }
    }

    #[test]
    fn candidates_have_nonzero_rank() {
        let dir = tempfile::tempdir().unwrap();
        setup_test_files(dir.path());

        let results = search_lexical(dir.path(), "recall", 10).unwrap();
        for r in &results {
            assert!(r.rank > 0);
        }
    }

    #[test]
    fn snippet_is_truncated() {
        let dir = tempfile::tempdir().unwrap();
        let days = dir.path().join("state").join("world").join("days");
        std::fs::create_dir_all(&days).unwrap();
        let long_line = format!("recall {}", "x".repeat(300));
        std::fs::write(days.join("long.md"), &long_line).unwrap();

        let results = search_lexical(dir.path(), "recall", 10).unwrap();
        assert!(!results.is_empty());
        // Snippet should be at most 200 + 3 (for "...") chars
        assert!(results[0].snippet.len() <= 203);
    }

    #[test]
    fn all_terms_must_match() {
        let dir = tempfile::tempdir().unwrap();
        let days = dir.path().join("state").join("world").join("days");
        std::fs::create_dir_all(&days).unwrap();
        std::fs::write(days.join("a.md"), "recall agent is great\n").unwrap();
        std::fs::write(days.join("b.md"), "recall but not agent keyword\n").unwrap();

        let results = search_lexical(dir.path(), "recall agent", 10).unwrap();
        // Only file a.md matches both terms
        for r in &results {
            assert!(
                r.source_path.contains("a.md") || r.snippet.to_lowercase().contains("recall agent")
            );
        }
    }

    #[test]
    fn legacy_profile_is_used_only_when_user_entrypoint_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let memory = dir.path().join("memory");
        std::fs::create_dir_all(&memory).unwrap();
        std::fs::write(memory.join("MEMORY.md"), "# Memory\n").unwrap();
        std::fs::write(
            memory.join("profile.md"),
            "# Legacy Profile\nPreferred editor is neovim\n",
        )
        .unwrap();

        let results = search_lexical(dir.path(), "preferred editor", 10).unwrap();
        assert!(results.iter().any(|r| r.source_path == "memory/profile.md"));

        std::fs::write(
            memory.join("USER.md"),
            "# User\nPreferred editor is helix\n",
        )
        .unwrap();

        let results = search_lexical(dir.path(), "preferred editor", 10).unwrap();
        assert!(results.iter().any(|r| r.source_path == "memory/USER.md"));
        assert!(!results.iter().any(|r| r.source_path == "memory/profile.md"));
    }
}
