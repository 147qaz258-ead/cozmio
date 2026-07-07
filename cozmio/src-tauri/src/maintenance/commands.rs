use crate::commands::AppState;
use tauri::{Emitter, Manager, State};
/// Get the current update state
#[tauri::command]
pub fn get_update_state(
    state: State<AppState>,
) -> Result<crate::maintenance::updater::UpdateState, String> {
    Ok(state.update_state.read().unwrap().clone())
}

/// Get the application version baked into the binary.
#[tauri::command]
pub fn get_app_version() -> Result<String, String> {
    Ok(env!("CARGO_PKG_VERSION").to_string())
}

/// Trigger update check manually
#[tauri::command]
pub async fn check_for_updates(app_handle: tauri::AppHandle) -> Result<bool, String> {
    use crate::maintenance::updater::{save_update_state, UpdateChecker};

    let current_version = env!("CARGO_PKG_VERSION").to_string();
    let checker = UpdateChecker::new(current_version.clone());
    let response = checker.check().await?;

    if response.needs_update {
        log::info!("Update available: {}", response.latest_version);
        let download_url = response.download_url.clone();
        let signature = response.signature.clone();
        let latest_version = response.latest_version.clone();
        let app = app_handle.clone();
        let version_for_install = current_version.clone();

        tauri::async_runtime::spawn(async move {
            match checker.download(&download_url, &signature).await {
                Ok(msi_path) => {
                    // Run MSI install in a blocking task since it uses blocking I/O
                    let msi_path_owned = msi_path.clone();
                    let install_result = tokio::task::spawn_blocking(move || {
                        let checker = UpdateChecker::new(version_for_install.clone());
                        checker.install(&msi_path_owned)
                    })
                    .await;

                    match install_result {
                        Ok(Ok(_)) => {
                            log::info!("Update installed, state set to Pending");
                            let state = app.state::<AppState>();
                            let update_state = crate::maintenance::updater::UpdateState::Pending {
                                version: latest_version.clone(),
                                installed_at: chrono::Utc::now(),
                            };
                            *state.update_state.write().unwrap() = update_state.clone();
                            let _ = save_update_state(&update_state);
                            let _ = app.emit("update-ready", &latest_version);
                        }
                        Ok(Err(e)) => log::error!("Update install failed: {}", e),
                        Err(e) => log::error!("Update install task failed: {}", e),
                    }
                }
                Err(e) => log::error!("Update download failed: {}", e),
            }
        });
        Ok(true)
    } else {
        Ok(false)
    }
}

/// Restart the application
#[tauri::command]
pub fn restart_application() -> Result<(), String> {
    log::info!("Restarting application...");
    std::process::Command::new("shutdown")
        .args(&["/r", "/t", "5", "/c", "Cozmio 更新重启"])
        .spawn()
        .map_err(|e| format!("Failed to spawn shutdown: {}", e))?;
    Ok(())
}

/// Dismiss update reminder (user clicked "later")
#[tauri::command]
pub fn dismiss_update_reminder(state: State<AppState>) -> Result<(), String> {
    let mut update_state = state.update_state.write().unwrap();
    *update_state = crate::maintenance::updater::UpdateState::None;
    crate::maintenance::updater::save_update_state(
        &crate::maintenance::updater::UpdateState::None,
    )?;
    log::info!("User dismissed update reminder");
    Ok(())
}
