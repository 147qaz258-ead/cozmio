use super::*;
pub type ServiceStarter =
    Box<dyn FnOnce(ServiceRuntime) -> Result<ServiceStartOutcome, ServiceError> + Send>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServiceState {
    Registered,
    Starting,
    Running,
    Stopping,
    Stopped,
    Failed { error: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceHealth {
    pub name: String,
    pub critical: bool,
    pub state: ServiceState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceError {
    pub service: String,
    pub message: String,
}

impl ServiceError {
    pub fn new(service: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            service: service.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for ServiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.service, self.message)
    }
}

impl std::error::Error for ServiceError {}

#[derive(Clone)]
pub struct ShutdownSignal {
    requested: Arc<AtomicBool>,
}

impl ShutdownSignal {
    pub fn new() -> Self {
        Self {
            requested: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn request(&self) {
        self.requested.store(true, Ordering::SeqCst);
    }

    pub fn is_requested(&self) -> bool {
        self.requested.load(Ordering::SeqCst)
    }
}

impl Default for ShutdownSignal {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone)]
pub struct ServiceRuntime {
    name: String,
    shutdown_signal: ShutdownSignal,
}

impl ServiceRuntime {
    pub(crate) fn new(name: impl Into<String>, shutdown_signal: ShutdownSignal) -> Self {
        Self {
            name: name.into(),
            shutdown_signal,
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn shutdown_requested(&self) -> bool {
        self.shutdown_signal.is_requested()
    }
}

pub enum ServiceStartOutcome {
    Detached,
    Thread(std::thread::JoinHandle<()>),
    AsyncTask(tauri::async_runtime::JoinHandle<()>),
}
