use super::*;
pub struct ServiceManager {
    descriptors: Vec<ServiceDescriptor>,
    handles: Vec<ServiceStartOutcome>,
    states: BTreeMap<String, ServiceHealth>,
    shutdown_signal: ShutdownSignal,
}

impl ServiceManager {
    pub fn new() -> Self {
        Self {
            descriptors: Vec::new(),
            handles: Vec::new(),
            states: BTreeMap::new(),
            shutdown_signal: ShutdownSignal::new(),
        }
    }

    pub fn register(&mut self, descriptor: ServiceDescriptor) -> &mut Self {
        self.states.insert(
            descriptor.name.clone(),
            ServiceHealth {
                name: descriptor.name.clone(),
                critical: descriptor.critical,
                state: ServiceState::Registered,
            },
        );
        self.descriptors.push(descriptor);
        self
    }

    pub fn register_all(
        &mut self,
        descriptors: impl IntoIterator<Item = ServiceDescriptor>,
    ) -> &mut Self {
        for descriptor in descriptors {
            self.register(descriptor);
        }
        self
    }

    pub fn start_all(&mut self) -> Result<(), ServiceError> {
        let mut first_critical_error = None;
        let descriptors = std::mem::take(&mut self.descriptors);

        for mut descriptor in descriptors {
            self.set_state(&descriptor.name, ServiceState::Starting);
            match descriptor.start(self.shutdown_signal.clone()) {
                Ok(handle) => {
                    log::info!(
                        "[services] service started name={} critical={}",
                        descriptor.name,
                        descriptor.critical
                    );
                    self.handles.push(handle);
                    self.set_state(&descriptor.name, ServiceState::Running);
                }
                Err(error) => {
                    log::error!(
                        "[services] service failed name={} critical={} error={}",
                        descriptor.name,
                        descriptor.critical,
                        error
                    );
                    self.set_state(
                        &descriptor.name,
                        ServiceState::Failed {
                            error: error.message.clone(),
                        },
                    );
                    if descriptor.critical && first_critical_error.is_none() {
                        first_critical_error = Some(error);
                    }
                }
            }
        }

        match first_critical_error {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    pub fn request_shutdown(&mut self) {
        self.shutdown_signal.request();
        for health in self.states.values_mut() {
            if health.state == ServiceState::Running {
                health.state = ServiceState::Stopping;
            }
        }
    }

    pub fn health_check(&self) -> Vec<ServiceHealth> {
        self.states.values().cloned().collect()
    }

    pub fn state(&self, name: &str) -> Option<ServiceState> {
        self.states.get(name).map(|health| health.state.clone())
    }

    pub fn shutdown_signal(&self) -> ShutdownSignal {
        self.shutdown_signal.clone()
    }

    fn set_state(&mut self, name: &str, state: ServiceState) {
        if let Some(health) = self.states.get_mut(name) {
            health.state = state;
        }
    }
}

impl Default for ServiceManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn health_check_reports_registered_services_before_start() {
        let mut manager = ServiceManager::new();
        manager.register(ServiceDescriptor::detached("query", true, |_| Ok(())));

        let health = manager.health_check();
        assert_eq!(health.len(), 1);
        assert_eq!(health[0].name, "query");
        assert!(health[0].critical);
        assert_eq!(health[0].state, ServiceState::Registered);
    }

    #[test]
    fn start_all_marks_successful_services_running() {
        let mut manager = ServiceManager::new();
        manager.register(ServiceDescriptor::detached(
            "fact_stream_sampler",
            true,
            |_| Ok(()),
        ));

        let result = manager.start_all();

        assert!(result.is_ok());
        assert_eq!(
            manager.state("fact_stream_sampler"),
            Some(ServiceState::Running)
        );
    }

    #[test]
    fn noncritical_failure_is_recorded_without_failing_start_all() {
        let mut manager = ServiceManager::new();
        manager.register(ServiceDescriptor::detached(
            "world_daemon",
            false,
            |runtime| Err(ServiceError::new(runtime.name(), "python unavailable")),
        ));

        let result = manager.start_all();

        assert!(result.is_ok());
        assert_eq!(
            manager.state("world_daemon"),
            Some(ServiceState::Failed {
                error: "python unavailable".to_string()
            })
        );
    }

    #[test]
    fn critical_failure_is_returned_and_recorded() {
        let mut manager = ServiceManager::new();
        manager.register(ServiceDescriptor::detached("query", true, |runtime| {
            Err(ServiceError::new(runtime.name(), "port range exhausted"))
        }));
        manager.register(ServiceDescriptor::detached("world_daemon", false, |_| {
            Ok(())
        }));

        let result = manager.start_all();

        assert!(result.is_err());
        assert_eq!(
            manager.state("query"),
            Some(ServiceState::Failed {
                error: "port range exhausted".to_string()
            })
        );
        assert_eq!(manager.state("world_daemon"), Some(ServiceState::Running));
    }

    #[test]
    fn shutdown_signal_is_visible_to_registered_runtime() {
        let mut manager = ServiceManager::new();
        let seen_shutdown = Arc::new(AtomicBool::new(false));
        let seen_shutdown_clone = seen_shutdown.clone();
        manager.register(ServiceDescriptor::detached(
            "probe",
            false,
            move |runtime| {
                seen_shutdown_clone.store(runtime.shutdown_requested(), Ordering::SeqCst);
                Ok(())
            },
        ));

        manager.request_shutdown();
        let result = manager.start_all();

        assert!(result.is_ok());
        assert!(seen_shutdown.load(Ordering::SeqCst));
    }
}
