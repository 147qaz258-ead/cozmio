#[cfg(unix)]
mod ipc_client;
mod server;
mod state;

use state::AppState;
use std::sync::Arc;

#[tokio::main]
async fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    log::info!("===========================================");
    log::info!("cozmio-box-display starting...");
    log::info!("===========================================");

    let state = Arc::new(AppState::new());

    // Spawn IPC client (connects to Worker's Unix socket) — Unix only
    #[cfg(unix)]
    {
        let ipc_state = state.clone();
        tokio::spawn(async move {
            ipc_client::run_ipc_loop(ipc_state).await;
        });
    }

    #[cfg(not(unix))]
    {
        log::warn!("IPC client not available on this platform (requires Unix socket support)");
    }

    // Start HTTP + WebSocket server
    let port: u16 = std::env::var("DISPLAY_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8080);

    server::start_server(port, state).await;
}
