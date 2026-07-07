use super::*;
use crate::runtime::startup::startup_curator::start_curator_trigger_service;
use crate::runtime::startup::startup_memory::memory_runtime_descriptor_inner;
use crate::runtime::startup::startup_screen::start_screen_capture_service;
pub fn register_all(data_dir: &Path) -> Vec<ServiceDescriptor> {
    vec![
        query_descriptor(data_dir),
        screen_capture_descriptor(data_dir),
        screen_retention_descriptor(data_dir),
        fact_stream_sampler_descriptor(data_dir),
        fact_stream_compressor_descriptor(data_dir),
        world_projector_descriptor(data_dir),
        world_daemon_descriptor(data_dir),
        world_signal_feeder_descriptor(data_dir),
        memory_runtime_descriptor(data_dir),
        curator_trigger_descriptor(data_dir),
        ollama_warmup_descriptor(),
        resource_probe_descriptor(),
        daily_summary_descriptor(data_dir),
        retention_descriptor(data_dir),
        perf_monitor_descriptor(data_dir),
    ]
}

pub fn register_all_with_app(
    app_handle: tauri::AppHandle,
    data_dir: &Path,
) -> Vec<ServiceDescriptor> {
    let mut descriptors = Vec::with_capacity(14);
    descriptors.push(pebble_poller_descriptor(app_handle.clone()));
    descriptors.extend(register_all(data_dir));
    if let Some(screen_capture) = descriptors
        .iter_mut()
        .find(|descriptor| descriptor.name == "screen_capture")
    {
        *screen_capture = screen_capture_descriptor_with_app(app_handle.clone(), data_dir);
    }

    if let Some(memory_runtime) = descriptors
        .iter_mut()
        .find(|descriptor| descriptor.name == "memory_runtime")
    {
        *memory_runtime = memory_runtime_descriptor_with_app(app_handle, data_dir);
    }

    descriptors
}

pub fn query_descriptor(data_dir: &Path) -> ServiceDescriptor {
    let data_dir = data_dir.to_path_buf();
    ServiceDescriptor::new("query", true, move |_| {
        let handle = tauri::async_runtime::spawn(async move {
            let storage = crate::fact_stream::storage::FactStreamStorage::new(&data_dir);
            let reader = crate::fact_stream::reader::FactStreamReader::new(storage);
            let server = crate::query::api_server::QueryApiServer::new(reader, data_dir.clone());
            if let Err(error) = server.serve().await {
                log::error!("query HTTP server stopped: {}", error);
            }
        });
        Ok(ServiceStartOutcome::AsyncTask(handle))
    })
}

pub fn screen_capture_descriptor(data_dir: &Path) -> ServiceDescriptor {
    let data_dir = data_dir.to_path_buf();
    ServiceDescriptor::thread("screen_capture", true, move |_| {
        start_screen_capture_service(data_dir, None);
    })
}

pub fn screen_capture_descriptor_with_app(
    app_handle: tauri::AppHandle,
    data_dir: &Path,
) -> ServiceDescriptor {
    let data_dir = data_dir.to_path_buf();
    ServiceDescriptor::thread("screen_capture", true, move |_| {
        start_screen_capture_service(data_dir, Some(app_handle));
    })
}

pub fn screen_retention_descriptor(data_dir: &Path) -> ServiceDescriptor {
    let data_dir = data_dir.to_path_buf();
    ServiceDescriptor::new("screen_retention", false, move |_| {
        // Wrap in tauri::async_runtime::spawn so the inner tokio::spawn inside
        // perception::retention::spawn_retention_loop has a runtime context.
        // The detached starter runs synchronously on the main setup thread,
        // which has no entered Tokio runtime — calling tokio::spawn directly
        // panics with "there is no reactor running". This matches the pattern
        // used by fact_stream_sampler/compressor descriptors.
        let handle = tauri::async_runtime::spawn(async move {
            let app_paths = crate::utils::paths::AppPaths::new(&data_dir);
            let retention_handle = crate::perception::retention::spawn_retention_loop(
                &app_paths.perception.screen.db_path,
                &app_paths.perception.screen.videos_dir,
            );
            std::mem::forget(retention_handle);
        });
        Ok(ServiceStartOutcome::AsyncTask(handle))
    })
}

pub fn fact_stream_sampler_descriptor(data_dir: &Path) -> ServiceDescriptor {
    let data_dir = data_dir.to_path_buf();
    ServiceDescriptor::new("fact_stream_sampler", true, move |_| {
        Ok(ServiceStartOutcome::AsyncTask(
            crate::fact_stream::runner::spawn_sampler_loop(&data_dir),
        ))
    })
}

pub fn fact_stream_compressor_descriptor(data_dir: &Path) -> ServiceDescriptor {
    let data_dir = data_dir.to_path_buf();
    ServiceDescriptor::new("fact_stream_compressor", false, move |_| {
        Ok(ServiceStartOutcome::AsyncTask(
            crate::fact_stream::runner::spawn_compressor_loop(&data_dir),
        ))
    })
}

pub fn world_projector_descriptor(data_dir: &Path) -> ServiceDescriptor {
    let data_dir = data_dir.to_path_buf();
    ServiceDescriptor::new("world_projector", true, move |_| {
        // Wrap in tauri::async_runtime::spawn so the inner tokio::spawn inside
        // world::spawn_world_projector_loop has a runtime context. The new
        // starter runs synchronously on the main setup thread, which has no
        // entered Tokio runtime — calling tokio::spawn directly panics with
        // "there is no reactor running". This matches the screen_retention fix.
        let handle = tauri::async_runtime::spawn(async move {
            let inner = crate::world::spawn_world_projector_loop(&data_dir);
            std::mem::forget(inner);
        });
        Ok(ServiceStartOutcome::AsyncTask(handle))
    })
}

pub fn world_daemon_descriptor(data_dir: &Path) -> ServiceDescriptor {
    let data_dir = data_dir.to_path_buf();
    ServiceDescriptor::detached("world_daemon", false, move |_| {
        crate::world::daemon::spawn_world_daemon_loop(data_dir);
        Ok(())
    })
}

pub fn world_signal_feeder_descriptor(data_dir: &Path) -> ServiceDescriptor {
    let data_dir = data_dir.to_path_buf();
    ServiceDescriptor::detached("world_signal_feeder", false, move |_| {
        crate::world::daemon::spawn_signal_feeder(data_dir);
        Ok(())
    })
}

pub fn memory_runtime_descriptor(data_dir: &Path) -> ServiceDescriptor {
    memory_runtime_descriptor_inner(None, data_dir)
}

pub fn memory_runtime_descriptor_with_app(
    app_handle: tauri::AppHandle,
    data_dir: &Path,
) -> ServiceDescriptor {
    memory_runtime_descriptor_inner(Some(app_handle), data_dir)
}

pub fn curator_trigger_descriptor(data_dir: &Path) -> ServiceDescriptor {
    let data_dir = data_dir.to_path_buf();
    ServiceDescriptor::new("curator_trigger", false, move |_| {
        let handle = tauri::async_runtime::spawn(async move {
            start_curator_trigger_service(data_dir).await;
        });
        Ok(ServiceStartOutcome::AsyncTask(handle))
    })
}

pub fn pebble_poller_descriptor(app_handle: tauri::AppHandle) -> ServiceDescriptor {
    ServiceDescriptor::detached("pebble_poller", false, move |_| {
        crate::hardware_pebble::device_connection::spawn_device_poller(app_handle);
        Ok(())
    })
}

pub fn ollama_warmup_descriptor() -> ServiceDescriptor {
    ServiceDescriptor::new("ollama_warmup", false, move |_| {
        let cfg = crate::runtime::config::load_effective_config()
            .map(|e| e.to_legacy_config())
            .unwrap_or_default();
        let handle = tauri::async_runtime::spawn(async move {
            log::info!("[ollama_warmup] waiting for Running state");
            crate::runtime::app_running::wait_until_running().await;
            // Short delay to let the UI settle before starting Ollama.
            // The warmup_ollama function now includes its own lifecycle
            // management: probe → start → wait-ready → warmup.
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            if !crate::runtime::app_running::is_running() {
                log::info!("[ollama_warmup] skipped because app returned to Stopped");
                return;
            }
            let context_cfg: cozmio_context::config::Config =
                serde_json::from_value(serde_json::to_value(&cfg).unwrap_or_default())
                    .unwrap_or_default();
            crate::recall::warmup::warmup_ollama(context_cfg).await;
        });
        Ok(ServiceStartOutcome::AsyncTask(handle))
    })
}

pub fn resource_probe_descriptor() -> ServiceDescriptor {
    ServiceDescriptor::new("resource_probe", false, move |_| {
        let handle = tauri::async_runtime::spawn(async move {
            crate::maintenance::resource_probe::log_gpu_snapshot("startup");
        });
        Ok(ServiceStartOutcome::AsyncTask(handle))
    })
}
