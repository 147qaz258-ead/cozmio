// cozmio_foreground — foreground tiering and intent description

pub mod cold_start;
pub mod intervention;
pub mod prompt;
pub mod tiering;
pub mod ui;

// Re-export key types for convenience
pub use cold_start::{
    evaluate_cold_start, is_foreground_intervention_allowed, ColdStartConfig, ColdStartState,
};
pub use intervention::{from_judgment, try_from_judgment, ForegroundIntervention};
pub use prompt::generate_intent_description;
pub use tiering::{load_manifest, tier_action, ActionEntry, ActionTier, TieringManifest};
pub use ui::{ConfirmationResult, ForegroundConfirmation, MuteSwitch};
