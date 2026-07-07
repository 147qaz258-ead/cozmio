//! Context Compact — Full compaction system from TS reference.
//!
//! This module provides the complete compaction system translated from the
//! TypeScript reference in claude-code, including:
//!
//! - **Auto-compaction**: Token threshold triggers and circuit-breaker logic
//! - **Micro-compaction**: Time-based and API-based tool result clearing
//! - **Compaction warnings**: Suppression state and subscriber hooks
//! - **Message grouping**: API-round boundary grouping for partial compaction
//! - **Post-compaction cleanup**: Cache and state reset after compaction
//! - **Session memory compaction**: Lightweight compaction using session memory
//! - **Prompt building**: System and user prompts for the compaction model call
//!
//! All triggers are mechanical budget checks. No semantic judgment.
//!
//! The `compactor/` submodule provides the simplified budget-check compaction
//! and runtime handoff. This `compact/` module extends it with the full
//! feature set from the TS reference.

#[allow(non_snake_case)]
pub mod apiMicrocompact;
#[allow(non_snake_case)]
pub mod autoCompact;
pub mod compact;
#[allow(non_snake_case)]
pub mod compactWarningHook;
#[allow(non_snake_case)]
pub mod compactWarningState;
pub mod grouping;
#[allow(non_snake_case)]
pub mod microCompact;
#[allow(non_snake_case)]
pub mod postCompactCleanup;
pub mod prompt;
#[allow(non_snake_case)]
pub mod sessionMemoryCompact;
#[allow(non_snake_case)]
pub mod timeBasedMCConfig;
pub mod types;

// Re-export key types and functions from the public API.
pub use types::{
    AutoCompactResult, AutoCompactTrackingState, BoundaryMarker, CompactTrigger,
    CompactionResult, CompactionUsage, ContextEditStrategy, ContextManagementConfig,
    MicrocompactInfo, MicrocompactMessageRef, MicrocompactResult, PartialCompactDirection,
    PendingCacheEdits, PreservedMessageRef, PreservedSegment, RecompactionInfo,
    SessionMemoryCompactConfig, SummarizeMetadata, SummaryMessage, TimeBasedMCConfig,
    TimeBasedTriggerResult, TokenWarningState,
    // Constants
    AUTOCOMPACT_BUFFER_TOKENS, ERROR_THRESHOLD_BUFFER_TOKENS,
    IMAGE_MAX_TOKEN_SIZE, MANUAL_COMPACT_BUFFER_TOKENS,
    MAX_CONSECUTIVE_AUTOCOMPACT_FAILURES, MAX_OUTPUT_TOKENS_FOR_SUMMARY,
    MAX_PTL_RETRIES, POST_COMPACT_MAX_FILES_TO_RESTORE,
    POST_COMPACT_MAX_TOKENS_PER_FILE, POST_COMPACT_MAX_TOKENS_PER_SKILL,
    POST_COMPACT_SKILLS_TOKEN_BUDGET, POST_COMPACT_TOKEN_BUDGET,
    TIME_BASED_MC_CLEARED_MESSAGE, WARNING_THRESHOLD_BUFFER_TOKENS,
};

pub use autoCompact::{
    build_recompaction_info, calculate_token_warning_state, get_auto_compact_threshold,
    get_blocking_limit, get_effective_context_window, is_circuit_breaker_tripped,
    should_auto_compact,
};

pub use compact::{
    annotate_boundary_with_preserved_segment, build_post_compact_messages,
    create_compaction_result_from_session_memory, estimate_tokens_padded,
    merge_hook_instructions, strip_images_from_messages,
    truncate_head_for_ptl_retry,
};

pub use compactWarningState::{
    clear_compact_warning_suppression, is_compact_warning_suppressed,
    suppress_compact_warning,
};

pub use grouping::{count_api_rounds, group_messages_by_api_round, select_groups_to_drop};

pub use microCompact::{
    collect_compactable_tool_ids, estimate_message_tokens,
    evaluate_time_based_trigger_with_timestamp, is_compactable_tool,
    microcompact_messages,
};

pub use apiMicrocompact::{get_api_context_management, ApiMicrocompactOptions};

pub use postCompactCleanup::{
    is_main_thread_compact, run_post_compact_cleanup, PostCompactCleanupRegistry,
};

pub use prompt::{
    format_compact_summary, get_compact_prompt, get_compact_user_summary_message,
    get_partial_compact_prompt,
};

pub use sessionMemoryCompact::{
    calculate_messages_to_keep_index, has_text_blocks, try_session_memory_compaction,
    SessionMemoryCompactResult,
};

pub use timeBasedMCConfig::{
    get_default_time_based_mc_config, validate_time_based_mc_config,
};
