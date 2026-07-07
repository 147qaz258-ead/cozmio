use crate::config::InjectiveConfig;
use crate::error::InjectiveError;
use crate::sidecar;
use crate::signal_feeder;
use crate::types::InjectiveSpaceState;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

static ACTIVE_FLAG: AtomicBool = AtomicBool::new(false);
static FEEDER_HANDLE: Mutex<Option<std::thread::JoinHandle<()>>> = Mutex::new(None);
static STOP_FLAG: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);

pub async fn activate(config: &InjectiveConfig) -> Result<InjectiveSpaceState, InjectiveError> {
    if ACTIVE_FLAG.load(Ordering::SeqCst) {
        return Err(InjectiveError::AlreadyActivated);
    }

    config.ensure_runtime_dir()?;

    save_state(config, &InjectiveSpaceState::Activating)?;

    if !sidecar::has_identity(config) {
        log::info!("[injective] no identity found, starting registration...");
        match sidecar::run_registration(config).await {
            Ok(reg) => {
                log::info!("[injective] registered: {}", reg.scan_url);
            }
            Err(e) => {
                let err_state = InjectiveSpaceState::Error(format!("Registration: {}", e));
                save_state(config, &err_state)?;
                return Err(e);
            }
        }
    } else {
        let identity = sidecar::load_identity(config)?;
        log::info!("[injective] identity found: {}", identity.scan_url);
    }

    let world_dir = config.world_dir.clone();
    let lcd_url = config.lcd_url.clone();
    let symbols = config.symbols.clone();
    let interval = config.poll_interval_secs;
    let stop_flag = Arc::new(AtomicBool::new(false));

    let stop_clone = stop_flag.clone();
    let handle = std::thread::spawn(move || {
        signal_feeder::run_feeder(world_dir, lcd_url, symbols, interval, stop_clone);
    });

    {
        let mut feeder = FEEDER_HANDLE.lock().unwrap();
        *feeder = Some(handle);
    }
    {
        let mut stop = STOP_FLAG.lock().unwrap();
        *stop = Some(stop_flag);
    }

    ACTIVE_FLAG.store(true, Ordering::SeqCst);
    let state = InjectiveSpaceState::Active;
    save_state(config, &state)?;

    Ok(state)
}

pub fn deactivate(config: &InjectiveConfig) -> Result<(), InjectiveError> {
    if !ACTIVE_FLAG.load(Ordering::SeqCst) {
        return Err(InjectiveError::NotActivated);
    }

    ACTIVE_FLAG.store(false, Ordering::SeqCst);

    {
        let stop = STOP_FLAG.lock().unwrap();
        if let Some(flag) = stop.as_ref() {
            flag.store(true, Ordering::SeqCst);
        }
    }

    {
        let mut feeder = FEEDER_HANDLE.lock().unwrap();
        if let Some(handle) = feeder.take() {
            let _ = handle.join();
        }
    }

    save_state(config, &InjectiveSpaceState::Inactive)?;
    log::info!("[injective] deactivated, identity preserved");
    Ok(())
}

pub fn get_state(config: &InjectiveConfig) -> InjectiveSpaceState {
    let path = config.state_path();
    if !path.exists() {
        return InjectiveSpaceState::Inactive;
    }
    match std::fs::read_to_string(&path) {
        Ok(data) => serde_json::from_str(&data).unwrap_or(InjectiveSpaceState::Inactive),
        Err(_) => InjectiveSpaceState::Inactive,
    }
}

fn save_state(config: &InjectiveConfig, state: &InjectiveSpaceState) -> Result<(), InjectiveError> {
    config.ensure_runtime_dir()?;
    let json = serde_json::to_string(state)?;
    std::fs::write(config.state_path(), json)?;
    Ok(())
}
