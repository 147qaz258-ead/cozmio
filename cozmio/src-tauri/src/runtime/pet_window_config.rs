//! In-memory desktop pet config snapshot.
//!
//! The pet window refreshes visible state frequently. It should not touch the
//! canonical config file on every state poll; config IO belongs to startup and
//! explicit user actions.

use crate::runtime::config::{CozmioConfig, DesktopPetConfig};
use std::sync::{Mutex, OnceLock};

static PET_CONFIG: OnceLock<Mutex<DesktopPetConfig>> = OnceLock::new();

fn store() -> &'static Mutex<DesktopPetConfig> {
    PET_CONFIG.get_or_init(|| Mutex::new(DesktopPetConfig::default()))
}

pub fn get() -> DesktopPetConfig {
    match store().lock() {
        Ok(guard) => guard.clone(),
        Err(poisoned) => {
            log::warn!("[desktop_pet] config cache lock poisoned, recovering");
            poisoned.into_inner().clone()
        }
    }
}

pub fn set(config: &DesktopPetConfig) {
    match store().lock() {
        Ok(mut guard) => {
            *guard = config.clone();
        }
        Err(poisoned) => {
            log::warn!("[desktop_pet] config cache lock poisoned during write, recovering");
            *poisoned.into_inner() = config.clone();
        }
    }
}

pub fn load() -> Result<DesktopPetConfig, String> {
    let config = crate::runtime::config::load_root_config()?.desktop_pet;
    set(&config);
    Ok(config)
}

pub fn save_and_cache(root: &CozmioConfig) -> Result<(), String> {
    crate::runtime::config::save_root_config(root)?;
    set(&root.desktop_pet);
    Ok(())
}
