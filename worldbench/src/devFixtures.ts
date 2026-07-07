import type {
  ActivityTrace,
  AppData,
  BakeoffData,
  CrashRecord,
  Diagnostics,
  FieldSnapshot,
  PredictiveRound1Data,
  RawActivity,
  Round2Data,
  ThinkerRun,
  WorldbenchManifest
} from "./types";

const CELL_COUNT = 10000;
const GRID_SIZE = 100;

function waveValue(index: number, tick: number, scale: number): number {
  const x = index % GRID_SIZE;
  const y = Math.floor(index / GRID_SIZE);
  const cx = 48 + Math.sin(tick / 19) * 14;
  const cy = 52 + Math.cos(tick / 23) * 11;
  const dx = x - cx;
  const dy = y - cy;
  const ring = Math.sin(Math.sqrt(dx * dx + dy * dy) * 0.42 - tick * 0.13);
  const ridge = Math.sin(x * 0.17) * Math.cos(y * 0.11);
  return Math.max(0, (ring * 0.55 + ridge * 0.45 + 1) * scale);
}

export const devManifest: WorldbenchManifest = {
  run_id: "missing-server-development-fallback-run",
  artifact_root: "missing-server/development fallback",
  created_at: "2026-06-13T00:00:00+08:00",
  field_cells: CELL_COUNT,
  tick_count: 180,
  renderer_config_ref: "worldbench/src/devFixtures.ts",
  raw_activity_log_ref: "missing-server/development fallback fixture",
  field_snapshot_index: {
    "42": "missing-server/development fallback field snapshot"
  },
  terrain_snapshot_index: {
    "42": "missing-server/development fallback terrain snapshot"
  },
  missing_files: [
    "server API not reachable; fixture is only a development fallback",
    "live replay manifest unavailable from /api/manifest"
  ]
};

export const devRawActivities: RawActivity[] = [
  {
    activity_id: "raw-0001",
    source_ref: "verification/raw_text_export.jsonl:1",
    timestamp: "2026-06-13T08:08:01+08:00",
    source_type: "ocr_text",
    raw_payload: "blank OCR frame preserved as raw evidence",
    arrival_order: 1,
    injection_status: "injected",
    encoder_status: "present",
    disturbance_id: "dist-0001",
    backlog_position: 0
  },
  {
    activity_id: "raw-0002",
    source_ref: "verification/raw_text_export.jsonl:2",
    timestamp: "2026-06-13T08:08:03+08:00",
    source_type: "window_event",
    raw_payload: "window title and process event",
    arrival_order: 2,
    injection_status: "injected",
    encoder_status: "present",
    disturbance_id: "dist-0002",
    backlog_position: 1
  },
  {
    activity_id: "raw-0003",
    source_ref: "verification/raw_text_export.jsonl:3",
    timestamp: "2026-06-13T08:08:04+08:00",
    source_type: "mouse_event",
    raw_payload: "rapid repeated click evidence",
    arrival_order: 3,
    injection_status: "injected",
    encoder_status: "present",
    disturbance_id: "dist-0003",
    backlog_position: 2,
    error_marker: "prediction_error_hotspot"
  }
];

export const devFieldSnapshot: FieldSnapshot = {
  tick: 42,
  cells: CELL_COUNT,
  energy: Array.from({ length: CELL_COUNT }, (_, i) => waveValue(i, 42, 5.2)),
  activation: Array.from({ length: CELL_COUNT }, (_, i) => waveValue(i, 36, 0.9)),
  prediction_error: Array.from({ length: CELL_COUNT }, (_, i) => {
    const x = i % GRID_SIZE;
    const y = Math.floor(i / GRID_SIZE);
    const hotspot = Math.hypot(x - 72, y - 34) < 7 ? 7.5 : 0;
    return hotspot + waveValue(i, 11, 1.4);
  }),
  stability: Array.from({ length: CELL_COUNT }, (_, i) => 0.25 + waveValue(i, 21, 0.52)),
  context_persistence: Array.from({ length: CELL_COUNT }, (_, i) => 0.2 + waveValue(i, 5, 0.35)),
  drift: Array.from({ length: CELL_COUNT }, (_, i) => waveValue(i, 71, 1.1)),
  propagation: Array.from({ length: CELL_COUNT }, (_, i) => waveValue(i, 49, 1.0)),
  attractor_candidate_cells: [],
  crash_marker_cells: [3372, 3373, 3472, 3473],
  last_disturbance_refs: ["dist-0001", "dist-0002", "dist-0003"]
};

export const devTrace: ActivityTrace = {
  activity_id: "raw-0001",
  raw_activity: {
    title: "Raw External Activity",
    status: "present",
    artifact_ref: "verification/raw_text_export.jsonl:1",
    body: devRawActivities[0]
  },
  activity_signal: {
    title: "ActivitySignal",
    status: "present",
    artifact_ref: "activity_signal_log.jsonl:1",
    body: {
      signal_id: "signal-0001",
      source_ref: "verification/raw_text_export.jsonl:1",
      raw_text_or_event_payload: "blank OCR frame preserved as raw evidence",
      provenance: "missing-server/development fallback"
    }
  },
  encoder_result: {
    title: "EncoderProvider result",
    status: "present",
    artifact_ref: "encoder_result_log.jsonl:1",
    body: {
      signal_id: "signal-0001",
      provider: "fixture-lexical-vector",
      raw_dim: 384,
      status: "present",
      encoded_vector_ref: "vectors/signal-0001.json"
    }
  },
  projection_fusion_trace: {
    title: "Projection/Fusion trace",
    status: "present",
    artifact_ref: "projection_fusion_trace.jsonl:1",
    body: {
      projection_trace_ref: "projection/signal-0001.json",
      fusion_trace_ref: "fusion/signal-0001.json"
    }
  },
  disturbance_vector: {
    title: "DisturbanceVector[D=128]",
    status: "present",
    artifact_ref: "disturbance_trace.jsonl:1",
    body: {
      disturbance_id: "dist-0001",
      signal_id: "signal-0001",
      dimension: 128,
      vector_ref: "disturbances/dist-0001.vec.json"
    }
  },
  world_inject: {
    title: "world.inject(z_t)",
    status: "present",
    artifact_ref: "disturbance_trace.jsonl:1",
    body: {
      tick: 42,
      accepted: true,
      injection_latency_ms: 11
    }
  },
  field_delta: {
    title: "FieldState delta",
    status: "present",
    artifact_ref: "field_snapshot_42.json",
    body: {
      affected_cells: [3372, 3373, 3472, 3473, 3572],
      energy_delta_max: 2.18,
      activation_delta_max: 0.42
    }
  },
  propagation_trace: {
    title: "Propagation trace",
    status: "present",
    artifact_ref: "propagation_trace.jsonl:1",
    body: {
      disturbance_id: "dist-0001",
      radius: 12,
      supporting_ticks: [40, 41, 42]
    }
  },
  terrain_snapshot: {
    title: "TerrainSnapshot/Packet",
    status: "present",
    artifact_ref: "terrain_snapshot_42.json",
    body: {
      tick: 42,
      prediction_error_hotspots: [{ cell_id: 3473, value: 8.64 }],
      activity_attractor_candidates: [],
      pressure_readout: {
        prediction_error_energy: 8.64,
        context_drift: 1.22
      }
    }
  },
  thinker_impact: {
    title: "Thinker impact",
    status: "present",
    artifact_ref: "model_hypothesis_disturbance_trace.jsonl:1",
    body: {
      condition_a_output_ref: "thinker_output_log.jsonl:A",
      condition_b_output_ref: "thinker_output_log.jsonl:B",
      hypothesis_disturbance_id: "hyp-dist-0001",
      field_delta_ref: "field_snapshot_43.json"
    }
  }
};

export const devCrash: CrashRecord = {
  failure_id: "crash-fixture-0001",
  run_id: devManifest.run_id,
  tick: 44,
  affected_artifact_refs: [
    "crash_artifacts/missing-server-development-fallback-run/result.json",
    "field_snapshot_44.json"
  ],
  last_10_disturbances: ["dist-0001", "dist-0002", "dist-0003"],
  last_100_tick_snapshot_refs: Array.from({ length: 100 }, (_, i) => `field_snapshot_${i}.json`),
  restart_count: 1,
  recovery_marker_id: "recovery-fixture-0001",
  replay_entry: "jump-to-crash-44"
};

export const devThinkerRuns: ThinkerRun[] = [
  {
    run_id: "thinker-fixture-0001",
    terrain_snapshot_ref: "terrain_snapshot_42.json",
    condition_a_prompt: "Raw events only: list observed external activity records with refs.",
    condition_a_output: "The events show several records; I cannot claim a stable field structure from the event list alone.",
    condition_b_prompt:
      "Terrain packet: read pressure, attractor candidates, prediction error hotspots, propagation trace, evidence refs, crash markers.",
    condition_b_output:
      "The terrain has prediction error hotspots and no attractor candidate; hypothesis disturbance should test whether repeated raw blanks change local drift.",
    hypothesis_disturbance_id: "hyp-dist-0001",
    write_back_field_delta: {
      affected_cells: [3473, 3474, 3573],
      energy_delta_max: 0.77
    },
    conclusion: "partial; no attractor and model condition differs in raw text",
    provenance: "missing-server/development fallback"
  }
];

export const devDiagnostics: Diagnostics = {
  attractor_candidates: [
    {
      candidate_id: "none-detected",
      trajectory_variance: "not declining",
      convergence_window: "ticks 0-42",
      supporting_ticks: [12, 24, 36, 42],
      failure_reason: "no trajectory convergence candidate in available artifact"
    }
  ],
  prediction_error_hotspots: [
    {
      cell_id: 3473,
      tick: 42,
      value: 8.64,
      evidence_ref: "prediction_error_trace.jsonl:42"
    },
    {
      cell_id: 3373,
      tick: 42,
      value: 7.95,
      evidence_ref: "prediction_error_trace.jsonl:42"
    }
  ],
  propagation: [
    {
      disturbance_id: "dist-0001",
      affected_cells: [3372, 3373, 3472, 3473, 3572],
      radius: 12,
      tick_range: "40-42"
    }
  ]
};

export const devBakeoffData: BakeoffData = {
  sourceMode: "missing-server/development fallback",
  manifest: {
    status: "development_fallback",
    run_id: "missing-bakeoff-development-fallback-run",
    artifact_root: "missing-server/development fallback",
    source_mode: "missing-server/development fallback",
    created_at: "2026-06-13T00:00:00+08:00",
    candidate_count: 5,
    detail: "Development fallback fixture; no bakeoff artifact was loaded from the server.",
    missing_files: [
      "verification/worldbench/bakeoff/<run_id>/dataset_manifest.json",
      "verification/worldbench/bakeoff/<run_id>/results/leaderboard.json",
      "verification/worldbench/bakeoff/<run_id>/results/evaluation_trace.jsonl"
    ],
    artifact_completeness: [
      { label: "dataset manifest", ref: "dataset_manifest.json", status: "missing" },
      { label: "sealed splits", ref: "splits.json", status: "missing" },
      { label: "test candidate input", ref: "candidate_inputs/test.jsonl", status: "missing" },
      { label: "test gold state", ref: "gold/test_state_t1.jsonl", status: "missing" },
      { label: "leaderboard", ref: "results/leaderboard.json", status: "missing" },
      { label: "evaluation trace", ref: "results/evaluation_trace.jsonl", status: "missing" }
    ]
  },
  leaderboard: [
    {
      candidate_id: "persistence",
      display_name: "Persistence",
      status: "fixture",
      primary_error: 0.44,
      rollout_error: 0.58,
      artifact_completeness: "fallback fixture",
      runtime_cost: "0.2s",
      friction: "none"
    },
    {
      candidate_id: "markov",
      display_name: "Markov / Window",
      status: "fixture",
      primary_error: 0.38,
      rollout_error: 0.52,
      artifact_completeness: "fallback fixture",
      runtime_cost: "0.9s",
      friction: "bounded train split"
    },
    {
      candidate_id: "nearest",
      display_name: "Nearest Neighbor",
      status: "fixture",
      primary_error: 0.41,
      rollout_error: 0.49,
      artifact_completeness: "fallback fixture",
      runtime_cost: "1.4s",
      friction: "state sketch index"
    },
    {
      candidate_id: "candidate_a",
      display_name: "Candidate A: Cozmio Field Prototype",
      status: "fixture",
      primary_error: 0.47,
      rollout_error: 0.63,
      artifact_completeness: "fallback fixture",
      runtime_cost: "2.8s",
      friction: "field dynamics adapter"
    },
    {
      candidate_id: "torchrl_rssm",
      display_name: "TorchRL RSSM",
      status: "dependency unavailable fixture",
      primary_error: null,
      rollout_error: null,
      artifact_completeness: "candidate failure fixture",
      runtime_cost: "not run",
      friction: "optional dependency not loaded"
    }
  ],
  candidates: [],
  errorSpikes: [
    {
      transition_id: "fixture-sequence:tick-42",
      candidate_id: "candidate_a",
      display_name: "Candidate A: Cozmio Field Prototype",
      tick: 42,
      error: 0.72,
      source_ref: "development-fallback/raw_activity_log.jsonl:3",
      channel_errors: {
        energy: 0.31,
        activation: 0.22,
        prediction_error: 0.72
      },
      artifact_ref: "results/evaluation_trace.jsonl"
    }
  ],
  selectedPrediction: {
    status: "development_fallback",
    run_id: "missing-bakeoff-development-fallback-run",
    candidate_id: "candidate_a",
    display_name: "Candidate A: Cozmio Field Prototype",
    transition_id: "fixture-sequence:tick-42",
    raw_activity: devRawActivities[2],
    candidate_input: {
      observation_t: {
        raw_activity_ref: "development-fallback/raw_activity_log.jsonl:3",
        raw_text_or_event_payload: "rapid repeated click evidence"
      },
      state_t: {
        state_ref: "field_snapshot_41.json",
        cells: CELL_COUNT
      }
    },
    predicted_state: {
      state_ref: "candidate_predictions/candidate_a.jsonl:fixture",
      channels: ["energy", "activation", "prediction_error"],
      cells: CELL_COUNT
    },
    actual_state_t1: {
      state_ref: "gold/test_state_t1.jsonl:fixture",
      channels: ["energy", "activation", "prediction_error"],
      cells: CELL_COUNT
    },
    error_decomposition: {
      energy: 0.31,
      activation: 0.22,
      prediction_error: 0.72
    },
    source_refs: {
      raw: "development-fallback/raw_activity_log.jsonl:3",
      disturbance_trace: "development-fallback/disturbance_trace.jsonl:3"
    },
    candidate_diagnostics: {
      note: "Fixture detail only; server bakeoff artifact is missing."
    },
    missing_files: [
      "server /api/bakeoff/prediction did not provide a real artifact"
    ]
  }
};
devBakeoffData.candidates = devBakeoffData.leaderboard;

export const devPredictiveRound1Data: PredictiveRound1Data = {
  sourceMode: "missing-server/development fallback",
  manifest: {
    status: "development_fallback",
    run_id: "missing-round1-development-fallback-run",
    artifact_root: "missing-server/development fallback",
    source_mode: "missing-server/development fallback",
    created_at: "2026-06-13T00:00:00+08:00",
    candidate_count: 4,
    detail: "Development fallback fixture; no Predictive Round 1 artifact was loaded from the server.",
    missing_files: [
      "verification/worldbench/predictive_round1/latest/run_manifest.json",
      "verification/worldbench/predictive_round1/latest/transition_dataset.jsonl",
      "verification/worldbench/predictive_round1/latest/strata_scores.json"
    ],
    artifact_completeness: [
      { label: "run manifest", ref: "run_manifest.json", status: "missing" },
      { label: "source inventory", ref: "source_inventory.json", status: "missing" },
      { label: "coverage report", ref: "coverage_report.json", status: "missing" },
      { label: "transition dataset", ref: "transition_dataset.jsonl", status: "missing" },
      { label: "visual sidecars", ref: "visual_sidecars.jsonl", status: "missing" },
      { label: "strata scores", ref: "strata_scores.json", status: "missing" },
      { label: "learning curves", ref: "learning_curves.json", status: "missing" },
      { label: "Thinker lock", ref: "llm_thinker_gate.json", status: "missing" }
    ],
    candidates: [
      {
        candidate_id: "persistence",
        display_name: "Persistence",
        status: "fixture",
        one_step_error: 0.41,
        five_step_error: 0.59,
        changed_transition_error: 0.67,
        copy_rate: 0.96,
        learned_dynamics: false
      },
      {
        candidate_id: "current_field_dynamics",
        display_name: "Candidate A: Cozmio Field Prototype",
        status: "fixture",
        one_step_error: 0.48,
        five_step_error: 0.66,
        changed_transition_error: 0.74,
        copy_rate: 0.72,
        learned_dynamics: false
      },
      {
        candidate_id: "mlp_delta",
        display_name: "MLP Delta Transition",
        status: "fixture",
        one_step_error: 0.36,
        five_step_error: 0.53,
        changed_transition_error: 0.55,
        copy_rate: 0.43,
        learned_dynamics: true
      },
      {
        candidate_id: "online_gru",
        display_name: "Online GRU Transition",
        status: "fixture",
        one_step_error: 0.34,
        five_step_error: 0.49,
        changed_transition_error: 0.51,
        copy_rate: 0.38,
        learned_dynamics: true
      }
    ],
    strata_summary: [
      {
        stratum: "all",
        winner_candidate_id: "online_gru",
        sample_count: 240,
        one_step_error: 0.34,
        five_step_error: 0.49,
        improvement_vs_persistence: 0.17,
        copy_rate: 0.38
      },
      {
        stratum: "source/window changed",
        winner_candidate_id: "online_gru",
        sample_count: 42,
        one_step_error: 0.51,
        five_step_error: 0.68,
        improvement_vs_persistence: 0.24,
        copy_rate: 0.31
      },
      {
        stratum: "high visual delta",
        winner_candidate_id: "mlp_delta",
        sample_count: 28,
        one_step_error: 0.58,
        five_step_error: 0.71,
        improvement_vs_persistence: 0.12,
        copy_rate: 0.47
      }
    ],
    failure_findings: [
      {
        finding_id: "fixture-low-coverage",
        severity: "info",
        title: "Fixture is not a real Round 1 run",
        status: "development_fallback",
        detail: "The UI is rendering the expected artifact shapes before backend artifacts exist.",
        evidence_ref: "worldbench/src/devFixtures.ts"
      }
    ],
    thinker_gate: {
      locked: true,
      reason: "Development fixture keeps Thinker A/B locked until learned predictive signal is verified."
    }
  },
  runs: [
    {
      run_id: "missing-round1-development-fallback-run",
      artifact_root: "missing-server/development fallback",
      created_at: "2026-06-13T00:00:00+08:00",
      status: "development_fallback",
      missing_files: ["server /api/predictive-round1/runs did not return real artifacts"]
    }
  ],
  sourceCoverage: {
    status: "development_fallback",
    run_id: "missing-round1-development-fallback-run",
    artifact_root: "missing-server/development fallback",
    source_inventory: {
      screen_frames: 247633,
      ocr_lines: 1353567,
      window_events: 21494,
      segments: 4411,
      visual_files: 13834,
      mp4_files: 668,
      world_projection_rows: 1,
      freshness_failures: ["world/current.md stale in fixture"]
    },
    coverage_report: {
      smoke_only: true,
      winner_claim_allowed: false,
      required_source_classes: {
        frames: "fixture-present",
        ocr_lines: "fixture-present",
        window_events: "fixture-present",
        visual_refs: "fixture-present",
        segments: "fixture-present"
      }
    },
    projection_freshness: {
      world_current_ref: "world/current.md",
      freshness_status: "stale",
      source_range: "fixture bounded interval"
    },
    visual_sidecars: [
      {
        visual_ref: "visual/fixture-frame-0001.png",
        visual_hash: "sha256:fixture",
        visual_feature_ref: "visual/features/fixture-frame-0001.json",
        visual_feature_method: "downsampled_luma_grid",
        visual_evidence_present: true
      }
    ],
    visual_ref_count: 1,
    missing_files: ["server source coverage artifact unavailable; fixture only"]
  },
  scores: {
    status: "development_fallback",
    run_id: "missing-round1-development-fallback-run",
    strata_scores: {
      rows: [
        { stratum: "all", candidate_id: "online_gru", one_step_error: 0.34, sample_count: 240 },
        { stratum: "source/window changed", candidate_id: "online_gru", one_step_error: 0.51, sample_count: 42 }
      ]
    },
    winner_by_stratum: {
      all: "online_gru",
      "source/window changed": "online_gru",
      "high visual delta": "mlp_delta"
    },
    scores: {
      guarded_combined_score: 0.44,
      smoke_only: true,
      winner_claim_allowed: false
    },
    candidates: [],
    learning_curves: {
      online_gru: [
        { update_step: 1, samples_seen: 20, validation_error: 0.68, persistence_adjusted_validation_error: 0.02 },
        { update_step: 2, samples_seen: 80, validation_error: 0.58, persistence_adjusted_validation_error: 0.09 },
        { update_step: 3, samples_seen: 160, validation_error: 0.49, persistence_adjusted_validation_error: 0.16 }
      ]
    },
    failure_findings: [],
    error_spikes: [
      {
        transition_id: "fixture-transition-0042",
        candidate_id: "online_gru",
        display_name: "Online GRU Transition",
        timestamp_ms: 1781061237729,
        error: 0.82,
        stratum: "source/window changed",
        visual_ref: "visual/fixture-frame-0001.png",
        artifact_ref: "results/evaluation_trace.jsonl"
      },
      {
        transition_id: "fixture-transition-0031",
        candidate_id: "current_field_dynamics",
        display_name: "Candidate A: Cozmio Field Prototype",
        timestamp_ms: 1781061236500,
        error: 0.77,
        stratum: "high visual delta",
        visual_ref: "visual/fixture-frame-0001.png",
        artifact_ref: "results/evaluation_trace.jsonl"
      }
    ],
    missing_files: ["server strata artifacts unavailable; fixture only"]
  },
  selectedTransition: {
    status: "development_fallback",
    run_id: "missing-round1-development-fallback-run",
    transition_id: "fixture-transition-0042",
    candidate_id: "online_gru",
    display_name: "Online GRU Transition",
    candidate_input: {
      candidate_input_schema_version: "cozmio_predictive_round1_candidate_input_v2",
      observation_t: {
        frame_ref: {
          frame_id: "frame-0042",
          timestamp_ms: 1781061237729,
          visual_ref: "visual/fixture-frame-0001.png"
        },
        window_ref: {
          window_event_id: "window-0042",
          previous_window_event_id: "window-0041",
          process_name: "Codex.exe"
        },
        ocr_ref: {
          line_count: 12,
          char_count: 340,
          text_preview_ref: { artifact_ref: "ocr_preview/fixture-transition-0042.txt" }
        }
      },
      state_t: {
        projection: "mechanical_observation_state_v1",
        values: { text_length: 340, visual_delta: 0.62, timestamp_gap_ms: 1330 }
      },
      mechanical_strata: {
        window_or_source_switch: true,
        visual_descriptor_change: "high",
        long_gap_after_source_change: false
      }
    },
    predicted_observation_features_t1: {
      text_length_bucket: "medium",
      visual_change_bucket: "high",
      next_process_name: "Codex.exe"
    },
    actual_observation_t1: {
      frame_ref: { frame_id: "frame-0043", visual_ref: "visual/fixture-frame-0001.png" },
      window_ref: { window_event_id: "window-0043", process_name: "Codex.exe" },
      ocr_ref: { line_count: 14, char_count: 390 }
    },
    predicted_state_t1: {
      projection: "mechanical_observation_state_v1",
      values: { text_length: 365, visual_delta: 0.58, timestamp_gap_ms: 1200 }
    },
    actual_state_t1: {
      projection: "mechanical_observation_state_v1",
      values: { text_length: 390, visual_delta: 0.71, timestamp_gap_ms: 1410 }
    },
    error_decomposition: {
      observation_feature_error: 0.82,
      state_vector_error: 0.36,
      visual_descriptor_error: 0.41
    },
    candidate_diagnostics: {
      recurrent_state_hash: "sha256:fixture-online-gru-state",
      online_update_order: "predict_before_update"
    },
    source_refs: {
      frame: "screen_memory/frames/frame-0042",
      visual_ref: "visual/fixture-frame-0001.png",
      window_event: "screen_memory/window_events/window-0042"
    },
    visual_ref: "visual/fixture-frame-0001.png",
    missing_files: ["server transition detail unavailable; fixture only"]
  },
  selectedVisual: {
    status: "development_fallback",
    run_id: "missing-round1-development-fallback-run",
    ref: "visual/fixture-frame-0001.png",
    sidecar: {
      width: 320,
      height: 180,
      mean_rgb: [24, 35, 40],
      edge_density: 0.17,
      brightness_bucket: "low-mid"
    },
    content_type: "image/png",
    data_url: null,
    read_guard: "fixture_no_file_read",
    missing_files: ["visual image bytes are not bundled in the development fixture"]
  }
};
devPredictiveRound1Data.scores.candidates = devPredictiveRound1Data.manifest.candidates;
devPredictiveRound1Data.scores.failure_findings = devPredictiveRound1Data.manifest.failure_findings;

export const devRound2Data: Round2Data = {
  sourceMode: "development_fallback",
  manifest: {
    status: "development_fallback",
    run_id: "missing-round2-development-fallback-run",
    artifact_root: "verification/worldbench/round2_eventful_external/latest",
    source_mode: "development_fallback",
    generated_at: "2026-06-14T00:00:00+08:00",
    verifier_status: "artifact_missing",
    predictive_gate_status: "not_evaluated",
    thinker_gate: {
      locked: true,
      reason: "Round 2 fixture fallback keeps Thinker locked; no live LLM calls are represented."
    },
    llm_calls_made: 0,
    coverage_insufficient: true,
    candidates: [
      {
        candidate_id: "persistence",
        display_name: "Persistence Baseline",
        status: "development_fallback",
        dependency_status: "available_baseline_fixture",
        integrated: true,
        eventful_primary_score: 0.44,
        one_step_error: 0.044,
        five_step_error: 0.081,
        artifact_refs: {
          manifest: "candidate_manifests/persistence.json",
          output: "candidate_outputs/persistence.jsonl"
        }
      },
      {
        candidate_id: "torchrl_rssm_real",
        display_name: "TorchRL RSSM External Probe",
        status: "failed_dependency",
        dependency_status: "failed_dependency",
        integrated: false,
        eventful_primary_score: null,
        one_step_error: null,
        five_step_error: null,
        artifact_refs: {
          manifest: "candidate_manifests/torchrl_rssm_real.json",
          dependency: "probes/probe_results/torchrl_rssm_real.json"
        }
      },
      {
        candidate_id: "browser_use_action_trace",
        display_name: "browser_use Read-Only Action Trace",
        status: "usable_action_trace_fixture",
        dependency_status: "usable_action_trace_fixture",
        integrated: false,
        eventful_primary_score: null,
        artifact_refs: {
          manifest: "candidate_manifests/browser_use_action_trace.json",
          output: "candidate_outputs/browser_use_action_trace.jsonl"
        }
      }
    ],
    leaderboard: [],
    failure_findings: [
      {
        finding_id: "external_candidates_unusable",
        severity: "high",
        title: "External candidates unusable",
        status: "recorded",
        detail: "Development fallback records failed dependency status instead of counting integration."
      },
      {
        finding_id: "eventful_coverage_insufficient",
        severity: "high",
        title: "coverage_insufficient",
        status: "recorded",
        detail: "No real Round 2 eventful artifact exists in this workspace."
      }
    ],
    artifact_refs: {
      run_manifest: "run_manifest.json",
      source_inventory: "source_inventory.json",
      eventful_transition_dataset: "eventful_transition_dataset.jsonl",
      leaderboard: "leaderboard.json",
      strata_scores: "strata_scores.json",
      failure_findings: "failure_findings.json",
      verify_round2_report: "verify_round2_report.json"
    },
    artifact_completeness: [
      { label: "run manifest", ref: "run_manifest.json", status: "missing" },
      { label: "eventful transition dataset", ref: "eventful_transition_dataset.jsonl", status: "missing" },
      { label: "leaderboard", ref: "leaderboard.json", status: "missing" },
      { label: "failure findings", ref: "failure_findings.json", status: "missing" }
    ],
    missing_files: ["verification/worldbench/round2_eventful_external/latest/run_manifest.json"],
    detail: "Round 2 artifacts are not present; this fixture is a development fallback only."
  },
  runs: [
    {
      run_id: "missing-round2-development-fallback-run",
      status: "development_fallback",
      generated_at: "2026-06-14T00:00:00+08:00",
      missing_files: ["verification/worldbench/round2_eventful_external/latest"]
    }
  ],
  coverage: {
    status: "development_fallback",
    run_id: "missing-round2-development-fallback-run",
    artifact_root: "verification/worldbench/round2_eventful_external/latest",
    source_inventory: {
      source_mode: "development_fallback",
      transition_count: 0,
      visual_ref_transitions: 0,
      eventful_transition_count: 0
    },
    eventful_strata_report: {
      stable_no_change: 0,
      window_switch: 0,
      process_change: 0,
      ocr_text_delta: 0,
      visual_delta_high: 0,
      visual_only_empty_ocr: 0,
      long_gap: 0,
      resume_after_gap: 0,
      repeated_mechanical_sequence: 0
    },
    eventful_quota_report: {
      coverage_insufficient: true,
      reason: "development fallback has no real eventful dataset"
    },
    eventful_selection_manifest: {
      source_mode: "development_fallback"
    },
    coverage_insufficient: true,
    artifact_refs: {
      source_inventory: "source_inventory.json",
      eventful_strata_report: "eventful_strata_report.json",
      eventful_quota_report: "eventful_quota_report.json"
    },
    missing_files: ["source_inventory.json", "eventful_strata_report.json", "eventful_quota_report.json"]
  },
  leaderboard: {
    status: "development_fallback",
    run_id: "missing-round2-development-fallback-run",
    selected_stratum: "eventful_primary_score",
    predictive_gate_status: "not_evaluated",
    entries: [],
    strata_scores: {
      rows: [
        { stratum: "window_switch", candidate_id: "persistence", sample_count: 0, eventful_primary_score: 0.44 },
        { stratum: "visual_delta_high", candidate_id: "persistence", sample_count: 0, eventful_primary_score: 0.51 }
      ]
    },
    artifact_refs: {
      leaderboard: "leaderboard.json",
      strata_scores: "strata_scores.json"
    },
    missing_files: ["leaderboard.json", "strata_scores.json"]
  },
  candidates: [],
  selectedTransition: {
    status: "development_fallback",
    run_id: "missing-round2-development-fallback-run",
    transition_id: "fixture-round2-transition-0001",
    candidate_id: "torchrl_rssm_real",
    display_name: "TorchRL RSSM External Probe",
    transition: {
      transition_id: "fixture-round2-transition-0001",
      mechanical_strata: ["window_switch", "visual_delta_high"],
      source_mode: "development_fallback"
    },
    candidate_input: {
      schema: "cozmio_round2_candidate_input_v3",
      sealed: true,
      observation_t: {
        visual_ref: "screenshots/fixture-round2-frame.png",
        ocr_text_preview: "eventful fallback sample"
      }
    },
    prediction: {
      record_type: "failure",
      dependency_status: "failed_dependency",
      integrated: false
    },
    actual_observation_t1: {
      note: "development fallback actual is illustrative and not benchmark evidence"
    },
    predicted_state_t1: {
      status: "not_emitted_due_to_failed_dependency"
    },
    error_decomposition: {
      eventful_primary_score: null,
      reason: "candidate did not emit verifier-readable prediction"
    },
    source_refs: {
      visual_ref: "screenshots/fixture-round2-frame.png",
      artifact_ref: "eventful_transition_dataset.jsonl"
    },
    visual_ref: "screenshots/fixture-round2-frame.png",
    artifact_refs: {
      transition_dataset: "eventful_transition_dataset.jsonl",
      candidate_input: "sealed_candidate_inputs/test.jsonl",
      prediction: "candidate_outputs/torchrl_rssm_real.jsonl"
    },
    missing_files: ["eventful_transition_dataset.jsonl"]
  },
  selectedVisual: {
    status: "development_fallback",
    run_id: "missing-round2-development-fallback-run",
    ref: "screenshots/fixture-round2-frame.png",
    content_type: "image/png",
    data_url: null,
    read_guard: "fixture_no_file_read",
    missing_files: ["screenshots/fixture-round2-frame.png"]
  },
  selectedDependency: {
    status: "development_fallback",
    run_id: "missing-round2-development-fallback-run",
    candidate_id: "torchrl_rssm_real",
    dependency_status: "failed_dependency",
    integrated: false,
    manifest: {
      probe_status: "failed_dependency",
      package: "torchrl",
      integrated: false
    },
    artifact_refs: {
      manifest: "candidate_manifests/torchrl_rssm_real.json"
    },
    missing_files: ["candidate_manifests/torchrl_rssm_real.json"]
  },
  selectedActionTrace: {
    status: "development_fallback",
    run_id: "missing-round2-development-fallback-run",
    candidate_id: "browser_use_action_trace",
    transition_id: "fixture-round2-transition-0001",
    read_only: true,
    allowed_action_types: ["no_action", "inspect_ref", "read_evidence_ref", "proposed_next_observation_hint"],
    trace: [
      {
        action_type: "inspect_ref",
        ref: "screenshots/fixture-round2-frame.png",
        note: "proposed trace only; desktop action was not performed"
      }
    ],
    artifact_refs: {
      candidate_output: "candidate_outputs/browser_use_action_trace.jsonl"
    },
    missing_files: ["candidate_outputs/browser_use_action_trace.jsonl"]
  }
};
devRound2Data.manifest.leaderboard = devRound2Data.manifest.candidates;
devRound2Data.leaderboard.entries = devRound2Data.manifest.candidates;
devRound2Data.candidates = devRound2Data.manifest.candidates;

export const devAppData: AppData = {
  sourceMode: "missing-server/development fallback",
  manifest: devManifest,
  rawActivities: devRawActivities,
  fieldSnapshot: devFieldSnapshot,
  trace: devTrace,
  crash: devCrash,
  thinkerRuns: devThinkerRuns,
  diagnostics: devDiagnostics,
  missingEvidence: devManifest.missing_files ?? [],
  bakeoff: devBakeoffData,
  predictiveRound1: devPredictiveRound1Data,
  round2: devRound2Data
};
