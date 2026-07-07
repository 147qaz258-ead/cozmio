pub mod budget;
pub mod budget_gate;
pub mod budget_runtime;
pub mod chat_types;
pub mod commands;
pub mod compactor;
pub mod config;
pub mod context_bundle;
#[cfg(test)]
mod context_bundle_tests;
pub mod daily_summary;
pub mod micro_compact;
pub mod model_client;
pub mod model_coordinator;
pub mod model_route;
pub mod model_router;
pub mod model_trace;
pub mod paths;

pub use context_bundle::{recall_context_bundle, ContextBundle, ContextSection};

// RP-3: Untranslated modules from claude-code
#[cfg(feature = "untranslated")]
pub mod build;
pub mod compact;
#[cfg(feature = "untranslated")]
pub mod model;
#[cfg(feature = "untranslated")]
pub mod model_api;
