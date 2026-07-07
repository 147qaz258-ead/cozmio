use super::*;
use cozmio_foreground::intervention::try_from_judgment;
use cozmio_judgment::feature_extractor::{
    extract_gate_features, ExtendedMechanicalSignals, FeatureExtractorInput,
};
use cozmio_judgment::rule_judge::{judge, RuleThresholds};
use cozmio_perception::bus::BusWriter;
use cozmio_perception::bus_schema::{
    BusGateFeaturesV1, BusRecord, BusRecordV1, InterventionKind, JudgmentV1, UserAction,
};
use cozmio_perception::evaluation_adapter::{EvaluationPerceptionAdapter, ExistingPerceptionInput};
use tauri::Emitter;

pub(crate) fn start_screen_capture_service(
    data_dir: PathBuf,
    app_handle: Option<tauri::AppHandle>,
) {
    let app_paths = crate::utils::paths::AppPaths::new(&data_dir);
    let sm_paths = &app_paths.perception.screen;
    if let Err(e) = sm_paths.ensure_dirs() {
        log::error!("Failed to create screen_memory directories: {}", e);
        return;
    }
    if let Err(e) = crate::perception::storage::schema::ensure_schema(&sm_paths.db_path) {
        log::error!("Failed to ensure screen_memory schema: {}", e);
        return;
    }

    crate::perception::storage::migrations::run_migrations(&sm_paths.db_path);

    let ocr_cfg = crate::runtime::config::load_effective_config()
        .map(|e| e.to_legacy_config())
        .unwrap_or_default();
    if !ocr_cfg.screenpipe_enabled {
        log::info!("[screen_capture] screen pipeline disabled by config");
        return;
    }

    log::info!("[screen_capture] waiting for Running state before capture init");
    while !crate::runtime::app_running::is_running() {
        std::thread::sleep(std::time::Duration::from_secs(1));
    }

    // RP-25: BusWriter for evaluation perception bus.
    let bus_session_id = format!("bus_{}", ulid::Ulid::new());
    let mut bus_writer = BusWriter::new(&data_dir);
    log::info!(
        "[screen_capture] bus writer initialized, session_id={}",
        bus_session_id
    );

    let (tx, rx) = crate::perception::storage::writer::create_writer_channel();

    let writer_db = sm_paths.db_path.clone();
    let _writer_handle = std::thread::Builder::new()
        .name("cozmio-service-screen-writer".to_string())
        .spawn(move || {
            match crate::perception::storage::writer::ScreenMemoryWriter::new(&writer_db, rx) {
                Ok(mut writer) => loop {
                    if let Err(e) = writer.flush_pending() {
                        log::warn!("ScreenMemoryWriter flush error: {}", e);
                    }
                    std::thread::sleep(std::time::Duration::from_secs(1));
                },
                Err(e) => log::error!("ScreenMemoryWriter init failed: {}", e),
            }
        });

    let perception_ocr_cfg: Option<cozmio_perception::config::OcrConfig> =
        serde_json::from_value(serde_json::to_value(&ocr_cfg.ocr).unwrap_or_default()).ok();

    let mut supervisor = crate::perception::capture::supervisor::CaptureSupervisor::new_with_config(
        sm_paths.videos_dir.clone(),
        tx,
        data_dir.clone(),
        sm_paths.db_path.clone(),
        perception_ocr_cfg.as_ref(),
    );
    let mut started = false;

    loop {
        if !crate::runtime::app_running::is_running() {
            if started {
                supervisor.flush_on_shutdown();
                started = false;
                log::info!("[screen_capture] paused because app is Stopped");
            }
            std::thread::sleep(std::time::Duration::from_secs(1));
            continue;
        }

        if !started {
            supervisor.start();
            started = true;
            let health = supervisor.health();
            log::info!(
                "Screen memory capture started (mode={} ocr_runner={})",
                health.capture_mode,
                health.ocr_runner_status
            );
        }

        let frame_opt = supervisor.tick();

        // RP-25: Write a BusRecord for every tick that produced a frame.
        // RP-27: Wire RuleJudge after BusRecord creation.
        if frame_opt.is_some() {
            let snapshot =
                EvaluationPerceptionAdapter::from_existing_snapshot(ExistingPerceptionInput {
                    // v1 minimum wiring: uia_summary and text_delta_bytes
                    // are not yet available in the capture loop.
                    // These will be populated when the UIA pipeline connects.
                    uia_summary: String::new(),
                    focused_window: String::new(),
                    switch_count_60s: 0,
                    text_delta_bytes: 0,
                });

            // RP-27: Extract gate features and run rule judgment.
            let gate_features = extract_gate_features(FeatureExtractorInput {
                snapshot: snapshot.clone(),
                extended: ExtendedMechanicalSignals::default(),
            });
            let judgment_result = judge(&gate_features, &RuleThresholds::default());
            let bus_gate_features: BusGateFeaturesV1 = gate_features.into();

            if matches!(judgment_result, JudgmentV1::Intervene) {
                log::info!(
                    "[screen_capture] RuleJudge fired Intervene (switch_count_60s={}, dwell={:.1}s)",
                    bus_gate_features.switch_count_60s,
                    bus_gate_features.dwell_seconds,
                );

                // RP-29: Emit foreground intervention to the Tauri frontend.
                if let Some(intervention) = try_from_judgment(&judgment_result, &bus_session_id) {
                    if let Some(app) = app_handle.as_ref() {
                        if let Err(e) = app
                            .emit::<cozmio_foreground::intervention::ForegroundIntervention>(
                                "evaluation://foreground_intervention",
                                intervention,
                            )
                        {
                            log::warn!(
                                "[screen_capture] failed to emit foreground_intervention event: {}",
                                e
                            );
                        }
                    }
                }
            }

            let record = BusRecordV1 {
                ts: chrono::Utc::now(),
                session_id: bus_session_id.clone(),
                perception_snapshot: snapshot,
                gate_features: Some(bus_gate_features),
                judgment: judgment_result,
                intervention_kind: InterventionKind::None,
                user_action: UserAction::Null,
                exec_result: None,
                cold_start_flag: !started,
                changelog_ref: None,
            };
            if let Err(e) = bus_writer.append(&BusRecord::V1(record)) {
                log::warn!("[screen_capture] bus writer append failed: {}", e);
            }
        }

        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}
