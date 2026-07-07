//! Fact-stream types inlined from cozmio_memory to avoid a cyclic dependency.
//!
//! The canonical definitions live in `cozmio_memory::fact_stream`. This module
//! provides the subset needed by `cozmio_perception` so that it compiles
//! without depending on `cozmio_memory` (which would create a cycle through
//! cozmio_recall -> cozmio_context -> cozmio_perception).

pub mod reader;
pub mod schema;
pub mod storage;
