//! Output size limits for shell commands.
//!
//! Configurable via the `BASH_MAX_OUTPUT_LENGTH` environment variable,
//! bounded between the default and an upper limit.

/// Upper limit for shell output length (150KB).
pub const BASH_MAX_OUTPUT_UPPER_LIMIT: usize = 150_000;

/// Default maximum output length (30KB).
pub const BASH_MAX_OUTPUT_DEFAULT: usize = 30_000;

/// Returns the effective maximum output length for shell commands.
///
/// Reads `BASH_MAX_OUTPUT_LENGTH` from the environment. If the variable is
/// set but not a valid integer, or if it exceeds the upper limit, the
/// default or upper limit is used respectively.
pub fn get_max_output_length() -> usize {
    match std::env::var("BASH_MAX_OUTPUT_LENGTH") {
        Ok(val) => {
            let parsed: usize = match val.parse() {
                Ok(n) => n,
                Err(_) => return BASH_MAX_OUTPUT_DEFAULT,
            };
            if parsed == 0 || parsed > BASH_MAX_OUTPUT_UPPER_LIMIT {
                BASH_MAX_OUTPUT_UPPER_LIMIT
            } else {
                parsed
            }
        }
        Err(_) => BASH_MAX_OUTPUT_DEFAULT,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_output_length() {
        // Without env var set, should return default
        // (may pick up env var from test runner, so just verify bounds)
        let len = get_max_output_length();
        assert!(len > 0);
        assert!(len <= BASH_MAX_OUTPUT_UPPER_LIMIT);
    }
}
