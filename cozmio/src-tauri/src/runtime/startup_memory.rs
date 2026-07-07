use super::*;
pub(crate) fn memory_runtime_descriptor_inner(
    app_handle: Option<tauri::AppHandle>,
    data_dir: &Path,
) -> ServiceDescriptor {
    let data_dir = data_dir.to_path_buf();
    ServiceDescriptor::new("memory_runtime", true, move |_| {
        let handle = tauri::async_runtime::spawn(async move {
            log::info!("[memory_runtime] waiting for Running state before bootstrap");
            crate::runtime::app_running::wait_until_running().await;

            let bootstrap_data_dir = data_dir.clone();
            let bootstrap_result =
                tokio::task::spawn_blocking(move || crate::memory::bootstrap(&bootstrap_data_dir))
                    .await;

            match bootstrap_result {
                Ok(Ok(())) => log::info!("[memory_runtime] bootstrap task complete"),
                Ok(Err(e)) => log::warn!("[memory_runtime] bootstrap failed: {}", e),
                Err(e) => log::warn!("[memory_runtime] bootstrap task join failed: {}", e),
            }

            if let Some(app_handle) = app_handle {
                crate::memory::scheduler::start_world_digestion_runtime(app_handle, data_dir);
                log::info!("[memory_runtime] world digestion runtime started");

                // RP-6: start the idle memory extraction scheduler.
                crate::recall::warmup::start_extraction_scheduler();
                log::info!("[memory_runtime] extraction scheduler started");
            } else {
                log::warn!(
                    "[memory_runtime] world digestion runtime not started: missing AppHandle"
                );
            }
        });
        Ok(ServiceStartOutcome::AsyncTask(handle))
    })
}
