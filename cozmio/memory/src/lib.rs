// Original cozmio_memory modules
pub mod agent_memory;
pub mod competition;
pub mod context_slices;
pub mod db;
pub mod decision_memory;
pub mod embed_disabled;
pub mod embed_fastreembed;
pub mod embed_mock;
pub mod embed_provider;
pub mod error;
pub mod evidence;
pub mod executor_memory_suggestion;
pub mod importer;
pub mod memory_events;
pub mod perception_storage_stub;
pub mod schema;
pub mod search;
pub mod seed;
pub mod skill_memory;
pub mod slice_builder;
pub mod task_threads;
pub mod thread_linker;
pub mod utils;
pub mod vec_store;

// Modules from src-tauri/src/memory/
pub mod adapters;
pub mod audit;
pub mod backlog_migration;
pub mod branch;
pub mod branch_compactor;
pub mod budget;
pub mod chat_commands;
pub mod chunk;
pub mod commands;
pub mod competition_commands;
pub mod compression_slice;
pub mod context_provider;
#[allow(deprecated)]
pub mod digestion;
pub mod dream_loop;
pub mod experience_recorder;
pub mod feedback_commands;
pub mod gold_writer;
pub mod identity_bootstrap;
pub mod job;
pub mod memory_contract;
pub mod memory_entries_store;
pub mod memory_entry;
pub mod migration;
pub mod model_memory_files;
pub mod packet;
pub mod paths;
pub mod run_guide;
pub mod scheduler;
pub mod sleep_loop;
pub mod spine;
pub mod time_index;
pub mod tools;
pub mod tree_index;
pub mod vector;
pub mod workspace_bootstrap;

// RP-3: Untranslated modules from claude-code
#[cfg(feature = "untranslated")]
pub mod session;

// re-exports (original cozmio_memory)
pub use importer::{default_action_log_path, import_from_file, ActionRecord, ImportResult};
pub use schema::run_migrations;
pub use seed::seed_demo_data;
pub use slice_builder::build_slices_from_events;
pub use thread_linker::{link_events_to_threads, relink_all_events};

// re-export types (original cozmio_memory)
pub use agent_memory::{
    AgentMemory, AgentMemoryEmbeddingBackfillResult, AgentMemoryEmbeddingRowResult,
    AgentMemoryStore, ConsolidationRun, ExperienceSource, HybridRecallBatch, HybridRecallResult,
    MemoryOperation, MemoryOperationRecord, MemoryWrite,
};
pub use competition::{ActivityNote, EvidenceRef, MemoryCompetition, MemoryCore, ReminderContext};
pub use context_slices::{ContextSlice, ContextSlicesStore};
pub use db::Database;
pub use decision_memory::{Decision, DecisionMemoryStore};
pub use embed_provider::{create_provider, EmbeddingProvider, ProviderType};
pub use error::MemoryError;
pub use evidence::{EvidenceEnvelope, EvidenceValidationError, SourceType};
pub use memory_events::{MemoryEvent, MemoryEventsStore};
pub use search::SearchQuery;
pub use skill_memory::{Skill, SkillMemoryStore};
pub use task_threads::{TaskThread, TaskThreadUpdate, TaskThreadsStore};
pub use vec_store::InMemoryVecStore;

// re-exports (from src-tauri/src/memory/)
pub use adapters::{AdapterRegistry, MemorySourceAdapter};
pub use paths::MemoryRuntimePaths;
pub use workspace_bootstrap::{
    bootstrap_workspace as bootstrap, CapabilityManifest, CapabilityRoot,
};
