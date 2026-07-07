use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum InjectiveSpaceState {
    Inactive,
    Activating,
    Active,
    Error(String),
}

impl Default for InjectiveSpaceState {
    fn default() -> Self {
        Self::Inactive
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentRegistration {
    pub agent_id: String,
    pub identity_tuple: serde_json::Value,
    pub card_uri: String,
    pub scan_url: String,
    pub address: String,
    pub inj_address: String,
    pub registered_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketSnapshot {
    pub symbol: String,
    pub price: String,
    pub change_24h: Option<String>,
    pub volume: Option<String>,
    pub timestamp: String,
}

impl MarketSnapshot {
    pub fn to_signal_text(&self) -> String {
        let change = self.change_24h.as_deref().unwrap_or("n/a");
        let vol = self.volume.as_deref().unwrap_or("n/a");
        format!(
            "{} ${} change_{}% volume_{}",
            self.symbol, self.price, change, vol
        )
    }

    pub fn to_window_title(&self) -> String {
        let change = self.change_24h.as_deref().unwrap_or("n/a");
        format!(
            "{} | price {} | 24h change {}%",
            self.symbol, self.price, change
        )
    }

    pub fn to_description(&self) -> String {
        format!("Injective market data for {}", self.symbol)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeeLedgerEntry {
    pub timestamp: String,
    pub source: String,
    pub amount: String,
    pub denom: String,
    pub tx_hash: String,
}
