use crate::config::InjectiveConfig;
use crate::error::InjectiveError;
use crate::types::FeeLedgerEntry;
use std::io::Write;

pub fn append_entry(
    config: &InjectiveConfig,
    entry: &FeeLedgerEntry,
) -> Result<(), InjectiveError> {
    config.ensure_runtime_dir()?;
    let path = config.fee_ledger_path();
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)?;
    let line = serde_json::to_string(entry)?;
    writeln!(file, "{}", line)?;
    Ok(())
}

pub fn read_recent(
    config: &InjectiveConfig,
    days: u32,
) -> Result<Vec<FeeLedgerEntry>, InjectiveError> {
    let path = config.fee_ledger_path();
    if !path.exists() {
        return Ok(vec![]);
    }

    let content = std::fs::read_to_string(&path)?;
    let cutoff = chrono::Utc::now() - chrono::Duration::days(days as i64);
    let mut entries = vec![];

    for line in content.lines() {
        if line.trim().is_empty() {
            continue;
        }
        match serde_json::from_str::<FeeLedgerEntry>(line) {
            Ok(entry) => {
                if let Ok(ts) = chrono::DateTime::parse_from_rfc3339(&entry.timestamp) {
                    if ts.with_timezone(&chrono::Utc) > cutoff {
                        entries.push(entry);
                    }
                }
            }
            Err(_) => continue,
        }
    }

    Ok(entries)
}

pub async fn check_fee_received(
    config: &InjectiveConfig,
    address: &str,
) -> Result<bool, InjectiveError> {
    let url = format!(
        "{}/cosmos/bank/v1beta1/balances/{}",
        config.lcd_url, address
    );

    let response = reqwest::get(&url).await?;
    let json: serde_json::Value = response.json().await?;

    if let Some(balances) = json.get("balances").and_then(|v| v.as_array()) {
        for balance in balances {
            let denom = balance.get("denom").and_then(|v| v.as_str()).unwrap_or("");
            if denom == "inj" {
                let amount = balance
                    .get("amount")
                    .and_then(|v| v.as_str())
                    .unwrap_or("0");
                if amount != "0" {
                    return Ok(true);
                }
            }
        }
    }

    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_append_and_read() {
        let tmp = tempdir().unwrap();
        let config = InjectiveConfig {
            runtime_dir: tmp.path().to_path_buf(),
            ..Default::default()
        };

        let entry = FeeLedgerEntry {
            timestamp: chrono::Utc::now().to_rfc3339(),
            source: "builder_code".to_string(),
            amount: "0.001".to_string(),
            denom: "INJ".to_string(),
            tx_hash: "0xABC".to_string(),
        };

        append_entry(&config, &entry).unwrap();
        let entries = read_recent(&config, 7).unwrap();

        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].amount, "0.001");
        assert_eq!(entries[0].source, "builder_code");
    }
}
