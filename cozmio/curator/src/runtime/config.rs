//! Minimal runtime config for standalone curator mode.
//!
//! In the full app, this loads cozmio.json and migrates legacy config. In
//! standalone mode, config loading is unavailable — callers fall back to
//! compiled defaults (e.g. DEFAULT_NIGHTLY_HOUR).

/// Effective config returned by load_effective_config.
/// Minimal stub — the full version lives in src-tauri's runtime.
pub struct EffectiveConfig;

impl EffectiveConfig {
    /// Convert to legacy config shape. Returns defaults since standalone
    /// mode has no config file.
    pub fn to_legacy_config(&self) -> LegacyConfig {
        LegacyConfig {
            curator_nightly_hour: None,
        }
    }
}

/// Legacy config shape consumed by trigger_monitor.
pub struct LegacyConfig {
    pub curator_nightly_hour: Option<u32>,
}

/// Load effective config. In standalone mode, always returns Err so
/// callers use compiled defaults.
pub fn load_effective_config() -> Result<EffectiveConfig, String> {
    Err("runtime config not available in standalone curator mode".to_string())
}
