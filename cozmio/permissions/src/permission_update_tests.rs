//! Tests for permission update operations.

#[cfg(test)]
mod tests {
    use super::super::permission_update::{
        apply_permission_update, apply_permission_updates, create_read_rule_suggestion,
        extract_rules, has_rules, permission_rule_value_from_string,
        permission_rule_value_to_string, persist_permission_update, persist_permission_updates,
        supports_persistence,
    };
    use super::super::permission_update_types::*;
    use crate::PermissionMode;

    #[test]
    fn test_extract_rules_empty() {
        assert!(extract_rules(None).is_empty());
        assert!(extract_rules(Some(&[])).is_empty());
    }

    #[test]
    fn test_has_rules() {
        assert!(!has_rules(None));
        assert!(!has_rules(Some(&[])));
    }

    #[test]
    fn test_apply_set_mode() {
        let ctx = ToolPermissionContext::default();
        let update = PermissionUpdate::SetMode {
            mode: ExternalPermissionMode::Plan,
            destination: PermissionUpdateDestination::Session,
        };
        assert_eq!(
            apply_permission_update(&ctx, &update).mode,
            PermissionMode::Plan
        );
    }

    #[test]
    fn test_apply_add_and_remove_rules() {
        let ctx = ToolPermissionContext::default();
        let add = PermissionUpdate::AddRules {
            rules: vec![
                PermissionRuleValue {
                    tool_name: "Bash".into(),
                    rule_content: Some("npm install".into()),
                },
                PermissionRuleValue {
                    tool_name: "Bash".into(),
                    rule_content: Some("cargo build".into()),
                },
            ],
            behavior: PermissionBehavior::Allow,
            destination: PermissionUpdateDestination::Session,
        };
        let ctx = apply_permission_update(&ctx, &add);
        assert_eq!(ctx.always_allow_rules.get("session").unwrap().len(), 2);

        let remove = PermissionUpdate::RemoveRules {
            rules: vec![PermissionRuleValue {
                tool_name: "Bash".into(),
                rule_content: Some("npm install".into()),
            }],
            behavior: PermissionBehavior::Allow,
            destination: PermissionUpdateDestination::Session,
        };
        let ctx = apply_permission_update(&ctx, &remove);
        let rules = ctx.always_allow_rules.get("session").unwrap();
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0], "Bash(cargo build)");
    }

    #[test]
    fn test_apply_directories() {
        let ctx = ToolPermissionContext::default();
        let add = PermissionUpdate::AddDirectories {
            directories: vec!["/tmp/project".into()],
            destination: PermissionUpdateDestination::Session,
        };
        let ctx = apply_permission_update(&ctx, &add);
        assert!(ctx
            .additional_working_directories
            .contains_key("/tmp/project"));

        let remove = PermissionUpdate::RemoveDirectories {
            directories: vec!["/tmp/project".into()],
            destination: PermissionUpdateDestination::Session,
        };
        let ctx = apply_permission_update(&ctx, &remove);
        assert!(!ctx
            .additional_working_directories
            .contains_key("/tmp/project"));
    }

    #[test]
    fn test_supports_persistence() {
        assert!(supports_persistence(
            &PermissionUpdateDestination::LocalSettings
        ));
        assert!(!supports_persistence(&PermissionUpdateDestination::Session));
    }

    #[test]
    fn test_read_rule_suggestion() {
        assert!(create_read_rule_suggestion("/", PermissionUpdateDestination::Session).is_none());
        let result =
            create_read_rule_suggestion("/home/user", PermissionUpdateDestination::Session);
        assert!(result.is_some());
    }

    #[test]
    fn test_rule_value_roundtrip() {
        let cases = vec![
            PermissionRuleValue {
                tool_name: "Bash".into(),
                rule_content: None,
            },
            PermissionRuleValue {
                tool_name: "Bash".into(),
                rule_content: Some("npm install".into()),
            },
            PermissionRuleValue {
                tool_name: "Bash".into(),
                rule_content: Some(r#"python -c "print(1)""#.into()),
            },
        ];
        for case in cases {
            assert_eq!(
                permission_rule_value_from_string(&permission_rule_value_to_string(&case)),
                case
            );
        }
    }

    #[test]
    fn test_persist_is_noop() {
        // Just verify it doesn't panic
        let update = PermissionUpdate::SetMode {
            mode: ExternalPermissionMode::Default,
            destination: PermissionUpdateDestination::Session,
        };
        persist_permission_update(&update);
        persist_permission_updates(&[update]);
    }

    #[test]
    fn test_apply_multiple_updates() {
        let ctx = ToolPermissionContext::default();
        let updates = vec![
            PermissionUpdate::AddRules {
                rules: vec![PermissionRuleValue {
                    tool_name: "Bash".into(),
                    rule_content: None,
                }],
                behavior: PermissionBehavior::Allow,
                destination: PermissionUpdateDestination::Session,
            },
            PermissionUpdate::SetMode {
                mode: ExternalPermissionMode::Plan,
                destination: PermissionUpdateDestination::Session,
            },
        ];
        let new_ctx = apply_permission_updates(&ctx, &updates);
        assert_eq!(new_ctx.mode, PermissionMode::Plan);
        assert!(new_ctx.always_allow_rules.contains_key("session"));
    }

    #[test]
    fn test_replace_rules() {
        let mut ctx = ToolPermissionContext::default();
        ctx.always_allow_rules
            .insert("session".into(), vec!["old_rule".into()]);
        let update = PermissionUpdate::ReplaceRules {
            rules: vec![PermissionRuleValue {
                tool_name: "Bash".into(),
                rule_content: None,
            }],
            behavior: PermissionBehavior::Allow,
            destination: PermissionUpdateDestination::Session,
        };
        let new_ctx = apply_permission_update(&ctx, &update);
        let rules = new_ctx.always_allow_rules.get("session").unwrap();
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0], "Bash");
    }
}
