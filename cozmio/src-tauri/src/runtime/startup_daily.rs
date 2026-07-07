use super::*;
pub fn daily_summary_descriptor(data_dir: &Path) -> ServiceDescriptor {
    let data_dir = data_dir.to_path_buf();
    ServiceDescriptor::new("daily_summary", false, move |_| {
        let handle = tauri::async_runtime::spawn(async move {
            start_daily_summary_service(&data_dir).await;
        });
        Ok(ServiceStartOutcome::AsyncTask(handle))
    })
}

/// RP-7-1: Retention service — runs 12 cleanup rules every 6 hours.
/// Writes audit report to output/audit/retention_report.json.
pub fn retention_descriptor(data_dir: &Path) -> ServiceDescriptor {
    let data_dir = data_dir.to_path_buf();
    ServiceDescriptor::detached("retention", false, move |_| {
        crate::maintenance::retention::spawn_retention_loop(data_dir);
        Ok(())
    })
}

/// RP-7-3: Performance monitor — checks size budgets every hour.
/// Writes warnings to errors/system/perf_budget_exceeded.jsonl.
pub fn perf_monitor_descriptor(data_dir: &Path) -> ServiceDescriptor {
    let data_dir = data_dir.to_path_buf();
    ServiceDescriptor::detached("perf_monitor", false, move |_| {
        crate::maintenance::perf_monitor::spawn_perf_monitor_loop(data_dir);
        Ok(())
    })
}

pub(crate) async fn start_daily_summary_service(data_dir: &Path) {
    crate::runtime::app_running::wait_until_running().await;

    let app_paths = crate::utils::paths::AppPaths::new(data_dir);
    let db_path = &app_paths.perception.screen.db_path;

    // Wait for screen_memory.db to exist (up to 5 minutes).
    let mut waited_secs: u64 = 0;
    while !db_path.exists() {
        if waited_secs >= 300 {
            log::warn!("[daily_summary] screen_memory.db not found after 5min, giving up");
            return;
        }
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        waited_secs += 5;
    }

    // Startup catch-up: generate today's summary if not already present.
    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
    if let Ok(screen_conn) = rusqlite::Connection::open(db_path) {
        if !crate::context::daily_summary::daily_summary_exists(&screen_conn, &today) {
            let memory_db = crate::memory::memory_entries_store::open_entries_db(data_dir).ok();
            match crate::context::daily_summary::generate_daily_summary_with_retry(
                &screen_conn,
                memory_db.as_ref(),
                &today,
                data_dir,
            ) {
                Ok(result) => {
                    log::info!(
                        "[daily_summary] startup catch-up: generated summary for {} (activities={}, memories={})",
                        today,
                        result.activity_count,
                        result.memory_entry_count,
                    );
                }
                Err(e) => {
                    log::info!(
                        "[daily_summary] startup catch-up: no summary for {} ({})",
                        today,
                        e
                    );
                }
            }
        }
    }

    // Schedule daily generation at 23:59 UTC.
    loop {
        let now = chrono::Utc::now();
        let today_23_59 = now
            .date_naive()
            .and_time(chrono::NaiveTime::from_hms_opt(23, 59, 0).expect("23:59:00 is valid"))
            .and_utc();
        let sleep_until = if now < today_23_59 {
            today_23_59 - now
        } else {
            // Already past 23:59 today; wait until tomorrow's 23:59.
            let tomorrow_23_59 = (now + chrono::Duration::days(1))
                .date_naive()
                .and_time(chrono::NaiveTime::from_hms_opt(23, 59, 0).expect("23:59:00 is valid"))
                .and_utc();
            tomorrow_23_59 - now
        };

        tokio::time::sleep(
            sleep_until
                .to_std()
                .unwrap_or_else(|_| std::time::Duration::from_secs(60)),
        )
        .await;
        if !crate::runtime::app_running::is_running() {
            continue;
        }

        // Generate summary for the date that just ended (today's date at 23:59).
        let summary_date = chrono::Utc::now().format("%Y-%m-%d").to_string();

        if let Ok(screen_conn) = rusqlite::Connection::open(db_path) {
            let memory_db = crate::memory::memory_entries_store::open_entries_db(data_dir).ok();
            match crate::context::daily_summary::generate_daily_summary_with_retry(
                &screen_conn,
                memory_db.as_ref(),
                &summary_date,
                data_dir,
            ) {
                Ok(result) => {
                    log::info!(
                        "[daily_summary] scheduled: generated summary for {} (activities={}, memories={})",
                        summary_date,
                        result.activity_count,
                        result.memory_entry_count,
                    );
                }
                Err(e) => {
                    log::warn!(
                        "[daily_summary] scheduled: failed for {}: {}",
                        summary_date,
                        e
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_all_exposes_expected_service_names() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let descriptors = register_all(tmp.path());
        let names: Vec<_> = descriptors
            .iter()
            .map(|descriptor| descriptor.name.as_str())
            .collect();

        assert_eq!(
            names,
            vec![
                "query",
                "screen_capture",
                "screen_retention",
                "fact_stream_sampler",
                "fact_stream_compressor",
                "world_projector",
                "world_daemon",
                "world_signal_feeder",
                "memory_runtime",
                "curator_trigger",
                "ollama_warmup",
                "resource_probe",
                "daily_summary",
                "retention",
                "perf_monitor",
            ]
        );
    }

    #[test]
    fn register_all_does_not_register_skill_evolution_by_default() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let descriptors = register_all(tmp.path());

        assert!(
            descriptors
                .iter()
                .all(|descriptor| !descriptor.name.contains("skill_evolution")),
            "skill evolution must stay sidecar-only until the mainline gate passes"
        );
    }

    #[test]
    fn register_all_marks_core_services_critical() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let descriptors = register_all(tmp.path());

        let critical: Vec<_> = descriptors
            .iter()
            .filter(|descriptor| descriptor.critical)
            .map(|descriptor| descriptor.name.as_str())
            .collect();

        assert_eq!(
            critical,
            vec![
                "query",
                "screen_capture",
                "fact_stream_sampler",
                "world_projector",
                "memory_runtime",
            ]
        );
    }
}
