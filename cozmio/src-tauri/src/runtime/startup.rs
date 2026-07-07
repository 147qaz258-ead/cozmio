use std::path::{Path, PathBuf};
use std::sync::Arc;

pub use super::lifecycle::{
    ServiceDescriptor, ServiceError, ServiceHealth, ServiceManager, ServiceRuntime,
    ServiceStartOutcome, ServiceState,
};
#[path = "startup_curator.rs"]
pub mod startup_curator;
#[path = "startup_daily.rs"]
pub mod startup_daily;
#[path = "startup_descriptors.rs"]
pub mod startup_descriptors;
#[path = "startup_memory.rs"]
pub mod startup_memory;
#[path = "startup_screen.rs"]
pub mod startup_screen;

pub use startup_daily::{daily_summary_descriptor, perf_monitor_descriptor, retention_descriptor};
pub use startup_descriptors::{
    curator_trigger_descriptor, fact_stream_compressor_descriptor, fact_stream_sampler_descriptor,
    memory_runtime_descriptor, memory_runtime_descriptor_with_app, ollama_warmup_descriptor,
    pebble_poller_descriptor, query_descriptor, register_all, register_all_with_app,
    resource_probe_descriptor, screen_capture_descriptor, screen_capture_descriptor_with_app,
    screen_retention_descriptor, world_daemon_descriptor, world_projector_descriptor,
    world_signal_feeder_descriptor,
};
