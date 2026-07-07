//! Shared utilities for expanding environment variables in MCP server configurations.

use regex::Regex;
use std::env;

/// Result of expanding environment variables in a string.
#[derive(Debug, Clone)]
pub struct ExpansionResult {
    /// The string with environment variables expanded.
    pub expanded: String,
    /// List of variable names that were not found and had no default value.
    pub missing_vars: Vec<String>,
}

/// Expand environment variables in a string value.
///
/// Handles `${VAR}` and `${VAR:-default}` syntax.
/// Returns the expanded string and a list of missing variable names
/// (variables that were not set and had no default value).
pub fn expand_env_vars_in_string(value: &str) -> ExpansionResult {
    let re = Regex::new(r"\$\{([^}]+)\}").expect("invalid env var regex");
    let mut missing_vars: Vec<String> = Vec::new();

    let expanded = re
        .replace_all(value, |caps: &regex::Captures<'_>| -> String {
            let var_content = &caps[1];
            // Split on ":-" to support default values (limit to 2 parts)
            let parts: Vec<&str> = var_content.splitn(2, ":-").collect();
            let var_name = parts[0];

            match env::var(var_name) {
                Ok(env_value) => env_value,
                Err(_) => {
                    if parts.len() > 1 {
                        // Default value provided
                        parts[1].to_string()
                    } else {
                        // Track missing variable for error reporting
                        missing_vars.push(var_name.to_string());
                        // Return original if not found (allows debugging but will be reported as error)
                        caps[0].to_string()
                    }
                }
            }
        })
        .into_owned();

    ExpansionResult {
        expanded,
        missing_vars,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    #[test]
    fn test_expand_existing_var() {
        env::set_var("COZMIO_TEST_EXPAND", "hello");
        let result = expand_env_vars_in_string("prefix_${COZMIO_TEST_EXPAND}_suffix");
        assert_eq!(result.expanded, "prefix_hello_suffix");
        assert!(result.missing_vars.is_empty());
        env::remove_var("COZMIO_TEST_EXPAND");
    }

    #[test]
    fn test_expand_missing_var_with_default() {
        env::remove_var("COZMIO_TEST_MISSING_VAR_XYZ");
        let result = expand_env_vars_in_string("${COZMIO_TEST_MISSING_VAR_XYZ:-fallback}");
        assert_eq!(result.expanded, "fallback");
        assert!(result.missing_vars.is_empty());
    }

    #[test]
    fn test_expand_missing_var_no_default() {
        env::remove_var("COZMIO_TEST_MISSING_NO_DEFAULT");
        let result = expand_env_vars_in_string("${COZMIO_TEST_MISSING_NO_DEFAULT}");
        assert_eq!(result.expanded, "${COZMIO_TEST_MISSING_NO_DEFAULT}");
        assert_eq!(result.missing_vars, vec!["COZMIO_TEST_MISSING_NO_DEFAULT"]);
    }
}
