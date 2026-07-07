use crate::types::MarketSnapshot;
use cozmio_world::daemon::write_signal;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub fn run_feeder(
    world_dir: std::path::PathBuf,
    lcd_url: String,
    symbols: Vec<String>,
    interval_secs: u64,
    stop_flag: Arc<AtomicBool>,
) {
    log::info!(
        "[injective_feeder] started, {} symbols, {}s interval",
        symbols.len(),
        interval_secs
    );

    while !stop_flag.load(Ordering::SeqCst) {
        for symbol in &symbols {
            match fetch_market_snapshot(&lcd_url, symbol) {
                Ok(snapshot) => {
                    inject_signal(&world_dir, &snapshot);
                }
                Err(e) => {
                    log::warn!("[injective_feeder] failed to fetch {}: {}", symbol, e);
                }
            }
        }

        for _ in 0..interval_secs {
            if stop_flag.load(Ordering::SeqCst) {
                break;
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    }

    log::info!("[injective_feeder] stopped");
}

fn fetch_market_snapshot(
    lcd_url: &str,
    symbol: &str,
) -> Result<MarketSnapshot, crate::error::InjectiveError> {
    let runtime = tokio::runtime::Runtime::new()?;
    let url = format!(
        "{}/injective/exchange/v1beta1/spot?base_symbol={}",
        lcd_url, symbol
    );

    let response =
        runtime.block_on(async { reqwest::get(&url).await?.json::<serde_json::Value>().await })?;

    let price = response
        .get("price")
        .and_then(|v| v.as_str())
        .unwrap_or("0")
        .to_string();

    let change_24h = response
        .get("change_24h")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let volume = response
        .get("volume_24h")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    Ok(MarketSnapshot {
        symbol: symbol.to_string(),
        price,
        change_24h,
        volume,
        timestamp: chrono::Utc::now().to_rfc3339(),
    })
}

fn inject_signal(world_dir: &std::path::Path, snapshot: &MarketSnapshot) {
    write_signal(
        world_dir,
        &snapshot.to_signal_text(),
        "injective_market_data",
        &snapshot.symbol,
        "tick",
        "injective_api",
        &snapshot.to_window_title(),
        None,
    );
    log::debug!(
        "[injective_feeder] signal injected: {} ${}",
        snapshot.symbol,
        snapshot.price
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn test_signal_injection() {
        let tmp = tempfile::tempdir().unwrap();
        let world_dir = tmp.path().to_path_buf();

        let snapshot = MarketSnapshot {
            symbol: "INJ/USDT PERP".to_string(),
            price: "28.3".to_string(),
            change_24h: Some("-2.1".to_string()),
            volume: Some("1.5M".to_string()),
            timestamp: chrono::Utc::now().to_rfc3339(),
        };

        inject_signal(&world_dir, &snapshot);

        let queue_path = world_dir.join("signal_queue.jsonl");
        assert!(queue_path.exists());

        let mut content = String::new();
        std::fs::File::open(&queue_path)
            .unwrap()
            .read_to_string(&mut content)
            .unwrap();

        assert!(content.contains("injective_market_data"));
        assert!(content.contains("INJ/USDT PERP"));
    }
}
