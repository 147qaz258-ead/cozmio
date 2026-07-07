//! HTTP compatibility facade for the generic model tool surface.
//!
//! Tool definitions and pure implementations live in `crate::tools`.
//! This module remains so existing HTTP route paths and older imports keep
//! working while ownership sits in the top-level tools feature.

pub use super::api_tool_registry as registry;

pub use cozmio_tools::{
    bash, edit, get_screenshot, glob, grep, memory_search, read, web_fetch, write, ToolContext,
    ToolError,
};

pub fn router() -> axum::Router<cozmio_tools::AppState> {
    use axum::routing::{get, post};
    axum::Router::new()
        .route(
            "/tools/read",
            get(cozmio_tools::read::handler::read_handler),
        )
        .route(
            "/tools/grep",
            get(cozmio_tools::grep::handler::grep_handler),
        )
        .route(
            "/tools/glob",
            get(cozmio_tools::glob::handler::glob_handler),
        )
        .route(
            "/tools/write",
            post(cozmio_tools::write::handler::write_handler),
        )
        .route(
            "/tools/edit",
            post(cozmio_tools::edit::handler::edit_handler),
        )
        .route(
            "/tools/bash",
            post(cozmio_tools::bash::handler::bash_handler),
        )
        .route(
            "/tools/web_fetch",
            post(cozmio_tools::web_fetch::handler::web_fetch_handler),
        )
        .route(
            "/tools/get_screenshot",
            get(cozmio_tools::get_screenshot::handler::handle_get_screenshot),
        )
        .route(
            "/tools/memory_search",
            get(cozmio_tools::memory_search::handler::memory_search_handler),
        )
}

#[allow(dead_code)]
pub(crate) fn map_tool_error(err: ToolError) -> axum::response::Response {
    cozmio_tools::map_tool_error(err)
}
