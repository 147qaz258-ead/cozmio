use std::collections::BTreeMap;
use std::fmt;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

#[path = "lifecycle_descriptor.rs"]
pub mod lifecycle_descriptor;
#[path = "lifecycle_manager.rs"]
pub mod lifecycle_manager;
#[path = "lifecycle_types.rs"]
pub mod lifecycle_types;

pub use lifecycle_descriptor::ServiceDescriptor;
pub use lifecycle_manager::ServiceManager;
pub use lifecycle_types::{
    ServiceError, ServiceHealth, ServiceRuntime, ServiceStartOutcome, ServiceStarter, ServiceState,
    ShutdownSignal,
};
