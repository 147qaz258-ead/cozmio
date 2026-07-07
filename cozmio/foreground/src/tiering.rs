// tiering — foreground/background priority classification for agent attention
//
// Classifies actions by reversibility: ReadOnly (retrieval, display, query)
// vs StateChanging (file edits, sends, deletes, payments). Unknown actions
// default to StateChanging (safe-first).

use serde::{Deserialize, Serialize};
use std::path::Path;

/// Action tier based on reversibility.
///
/// - `ReadOnly`: actions that only retrieve or display information (reversible by nature)
/// - `StateChanging`: actions that alter external state (files, emails, commits, payments)
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ActionTier {
    ReadOnly,
    StateChanging,
}

/// A single action entry in the tiering manifest.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionEntry {
    pub name: String,
    pub reversible: bool,
}

/// The tiering configuration manifest loaded from `tiering.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TieringManifest {
    pub readonly_actions: Vec<ActionEntry>,
    pub state_changing_actions: Vec<ActionEntry>,
}

impl Default for TieringManifest {
    fn default() -> Self {
        Self {
            readonly_actions: vec![
                ActionEntry {
                    name: "search".into(),
                    reversible: true,
                },
                ActionEntry {
                    name: "summarize".into(),
                    reversible: true,
                },
                ActionEntry {
                    name: "display".into(),
                    reversible: true,
                },
                ActionEntry {
                    name: "retrieve".into(),
                    reversible: true,
                },
                ActionEntry {
                    name: "query".into(),
                    reversible: true,
                },
            ],
            state_changing_actions: vec![
                ActionEntry {
                    name: "file_edit".into(),
                    reversible: true,
                },
                ActionEntry {
                    name: "file_delete".into(),
                    reversible: false,
                },
                ActionEntry {
                    name: "email_send".into(),
                    reversible: false,
                },
                ActionEntry {
                    name: "git_commit".into(),
                    reversible: false,
                },
                ActionEntry {
                    name: "data_delete".into(),
                    reversible: false,
                },
                ActionEntry {
                    name: "payment".into(),
                    reversible: false,
                },
            ],
        }
    }
}

/// Classify an action description into a tier using the given manifest.
///
/// Matching is case-insensitive and supports partial matching: if the action
/// description contains a manifest entry name as a substring (or vice versa),
/// it counts as a match. The first match wins; readonly entries are checked
/// before state-changing entries.
///
/// If no entry matches, returns `StateChanging` (safe default).
pub fn tier_action(action_description: &str, manifest: &TieringManifest) -> ActionTier {
    let desc_lower = action_description.to_lowercase();

    // Check readonly actions first — if it matches a readonly entry, it's ReadOnly.
    for entry in &manifest.readonly_actions {
        if matches_action(&desc_lower, &entry.name.to_lowercase()) {
            return ActionTier::ReadOnly;
        }
    }

    // Check state-changing actions.
    for entry in &manifest.state_changing_actions {
        if matches_action(&desc_lower, &entry.name.to_lowercase()) {
            return ActionTier::StateChanging;
        }
    }

    // Unknown action → safe default
    ActionTier::StateChanging
}

/// Check if an action description matches a manifest entry name.
///
/// A match occurs when either string contains the other as a substring,
/// supporting both exact matches and partial matches like "search_files"
/// matching "search". Empty descriptions never match.
fn matches_action(desc_lower: &str, name_lower: &str) -> bool {
    if desc_lower.is_empty() || name_lower.is_empty() {
        return false;
    }
    desc_lower.contains(name_lower) || name_lower.contains(desc_lower)
}

/// Load a tiering manifest from a JSON file.
///
/// If the file does not exist, returns the built-in default manifest.
/// If the file exists but cannot be parsed, returns the default manifest
/// (safe-first: rather than panic, fall back to known-good defaults).
pub fn load_manifest(path: &Path) -> TieringManifest {
    if !path.exists() {
        return TieringManifest::default();
    }

    let data = match std::fs::read_to_string(path) {
        Ok(d) => d,
        Err(_) => return TieringManifest::default(),
    };

    match serde_json::from_str::<TieringManifest>(&data) {
        Ok(m) => m,
        Err(_) => TieringManifest::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::NamedTempFile;

    // --- tier_action tests ---

    #[test]
    fn search_is_readonly() {
        let manifest = TieringManifest::default();
        assert_eq!(tier_action("search", &manifest), ActionTier::ReadOnly);
    }

    #[test]
    fn summarize_is_readonly() {
        let manifest = TieringManifest::default();
        assert_eq!(tier_action("summarize", &manifest), ActionTier::ReadOnly);
    }

    #[test]
    fn display_is_readonly() {
        let manifest = TieringManifest::default();
        assert_eq!(tier_action("display", &manifest), ActionTier::ReadOnly);
    }

    #[test]
    fn retrieve_is_readonly() {
        let manifest = TieringManifest::default();
        assert_eq!(tier_action("retrieve", &manifest), ActionTier::ReadOnly);
    }

    #[test]
    fn query_is_readonly() {
        let manifest = TieringManifest::default();
        assert_eq!(tier_action("query", &manifest), ActionTier::ReadOnly);
    }

    #[test]
    fn file_edit_is_state_changing() {
        let manifest = TieringManifest::default();
        assert_eq!(
            tier_action("file_edit", &manifest),
            ActionTier::StateChanging
        );
    }

    #[test]
    fn file_delete_is_state_changing() {
        let manifest = TieringManifest::default();
        assert_eq!(
            tier_action("file_delete", &manifest),
            ActionTier::StateChanging
        );
    }

    #[test]
    fn email_send_is_state_changing() {
        let manifest = TieringManifest::default();
        assert_eq!(
            tier_action("email_send", &manifest),
            ActionTier::StateChanging
        );
    }

    #[test]
    fn git_commit_is_state_changing() {
        let manifest = TieringManifest::default();
        assert_eq!(
            tier_action("git_commit", &manifest),
            ActionTier::StateChanging
        );
    }

    #[test]
    fn data_delete_is_state_changing() {
        let manifest = TieringManifest::default();
        assert_eq!(
            tier_action("data_delete", &manifest),
            ActionTier::StateChanging
        );
    }

    #[test]
    fn payment_is_state_changing() {
        let manifest = TieringManifest::default();
        assert_eq!(tier_action("payment", &manifest), ActionTier::StateChanging);
    }

    #[test]
    fn unknown_action_defaults_to_state_changing() {
        let manifest = TieringManifest::default();
        assert_eq!(
            tier_action("unknown_action", &manifest),
            ActionTier::StateChanging
        );
    }

    #[test]
    fn case_insensitive_matching() {
        let manifest = TieringManifest::default();
        assert_eq!(tier_action("SEARCH", &manifest), ActionTier::ReadOnly);
        assert_eq!(tier_action("Search", &manifest), ActionTier::ReadOnly);
        assert_eq!(
            tier_action("FILE_EDIT", &manifest),
            ActionTier::StateChanging
        );
        assert_eq!(
            tier_action("File_Delete", &manifest),
            ActionTier::StateChanging
        );
    }

    #[test]
    fn partial_match_search_files() {
        let manifest = TieringManifest::default();
        // "search_files" contains "search" → ReadOnly
        assert_eq!(tier_action("search_files", &manifest), ActionTier::ReadOnly);
    }

    #[test]
    fn partial_match_query_database() {
        let manifest = TieringManifest::default();
        // "query_database" contains "query" → ReadOnly
        assert_eq!(
            tier_action("query_database", &manifest),
            ActionTier::ReadOnly
        );
    }

    #[test]
    fn partial_match_delete_file() {
        let manifest = TieringManifest::default();
        // "delete_file" does not contain "file_delete" and "file_delete" does not contain "delete_file"
        // so this should default to StateChanging
        assert_eq!(
            tier_action("delete_file", &manifest),
            ActionTier::StateChanging
        );
    }

    #[test]
    fn empty_action_defaults_to_state_changing() {
        let manifest = TieringManifest::default();
        assert_eq!(tier_action("", &manifest), ActionTier::StateChanging);
    }

    // --- Default manifest tests ---

    #[test]
    fn default_manifest_has_readonly_entries() {
        let manifest = TieringManifest::default();
        assert!(
            manifest.readonly_actions.len() >= 3,
            "readonly_actions should have at least 3 entries"
        );
        let names: Vec<&str> = manifest
            .readonly_actions
            .iter()
            .map(|e| e.name.as_str())
            .collect();
        assert!(names.contains(&"search"));
        assert!(names.contains(&"summarize"));
        assert!(names.contains(&"query"));
    }

    #[test]
    fn default_manifest_has_state_changing_entries() {
        let manifest = TieringManifest::default();
        assert!(
            manifest.state_changing_actions.len() >= 3,
            "state_changing_actions should have at least 3 entries"
        );
        let names: Vec<&str> = manifest
            .state_changing_actions
            .iter()
            .map(|e| e.name.as_str())
            .collect();
        assert!(names.contains(&"file_edit"));
        assert!(names.contains(&"file_delete"));
        assert!(names.contains(&"payment"));
    }

    #[test]
    fn default_manifest_readonly_all_reversible() {
        let manifest = TieringManifest::default();
        for entry in &manifest.readonly_actions {
            assert!(
                entry.reversible,
                "readonly action '{}' should be reversible",
                entry.name
            );
        }
    }

    #[test]
    fn default_manifest_file_edit_is_reversible() {
        let manifest = TieringManifest::default();
        let file_edit = manifest
            .state_changing_actions
            .iter()
            .find(|e| e.name == "file_edit")
            .expect("file_edit should exist");
        assert!(file_edit.reversible, "file_edit should be reversible");
    }

    #[test]
    fn default_manifest_irreversible_actions() {
        let manifest = TieringManifest::default();
        let irreversible_names: Vec<&str> = manifest
            .state_changing_actions
            .iter()
            .filter(|e| !e.reversible)
            .map(|e| e.name.as_str())
            .collect();
        assert!(irreversible_names.contains(&"file_delete"));
        assert!(irreversible_names.contains(&"email_send"));
        assert!(irreversible_names.contains(&"git_commit"));
        assert!(irreversible_names.contains(&"data_delete"));
        assert!(irreversible_names.contains(&"payment"));
    }

    // --- load_manifest tests ---

    #[test]
    fn load_manifest_from_valid_file() {
        let json = r#"{
            "readonly_actions": [
                {"name": "lookup", "reversible": true}
            ],
            "state_changing_actions": [
                {"name": "deploy", "reversible": false}
            ]
        }"#;
        let mut tmp = NamedTempFile::new().expect("create temp file");
        std::io::Write::write_all(&mut tmp, json.as_bytes()).expect("write temp file");
        let manifest = load_manifest(tmp.path());
        assert_eq!(manifest.readonly_actions.len(), 1);
        assert_eq!(manifest.readonly_actions[0].name, "lookup");
        assert_eq!(manifest.state_changing_actions.len(), 1);
        assert_eq!(manifest.state_changing_actions[0].name, "deploy");
    }

    #[test]
    fn load_manifest_missing_file_returns_default() {
        let manifest = load_manifest(Path::new("/nonexistent/path/tiering.json"));
        assert_eq!(
            manifest.readonly_actions.len(),
            TieringManifest::default().readonly_actions.len()
        );
        assert_eq!(
            manifest.state_changing_actions.len(),
            TieringManifest::default().state_changing_actions.len()
        );
    }

    #[test]
    fn load_manifest_invalid_json_returns_default() {
        let mut tmp = NamedTempFile::new().expect("create temp file");
        std::io::Write::write_all(&mut tmp, b"not valid json{{{").expect("write temp file");
        let manifest = load_manifest(tmp.path());
        assert_eq!(
            manifest.readonly_actions.len(),
            TieringManifest::default().readonly_actions.len()
        );
    }

    #[test]
    fn tier_action_with_custom_manifest() {
        let custom = TieringManifest {
            readonly_actions: vec![ActionEntry {
                name: "lookup".into(),
                reversible: true,
            }],
            state_changing_actions: vec![ActionEntry {
                name: "deploy".into(),
                reversible: false,
            }],
        };
        assert_eq!(tier_action("lookup", &custom), ActionTier::ReadOnly);
        assert_eq!(tier_action("deploy", &custom), ActionTier::StateChanging);
        assert_eq!(tier_action("search", &custom), ActionTier::StateChanging); // not in custom manifest
    }

    #[test]
    fn all_known_actions_classified() {
        let manifest = TieringManifest::default();
        let readonly = ["search", "summarize", "display", "retrieve", "query"];
        let state_changing = [
            "file_edit",
            "file_delete",
            "email_send",
            "git_commit",
            "data_delete",
            "payment",
        ];

        for action in &readonly {
            assert_eq!(
                tier_action(action, &manifest),
                ActionTier::ReadOnly,
                "'{}' should be ReadOnly",
                action
            );
        }
        for action in &state_changing {
            assert_eq!(
                tier_action(action, &manifest),
                ActionTier::StateChanging,
                "'{}' should be StateChanging",
                action
            );
        }
    }
}
