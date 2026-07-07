use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InjectiveConfig {
    pub network: String,
    pub chain_id: String,
    pub lcd_url: String,
    pub rpc_url: String,
    pub private_key: Option<String>,
    pub pinata_jwt: Option<String>,
    pub register_script_path: Option<PathBuf>,
    pub runtime_dir: PathBuf,
    pub world_dir: PathBuf,
    pub poll_interval_secs: u64,
    pub symbols: Vec<String>,
}

impl Default for InjectiveConfig {
    fn default() -> Self {
        Self {
            network: "testnet".to_string(),
            chain_id: "1439".to_string(),
            lcd_url: "https://sentry.lcd.injective.network".to_string(),
            rpc_url: "https://sentry-rpc.injective.network".to_string(),
            private_key: None,
            pinata_jwt: None,
            register_script_path: None,
            runtime_dir: PathBuf::from("runtime/injective"),
            world_dir: PathBuf::from("runtime/world"),
            poll_interval_secs: 30,
            symbols: vec![
                "INJ/USDT PERP".to_string(),
                "BTC/USDT PERP".to_string(),
                "ETH/USDT PERP".to_string(),
            ],
        }
    }
}

impl InjectiveConfig {
    pub fn identity_path(&self) -> PathBuf {
        self.runtime_dir.join("identity.json")
    }

    pub fn fee_ledger_path(&self) -> PathBuf {
        self.runtime_dir.join("fee_ledger.jsonl")
    }

    pub fn state_path(&self) -> PathBuf {
        self.runtime_dir.join("state.json")
    }

    pub fn ensure_runtime_dir(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.runtime_dir)?;
        Ok(())
    }
}
