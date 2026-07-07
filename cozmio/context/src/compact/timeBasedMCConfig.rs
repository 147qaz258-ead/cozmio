//! Time-based micro-compact configuration.
//!
//! Provides default config and validation for time-based micro-compaction.
//! Validation returns Result<(), String> with descriptive error messages.

use super::types::TimeBasedMCConfig;

/// Returns the default time-based micro-compact configuration.
pub fn get_default_time_based_mc_config() -> TimeBasedMCConfig {
    TimeBasedMCConfig::default()
}

/// Validates a time-based micro-compact config, returning an error message
/// if any field is out of bounds.
pub fn validate_time_based_mc_config(config: &TimeBasedMCConfig) -> Result<(), String> {
    if config.gap_threshold_minutes == 0 {
        return Err("gap_threshold_minutes must be > 0".to_string());
    }
    if config.gap_threshold_minutes > 1440 {
        return Err("gap_threshold_minutes must be <= 1440 (24h)".to_string());
    }
    if config.keep_recent == 0 {
        return Err("keep_recent must be > 0".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_is_valid() {
        let config = get_default_time_based_mc_config();
        assert!(validate_time_based_mc_config(&config).is_ok());
    }

    #[test]
    fn default_config_values() {
        let config = get_default_time_based_mc_config();
        assert!(!config.enabled);
        assert_eq!(config.gap_threshold_minutes, 60);
        assert_eq!(config.keep_recent, 5);
    }

    #[test]
    fn zero_gap_rejected() {
        let config = TimeBasedMCConfig {
            enabled: true,
            gap_threshold_minutes: 0,
            keep_recent: 5,
        };
        assert!(validate_time_based_mc_config(&config).is_err());
    }

    #[test]
    fn excessive_gap_rejected() {
        let config = TimeBasedMCConfig {
            enabled: true,
            gap_threshold_minutes: 1500,
            keep_recent: 5,
        };
        assert!(validate_time_based_mc_config(&config).is_err());
    }

    #[test]
    fn zero_keep_recent_rejected() {
        let config = TimeBasedMCConfig {
            enabled: true,
            gap_threshold_minutes: 30,
            keep_recent: 0,
        };
        assert!(validate_time_based_mc_config(&config).is_err());
    }

    #[test]
    fn valid_custom_config_passes() {
        let config = TimeBasedMCConfig {
            enabled: true,
            gap_threshold_minutes: 120,
            keep_recent: 10,
        };
        assert!(validate_time_based_mc_config(&config).is_ok());
    }
}
