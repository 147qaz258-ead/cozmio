//! Shared contracts used across agent boundaries.
//!
//! Agent implementations should depend on this facade for cross-agent data
//! exchange instead of importing sibling agent modules directly.

pub mod inbox {
    pub use crate::curator::inbox::{
        write_inbox_item_from_data_dir, write_inbox_item_if_changed_from_data_dir, InboxItemMeta,
        InboxSourceKind, InboxWriteResult,
    };
}

pub mod curator {
    pub use crate::curator::schema::TriggerReason;
}

pub mod model {
    pub use crate::recall::provider::{
        ChatChunkSink, ChatMessage, ChatProvider, ChatResponse, NoopChatChunkSink,
        ToolCallFunction, ToolCallRequest,
    };
}

pub mod paths {
    pub use crate::curator::paths::CuratorPaths;
    pub use crate::recall::paths::RecallAgentPaths;
}

pub mod trace {
    pub use crate::recall::trace::{read_trace_file, TraceEvent, TraceEventOwned, TraceWriter};
}
