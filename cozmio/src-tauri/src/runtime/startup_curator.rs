use super::*;
pub(crate) async fn start_curator_trigger_service(data_dir: PathBuf) {
    use tokio::sync::RwLock;

    let cfg = crate::runtime::config::load_effective_config()
        .map(|e| e.to_legacy_config())
        .unwrap_or_default();
    let app_paths = crate::utils::paths::AppPaths::new(&data_dir);
    let curator_paths = app_paths.curator.clone();
    if let Err(e) = curator_paths.ensure_dirs() {
        log::error!("[memory_curator] ensure_dirs failed: {}", e);
        return;
    }
    let recall_paths = crate::recall::paths::RecallAgentPaths::from_data_dir(&data_dir);
    if let Err(e) = recall_paths.ensure_dirs() {
        log::warn!("[memory_curator] recall ensure_dirs failed: {}", e);
    }

    let context_cfg: cozmio_context::config::Config =
        match serde_json::from_value(serde_json::to_value(&cfg).unwrap_or_default()) {
            Ok(c) => c,
            Err(e) => {
                log::error!(
                    "[memory_curator] config conversion failed: {} - curator will not start",
                    e
                );
                return;
            }
        };
    let router = match cozmio_context::model_router::AgentModelRouter::new(&context_cfg) {
        Ok(r) => r,
        Err(e) => {
            log::error!(
                "[memory_curator] model route validation failed: {} - curator will not start",
                e
            );
            return;
        }
    };
    let snapshot = match router.resolve("memory_curator") {
        Some(s) => s.clone(),
        None => {
            log::error!("[memory_curator] no route found - curator will not start");
            return;
        }
    };
    router.log_route("memory_curator");

    let provider: Arc<dyn crate::recall::provider::ChatProvider> =
        match crate::recall::provider::create_provider_from_snapshot(&snapshot, "memory_curator") {
            Ok(p) => Arc::from(p),
            Err(e) => {
                log::error!(
                    "[memory_curator] create_provider_from_snapshot failed: {} - curator will not start",
                    e
                );
                return;
            }
        };
    let effective_model_arc = Arc::new(RwLock::new(snapshot.model.clone()));
    let cozmio_version = env!("CARGO_PKG_VERSION").to_string();

    log::info!(
        "[memory_curator] starting trigger loop (model={}, route={}, source={:?})",
        snapshot.model,
        snapshot.route_name,
        snapshot.source
    );
    let handle = crate::curator::trigger_monitor::spawn_trigger_loop(
        curator_paths.into(),
        recall_paths,
        provider,
        effective_model_arc,
        cozmio_version,
    );
    std::mem::forget(handle);
}
