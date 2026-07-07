//! Providers assemble context roots and entries from module-level declarations.
//!
//! This module is a pure aggregator: it collects roots and entries from
//! the module-owned `context_provider.rs` files. It does NOT own any
//! entrypoint facts — those belong to the declaring modules.
//!
//! The workspace and traces providers are temporarily placed here until
//! a dedicated module owns them (see Risk in RP-1 plan).
//!
//! RP-1 / RP-3-3 / RP-5-2: `build_resident_content` assembles the always-injected
//! resident context (identity, working memory metadata, current screen, today
//! evidence). Long-term memory remains discoverable through context entries and
//! tools; it is not injected as default prose.

use std::path::Path;

use rusqlite::Connection;

use super::entry::{ContextEntry, ContextRoot, ResidentContent, ResidentContext, RuntimeState};
use crate::perception_tiers::{build_tiered_perception, TieredPerception};

#[path = "runtime_context_build.rs"]
pub mod runtime_context_build;
/// RP-7: Minimal identity template — just the heading.
/// No hardcoded Chinese prompt, no behavior principles.
/// The model infers its role from system prompt, not from this template.
#[path = "runtime_provider_base.rs"]
pub mod runtime_provider_base;
#[path = "runtime_provider_text.rs"]
pub mod runtime_provider_text;
#[path = "runtime_resident.rs"]
pub mod runtime_resident;

pub use runtime_context_build::{build_recall_runtime_context, build_recall_runtime_context_parts};
#[cfg(test)]
pub(crate) use runtime_provider_base::adjust_budget;
pub(crate) use runtime_provider_base::{
    open_screen_db, truncate_to_token_budget, DEFAULT_IDENTITY, MAINTENANCE_TOKEN_THRESHOLD,
    RESIDENT_TOKEN_BUDGET,
};
pub(crate) use runtime_provider_text::estimate_tokens;
#[cfg(test)]
pub(crate) use runtime_provider_text::read_head;
pub use runtime_resident::build_resident_content;

#[cfg(test)]
#[path = "runtime_provider_tests_budget.rs"]
mod runtime_provider_tests_budget;
#[cfg(test)]
#[path = "runtime_provider_tests_context.rs"]
mod runtime_provider_tests_context;
