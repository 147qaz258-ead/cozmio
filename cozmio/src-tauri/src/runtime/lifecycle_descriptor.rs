use super::*;

pub struct ServiceDescriptor {
    pub name: String,
    pub critical: bool,
    starter: Option<ServiceStarter>,
}

impl ServiceDescriptor {
    pub fn new(
        name: impl Into<String>,
        critical: bool,
        starter: impl FnOnce(ServiceRuntime) -> Result<ServiceStartOutcome, ServiceError>
            + Send
            + 'static,
    ) -> Self {
        Self {
            name: name.into(),
            critical,
            starter: Some(Box::new(starter)),
        }
    }

    pub fn detached(
        name: impl Into<String>,
        critical: bool,
        starter: impl FnOnce(ServiceRuntime) -> Result<(), ServiceError> + Send + 'static,
    ) -> Self {
        Self::new(name, critical, move |runtime| {
            starter(runtime)?;
            Ok(ServiceStartOutcome::Detached)
        })
    }

    pub fn thread(
        name: impl Into<String>,
        critical: bool,
        run: impl FnOnce(ServiceRuntime) + Send + 'static,
    ) -> Self {
        let name = name.into();
        let thread_name = name.clone();
        Self::new(name.clone(), critical, move |runtime| {
            let handle = std::thread::Builder::new()
                .name(format!("cozmio-service-{}", thread_name))
                .spawn(move || run(runtime))
                .map_err(|e| ServiceError::new(name, e.to_string()))?;
            Ok(ServiceStartOutcome::Thread(handle))
        })
    }

    pub(crate) fn start(
        &mut self,
        shutdown_signal: ShutdownSignal,
    ) -> Result<ServiceStartOutcome, ServiceError> {
        let starter = self
            .starter
            .take()
            .ok_or_else(|| ServiceError::new(&self.name, "service descriptor already started"))?;
        starter(ServiceRuntime::new(&self.name, shutdown_signal))
    }
}
