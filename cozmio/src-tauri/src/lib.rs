// src-tauri: Tauri desktop app integration layer.
// Business modules live in independent workspace crates during migration.

// Re-export independent crates for backward compatibility with old
// `crate::module::...` paths while the glue layer is being thinned.
pub use cozmio_consolidation as consolidation;
pub use cozmio_context as context;
pub use cozmio_coordinator as coordinator;
pub use cozmio_core::errors;
pub use cozmio_core::logging;
pub use cozmio_core::traces;
pub use cozmio_curator as curator;
pub use cozmio_eval as evaluation;
pub use cozmio_executors as executors;
pub use cozmio_fact_stream as fact_stream;
pub use cozmio_foreground as foreground;
pub use cozmio_hooks as hooks;
pub use cozmio_judgment as judgment;
pub use cozmio_mcp as mcp;
pub use cozmio_memory as memory;
pub use cozmio_observer as observer;
pub use cozmio_perception as perception;
pub use cozmio_query as query;
pub use cozmio_recall as recall;
pub use cozmio_skills as skills;
pub use cozmio_sources as sources;
pub use cozmio_subagent as subagent;
pub use cozmio_tools as tools;
pub use cozmio_world as world;

// Modules still local to src-tauri
pub mod agent_contract;
pub mod commands;
pub mod config;
mod hardware_pebble;
pub mod injective;
pub mod maintenance;
pub mod projects;
pub mod relay;
pub mod runtime;
pub mod utils;
