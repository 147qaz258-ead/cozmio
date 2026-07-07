//! GrowthBook client key selection.
//!
//! Adapted from Claude Code's keys.ts for Cozmio.
//! Returns the appropriate GrowthBook SDK key based on environment
//! configuration. The `USER_TYPE === 'ant'` internal branching from
//! the original is removed — Cozmio always uses the external key.

/// GrowthBook SDK key for development (used when COZMIO_GROWTHBOOK_DEV is set).
const GROWTHBOOK_DEV_KEY: &str = "sdk-yZQvlplybuXjYh6L";

/// GrowthBook SDK key for production (external).
const GROWTHBOOK_PROD_KEY: &str = "sdk-zAZezfDKGoZuXXKe";

/// Returns the GrowthBook client SDK key.
///
/// If `COZMIO_GROWTHBOOK_DEV` is set to a truthy value ("1", "true", "yes"),
/// returns the development key. Otherwise returns the production external key.
pub fn get_growthbook_client_key() -> &'static str {
    if is_env_truthy("COZMIO_GROWTHBOOK_DEV") {
        GROWTHBOOK_DEV_KEY
    } else {
        GROWTHBOOK_PROD_KEY
    }
}

/// Check whether an environment variable is set to a truthy value.
///
/// Truthy values: "1", "true", "yes" (case-insensitive).
/// Absent or any other value is falsy.
fn is_env_truthy(var_name: &str) -> bool {
    match std::env::var(var_name) {
        Ok(val) => {
            let lower = val.to_ascii_lowercase();
            lower == "1" || lower == "true" || lower == "yes"
        }
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_returns_prod_key() {
        // Without COZMIO_GROWTHBOOK_DEV set, should return prod key
        std::env::remove_var("COZMIO_GROWTHBOOK_DEV");
        assert_eq!(get_growthbook_client_key(), GROWTHBOOK_PROD_KEY);
    }

    #[test]
    fn dev_key_when_env_set() {
        std::env::set_var("COZMIO_GROWTHBOOK_DEV", "1");
        assert_eq!(get_growthbook_client_key(), GROWTHBOOK_DEV_KEY);
        std::env::remove_var("COZMIO_GROWTHBOOK_DEV");
    }

    #[test]
    fn is_env_truthy_cases() {
        // Use a unique var to avoid interference from parallel tests
        let var = "_COZMIO_TEST_TRUTHY_KEYS";

        std::env::set_var(var, "1");
        assert!(is_env_truthy(var));

        std::env::set_var(var, "true");
        assert!(is_env_truthy(var));

        std::env::set_var(var, "TRUE");
        assert!(is_env_truthy(var));

        std::env::set_var(var, "yes");
        assert!(is_env_truthy(var));

        std::env::set_var(var, "0");
        assert!(!is_env_truthy(var));

        std::env::set_var(var, "false");
        assert!(!is_env_truthy(var));

        std::env::set_var(var, "random");
        assert!(!is_env_truthy(var));

        std::env::remove_var(var);
        assert!(!is_env_truthy(var));
    }
}
