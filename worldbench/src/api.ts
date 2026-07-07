import {
  devAppData,
  devBakeoffData,
  devCrash,
  devDiagnostics,
  devFieldSnapshot,
  devPredictiveRound1Data,
  devRound2Data,
  devRawActivities,
  devThinkerRuns,
  devTrace
} from "./devFixtures";
import type {
  ActivityTrace,
  AppData,
  BakeoffCandidate,
  BakeoffData,
  BakeoffErrorSpike,
  BakeoffLeaderboardEntry,
  BakeoffManifest,
  BakeoffPredictionDetail,
  CrashRecord,
  Diagnostics,
  FieldSnapshot,
  PredictiveRound1Candidate,
  PredictiveRound1Data,
  PredictiveRound1ErrorSpike,
  PredictiveRound1Finding,
  PredictiveRound1Manifest,
  PredictiveRound1RunSummary,
  PredictiveRound1Scores,
  PredictiveRound1SourceCoverage,
  PredictiveRound1Stratum,
  PredictiveRound1ThinkerGate,
  PredictiveRound1TransitionDetail,
  PredictiveRound1VisualPreview,
  RawActivity,
  Round2ActionTrace,
  Round2Candidate,
  Round2Coverage,
  Round2Data,
  Round2DependencyDetail,
  Round2Diagnostics,
  Round2Finding,
  Round2Leaderboard,
  Round2Manifest,
  Round2RunSummary,
  Round2TransitionDetail,
  Round2VisualPreview,
  ThinkerRun,
  WorldbenchManifest
} from "./types";

async function fetchJson<T>(path: string): Promise<T> {
  const response = await fetch(path, {
    headers: { Accept: "application/json" },
    cache: "no-store"
  });
  if (!response.ok) {
    throw new Error(`${path} returned ${response.status}`);
  }
  return (await response.json()) as T;
}

function asArray<T>(value: unknown): T[] {
  if (Array.isArray(value)) {
    return value as T[];
  }
  if (value && typeof value === "object") {
    const maybeItems = (value as { items?: unknown; records?: unknown; raw_activity?: unknown }).items;
    if (Array.isArray(maybeItems)) return maybeItems as T[];
    const records = (value as { records?: unknown }).records;
    if (Array.isArray(records)) return records as T[];
    const rawActivity = (value as { raw_activity?: unknown }).raw_activity;
    if (Array.isArray(rawActivity)) return rawActivity as T[];
  }
  return [];
}

function normalizeRawActivity(records: unknown[]): RawActivity[] {
  return records.map((record, index) => {
    const item = record as Record<string, unknown>;
    const rawPayload = item.raw_payload ?? item.payload ?? item.raw_text_or_event_payload ?? "";
    return {
      activity_id: String(item.activity_id ?? item.raw_activity_id ?? item.source_ref ?? `raw-${index}`),
      source_ref: String(item.source_ref ?? item.artifact_ref ?? `raw_activity_log.jsonl:${index + 1}`),
      timestamp: String(item.timestamp ?? item.created_at ?? ""),
      source_type: String(item.source_type ?? item.kind ?? "external_activity"),
      raw_payload: rawPayload,
      arrival_order: Number(item.arrival_order ?? item.ingest_sequence ?? index + 1),
      injection_status: String(item.injection_status ?? item.status ?? "recorded"),
      encoder_status: String(item.encoder_status ?? item.encoding_status ?? "unknown"),
      disturbance_id: item.disturbance_id ? String(item.disturbance_id) : undefined,
      backlog_position:
        typeof item.backlog_position === "number" ? item.backlog_position : Number(item.backlog_position ?? 0),
      error_marker: item.error_marker ? String(item.error_marker) : undefined
    };
  });
}

function normalizeFieldSnapshot(value: unknown): FieldSnapshot {
  const item = (value && typeof value === "object" ? value : {}) as Partial<FieldSnapshot> & Record<string, unknown>;
  const cells = Number(item.cells ?? item.field_cells ?? devFieldSnapshot.cells);
  const zeroes = Array.from({ length: cells }, () => 0);
  return {
    tick: Number(item.tick ?? devFieldSnapshot.tick),
    cells,
    energy: Array.isArray(item.energy) ? item.energy.map(Number) : zeroes,
    activation: Array.isArray(item.activation) ? item.activation.map(Number) : zeroes,
    prediction_error: Array.isArray(item.prediction_error) ? item.prediction_error.map(Number) : zeroes,
    stability: Array.isArray(item.stability) ? item.stability.map(Number) : zeroes.map(() => 1),
    context_persistence: Array.isArray(item.context_persistence) ? item.context_persistence.map(Number) : undefined,
    drift: Array.isArray(item.drift) ? item.drift.map(Number) : zeroes,
    propagation: Array.isArray(item.propagation) ? item.propagation.map(Number) : undefined,
    attractor_candidate_cells: Array.isArray(item.attractor_candidate_cells)
      ? item.attractor_candidate_cells.map(Number)
      : [],
    crash_marker_cells: Array.isArray(item.crash_marker_cells) ? item.crash_marker_cells.map(Number) : [],
    last_disturbance_refs: Array.isArray(item.last_disturbance_refs)
      ? item.last_disturbance_refs.map(String)
      : []
  };
}

function normalizeTrace(value: unknown, activity: RawActivity): ActivityTrace {
  if (value && typeof value === "object") {
    const trace = value as ActivityTrace;
    if (trace.raw_activity && trace.activity_signal && trace.encoder_result) {
      return trace;
    }
  }
  return {
    ...devTrace,
    activity_id: activity.activity_id,
    raw_activity: {
      ...devTrace.raw_activity,
      body: activity
    }
  };
}

function normalizeDiagnostics(value: unknown): Diagnostics {
  if (value && typeof value === "object") {
    const item = value as Partial<Diagnostics>;
    return {
      attractor_candidates: Array.isArray(item.attractor_candidates)
        ? item.attractor_candidates
        : devDiagnostics.attractor_candidates,
      prediction_error_hotspots: Array.isArray(item.prediction_error_hotspots)
        ? item.prediction_error_hotspots
        : devDiagnostics.prediction_error_hotspots,
      propagation: Array.isArray(item.propagation) ? item.propagation : devDiagnostics.propagation
    };
  }
  return devDiagnostics;
}

function normalizeCrash(value: unknown): CrashRecord | null {
  if (!value || typeof value !== "object") return null;
  const item = value as { crash?: unknown; records?: unknown };
  if ("crash" in item) {
    return item.crash && typeof item.crash === "object" ? (item.crash as CrashRecord) : null;
  }
  if (Array.isArray(item.records) && item.records.length > 0) {
    return item.records[0] as CrashRecord;
  }
  const maybeCrash = value as Partial<CrashRecord>;
  return maybeCrash.failure_id ? (value as CrashRecord) : null;
}

function normalizeBakeoffManifest(value: unknown): BakeoffManifest {
  if (!value || typeof value !== "object") {
    return devBakeoffData.manifest;
  }
  const item = value as Partial<BakeoffManifest> & Record<string, unknown>;
  return {
    status: String(item.status ?? "artifact_missing") as BakeoffManifest["status"],
    run_id: String(item.run_id ?? "bakeoff-artifact-missing"),
    artifact_root: item.artifact_root ? String(item.artifact_root) : undefined,
    source_mode: item.source_mode === "server" ? "server" : "missing-server/development fallback",
    created_at: item.created_at ? String(item.created_at) : undefined,
    candidate_count: typeof item.candidate_count === "number" ? item.candidate_count : Number(item.candidate_count ?? 0),
    detail: item.detail ? String(item.detail) : undefined,
    artifact_completeness: Array.isArray(item.artifact_completeness)
      ? item.artifact_completeness.map((entry) => {
          const row = entry as unknown as Record<string, unknown>;
          return {
            label: String(row.label ?? row.ref ?? "artifact"),
            ref: String(row.ref ?? ""),
            status: String(row.status ?? "missing")
          };
        })
      : [],
    missing_files: Array.isArray(item.missing_files) ? item.missing_files.map(String) : []
  };
}

function normalizeLeaderboardEntries(value: unknown): BakeoffLeaderboardEntry[] {
  const rows = asArray<unknown>(value);
  return rows.map((entry, index) => {
    const row = entry as Record<string, unknown>;
    const candidateId = String(row.candidate_id ?? row.id ?? `candidate-${index}`);
    return {
      candidate_id: candidateId,
      display_name: candidateId === "candidate_a" ? "Candidate A: Cozmio Field Prototype" : String(row.display_name ?? row.name ?? candidateId),
      status: String(row.status ?? "unknown"),
      primary_error: toNullableNumber(row.primary_error ?? row.primary_score ?? row.one_step_mean),
      rollout_error: toNullableNumber(row.rollout_error ?? row.rollout_5_step_mean),
      artifact_completeness: row.artifact_completeness,
      runtime_cost: row.runtime_cost ?? row.elapsed_ms,
      friction: row.friction
    };
  });
}

function normalizeCandidates(value: unknown, leaderboard: BakeoffLeaderboardEntry[]): BakeoffCandidate[] {
  const rows = asArray<unknown>(value);
  if (rows.length === 0) {
    return leaderboard;
  }
  return rows.map((entry, index) => {
    const row = entry as Record<string, unknown>;
    const candidateId = String(row.candidate_id ?? row.id ?? leaderboard[index]?.candidate_id ?? `candidate-${index}`);
    return {
      ...leaderboard[index],
      candidate_id: candidateId,
      display_name: candidateId === "candidate_a" ? "Candidate A: Cozmio Field Prototype" : String(row.display_name ?? leaderboard[index]?.display_name ?? candidateId),
      status: String(row.status ?? leaderboard[index]?.status ?? "unknown"),
      primary_error: toNullableNumber(row.primary_error ?? row.primary_score ?? row.one_step_mean ?? leaderboard[index]?.primary_error),
      rollout_error: toNullableNumber(row.rollout_error ?? row.rollout_5_step_mean ?? leaderboard[index]?.rollout_error),
      artifact_completeness: row.artifact_completeness ?? leaderboard[index]?.artifact_completeness,
      runtime_cost: row.runtime_cost ?? row.elapsed_ms ?? leaderboard[index]?.runtime_cost,
      friction: row.friction ?? leaderboard[index]?.friction,
      fit_report: row.fit_report,
      score: row.score,
      failure: row.failure,
      artifact_refs: typeof row.artifact_refs === "object" && row.artifact_refs ? (row.artifact_refs as Record<string, string | null>) : undefined
    };
  });
}

function normalizeErrorSpikes(value: unknown): BakeoffErrorSpike[] {
  return asArray<unknown>(value).map((entry, index) => {
    const row = entry as Record<string, unknown>;
    const candidateId = String(row.candidate_id ?? row.candidate ?? `candidate-${index}`);
    return {
      transition_id: String(row.transition_id ?? `transition-${index}`),
      candidate_id: candidateId,
      display_name: candidateId === "candidate_a" ? "Candidate A: Cozmio Field Prototype" : String(row.display_name ?? candidateId),
      tick: typeof row.tick === "number" || typeof row.tick === "string" ? row.tick : undefined,
      error: Number(row.error ?? 0),
      source_ref: row.source_ref ? String(row.source_ref) : undefined,
      channel_errors: row.channel_errors,
      artifact_ref: row.artifact_ref ? String(row.artifact_ref) : undefined
    };
  });
}

function normalizeBakeoffPrediction(value: unknown, fallback: BakeoffPredictionDetail): BakeoffPredictionDetail {
  if (!value || typeof value !== "object") {
    return fallback;
  }
  const row = value as Partial<BakeoffPredictionDetail>;
  const candidateId = String(row.candidate_id ?? fallback.candidate_id);
  return {
    status: String(row.status ?? fallback.status) as BakeoffPredictionDetail["status"],
    run_id: String(row.run_id ?? fallback.run_id),
    candidate_id: candidateId,
    display_name: candidateId === "candidate_a" ? "Candidate A: Cozmio Field Prototype" : String(row.display_name ?? fallback.display_name),
    transition_id: String(row.transition_id ?? fallback.transition_id),
    raw_activity: row.raw_activity ?? fallback.raw_activity,
    candidate_input: row.candidate_input ?? fallback.candidate_input,
    predicted_state: row.predicted_state ?? fallback.predicted_state,
    actual_state_t1: row.actual_state_t1 ?? fallback.actual_state_t1,
    error_decomposition: row.error_decomposition ?? fallback.error_decomposition,
    source_refs: row.source_refs ?? fallback.source_refs,
    candidate_diagnostics: row.candidate_diagnostics ?? fallback.candidate_diagnostics,
    artifact_refs: row.artifact_refs ?? fallback.artifact_refs,
    missing_files: Array.isArray(row.missing_files) ? row.missing_files.map(String) : fallback.missing_files
  };
}

function normalizeRound1Candidate(value: unknown, index: number): PredictiveRound1Candidate {
  const row = (value && typeof value === "object" ? value : {}) as Record<string, unknown>;
  const candidateId = String(row.candidate_id ?? row.id ?? row.name ?? `candidate-${index}`);
  return {
    candidate_id: candidateId,
    display_name:
      candidateId === "current_field_dynamics" || candidateId === "candidate_a"
        ? "Candidate A: Cozmio Field Prototype"
        : String(row.display_name ?? row.label ?? row.name ?? candidateId),
    status: String(row.status ?? "unknown"),
    one_step_error: toNullableNumber(row.one_step_error ?? row.primary_error ?? row.test_error),
    five_step_error: toNullableNumber(row.five_step_error ?? row.rollout_error ?? row.rollout_5_step_mean),
    changed_transition_error: toNullableNumber(row.changed_transition_error),
    copy_rate: toNullableNumber(row.copy_rate),
    learned_dynamics: row.learned_dynamics
  };
}

function normalizeRound1Finding(value: unknown): PredictiveRound1Finding {
  const row = (value && typeof value === "object" ? value : {}) as Record<string, unknown>;
  return {
    ...row,
    finding_id: row.finding_id ? String(row.finding_id) : undefined,
    severity: row.severity ? String(row.severity) : undefined,
    title: row.title ? String(row.title) : row.finding_id ? String(row.finding_id) : "finding",
    status: row.status ? String(row.status) : undefined,
    detail: row.detail ? String(row.detail) : row.reason ? String(row.reason) : undefined,
    evidence_ref: row.evidence_ref ? String(row.evidence_ref) : row.artifact_ref ? String(row.artifact_ref) : undefined
  };
}

function normalizeRound1ThinkerGate(value: unknown): PredictiveRound1ThinkerGate {
  if (value && typeof value === "object") {
    const row = value as Record<string, unknown>;
    return {
      locked: row.locked !== false,
      reason: String(row.reason ?? row.detail ?? "Thinker A/B remains locked until learned predictive signal is verified."),
      raw: row.raw ?? value
    };
  }
  return devPredictiveRound1Data.manifest.thinker_gate;
}

function normalizeRound1Manifest(value: unknown): PredictiveRound1Manifest {
  if (!value || typeof value !== "object") {
    return devPredictiveRound1Data.manifest;
  }
  const item = value as Partial<PredictiveRound1Manifest> & Record<string, unknown>;
  const candidates = asArray<unknown>(item.candidates).map(normalizeRound1Candidate);
  return {
    status: String(item.status ?? "artifact_missing") as PredictiveRound1Manifest["status"],
    run_id: String(item.run_id ?? "round1-artifact-missing"),
    artifact_root: item.artifact_root ? String(item.artifact_root) : undefined,
    source_mode: item.source_mode === "server" ? "server" : "missing-server/development fallback",
    created_at: item.created_at ? String(item.created_at) : undefined,
    candidate_count: typeof item.candidate_count === "number" ? item.candidate_count : Number(item.candidate_count ?? candidates.length),
    run_manifest: item.run_manifest,
    dataset_manifest: item.dataset_manifest,
    scores: item.scores,
    candidates,
    strata_summary: asArray<unknown>(item.strata_summary).map(normalizeRound1Stratum),
    failure_findings: asArray<unknown>(item.failure_findings).map(normalizeRound1Finding),
    thinker_gate: normalizeRound1ThinkerGate(item.thinker_gate),
    artifact_completeness: Array.isArray(item.artifact_completeness)
      ? item.artifact_completeness.map((entry) => {
          const row = entry as unknown as Record<string, unknown>;
          return {
            label: String(row.label ?? row.ref ?? "artifact"),
            ref: String(row.ref ?? ""),
            status: String(row.status ?? "missing")
          };
        })
      : [],
    missing_files: Array.isArray(item.missing_files) ? item.missing_files.map(String) : [],
    detail: item.detail ? String(item.detail) : undefined
  };
}

function normalizeRound1Run(value: unknown, index: number): PredictiveRound1RunSummary {
  const row = (value && typeof value === "object" ? value : {}) as Record<string, unknown>;
  return {
    run_id: String(row.run_id ?? `round1-run-${index}`),
    artifact_root: row.artifact_root ? String(row.artifact_root) : undefined,
    created_at: row.created_at ? String(row.created_at) : undefined,
    status: String(row.status ?? "unknown"),
    missing_files: Array.isArray(row.missing_files) ? row.missing_files.map(String) : []
  };
}

function normalizeRound1SourceCoverage(value: unknown, fallbackRunId: string): PredictiveRound1SourceCoverage {
  if (!value || typeof value !== "object") {
    return { ...devPredictiveRound1Data.sourceCoverage, run_id: fallbackRunId };
  }
  const row = value as Partial<PredictiveRound1SourceCoverage> & Record<string, unknown>;
  return {
    status: String(row.status ?? "missing_artifact"),
    run_id: String(row.run_id ?? fallbackRunId),
    artifact_root: row.artifact_root ? String(row.artifact_root) : undefined,
    source_inventory: row.source_inventory,
    coverage_report: row.coverage_report,
    projection_freshness: row.projection_freshness,
    visual_sidecars: asArray<unknown>(row.visual_sidecars),
    visual_ref_count: Number(row.visual_ref_count ?? asArray<unknown>(row.visual_sidecars).length),
    missing_files: Array.isArray(row.missing_files) ? row.missing_files.map(String) : []
  };
}

function normalizeRound1Stratum(value: unknown, index = 0): PredictiveRound1Stratum {
  const row = (value && typeof value === "object" ? value : {}) as Record<string, unknown>;
  return {
    ...row,
    stratum: String(row.stratum ?? row.name ?? row.slice ?? `stratum-${index}`),
    candidate_id: row.candidate_id ? String(row.candidate_id) : undefined,
    winner_candidate_id: row.winner_candidate_id ? String(row.winner_candidate_id) : row.winner ? String(row.winner) : undefined,
    status: row.status ? String(row.status) : undefined,
    sample_count: toNullableNumber(row.sample_count ?? row.count ?? row.n),
    one_step_error: toNullableNumber(row.one_step_error ?? row.primary_error),
    five_step_error: toNullableNumber(row.five_step_error ?? row.rollout_error),
    improvement_vs_persistence: toNullableNumber(row.improvement_vs_persistence ?? row.persistence_adjusted_improvement),
    copy_rate: toNullableNumber(row.copy_rate)
  };
}

function normalizeRound1ErrorSpike(value: unknown, index: number): PredictiveRound1ErrorSpike {
  const row = (value && typeof value === "object" ? value : {}) as Record<string, unknown>;
  const candidateId = String(row.candidate_id ?? row.candidate ?? `candidate-${index}`);
  return {
    transition_id: String(row.transition_id ?? `transition-${index}`),
    candidate_id: candidateId,
    display_name:
      candidateId === "current_field_dynamics" || candidateId === "candidate_a"
        ? "Candidate A: Cozmio Field Prototype"
        : String(row.display_name ?? candidateId),
    timestamp_ms: typeof row.timestamp_ms === "number" || typeof row.timestamp_ms === "string" ? row.timestamp_ms : undefined,
    error: Number(row.error ?? row.one_step_error ?? 0),
    stratum: row.stratum ? String(row.stratum) : undefined,
    visual_ref: row.visual_ref ? String(row.visual_ref) : undefined,
    artifact_ref: row.artifact_ref ? String(row.artifact_ref) : undefined
  };
}

function normalizeRound1Scores(value: unknown, fallbackRunId: string): PredictiveRound1Scores {
  if (!value || typeof value !== "object") {
    return { ...devPredictiveRound1Data.scores, run_id: fallbackRunId };
  }
  const row = value as Partial<PredictiveRound1Scores> & Record<string, unknown>;
  return {
    status: String(row.status ?? "missing_artifact"),
    run_id: String(row.run_id ?? fallbackRunId),
    strata_scores: row.strata_scores,
    winner_by_stratum: row.winner_by_stratum,
    scores: row.scores,
    candidates: asArray<unknown>(row.candidates).map(normalizeRound1Candidate),
    learning_curves: row.learning_curves,
    failure_findings: asArray<unknown>(row.failure_findings).map(normalizeRound1Finding),
    error_spikes: asArray<unknown>(row.error_spikes).map(normalizeRound1ErrorSpike),
    missing_files: Array.isArray(row.missing_files) ? row.missing_files.map(String) : []
  };
}

function normalizeRound1Transition(value: unknown, fallback: PredictiveRound1TransitionDetail): PredictiveRound1TransitionDetail {
  if (!value || typeof value !== "object") {
    return fallback;
  }
  const row = value as Partial<PredictiveRound1TransitionDetail>;
  return {
    status: String(row.status ?? fallback.status) as PredictiveRound1TransitionDetail["status"],
    run_id: String(row.run_id ?? fallback.run_id),
    transition_id: String(row.transition_id ?? fallback.transition_id),
    candidate_id: row.candidate_id === null ? null : row.candidate_id ? String(row.candidate_id) : fallback.candidate_id,
    display_name: row.display_name ? String(row.display_name) : fallback.display_name,
    transition: row.transition ?? fallback.transition,
    candidate_input: row.candidate_input ?? fallback.candidate_input,
    prediction: row.prediction ?? fallback.prediction,
    actual_observation_t1: row.actual_observation_t1 ?? fallback.actual_observation_t1,
    actual_state_t1: row.actual_state_t1 ?? fallback.actual_state_t1,
    predicted_observation_features_t1: row.predicted_observation_features_t1 ?? fallback.predicted_observation_features_t1,
    predicted_state_t1: row.predicted_state_t1 ?? fallback.predicted_state_t1,
    error_decomposition: row.error_decomposition ?? fallback.error_decomposition,
    candidate_diagnostics: row.candidate_diagnostics ?? fallback.candidate_diagnostics,
    source_refs: row.source_refs ?? fallback.source_refs,
    visual_ref: row.visual_ref ?? fallback.visual_ref,
    artifact_refs: row.artifact_refs ?? fallback.artifact_refs,
    missing_files: Array.isArray(row.missing_files) ? row.missing_files.map(String) : fallback.missing_files
  };
}

function normalizeRound1Visual(value: unknown, fallback: PredictiveRound1VisualPreview): PredictiveRound1VisualPreview {
  if (!value || typeof value !== "object") {
    return fallback;
  }
  const row = value as Partial<PredictiveRound1VisualPreview>;
  return {
    status: String(row.status ?? fallback.status) as PredictiveRound1VisualPreview["status"],
    run_id: String(row.run_id ?? fallback.run_id),
    ref: String(row.ref ?? fallback.ref),
    sidecar: row.sidecar ?? fallback.sidecar,
    content_type: row.content_type ? String(row.content_type) : fallback.content_type,
    data_url: row.data_url === null ? null : row.data_url ? String(row.data_url) : fallback.data_url,
    read_guard: row.read_guard ? String(row.read_guard) : fallback.read_guard,
    missing_files: Array.isArray(row.missing_files) ? row.missing_files.map(String) : fallback.missing_files
  };
}

function normalizeRound2Candidate(value: unknown, index: number): Round2Candidate {
  const row = (value && typeof value === "object" ? value : {}) as Record<string, unknown>;
  const candidateId = String(row.candidate_id ?? row.candidate ?? row.id ?? `candidate-${index}`);
  return {
    ...row,
    candidate_id: candidateId,
    display_name: String(row.display_name ?? row.label ?? candidateId),
    status: String(row.status ?? row.probe_status ?? "unknown"),
    dependency_status: String(row.dependency_status ?? row.probe_status ?? row.status ?? "unknown"),
    integrated: row.integrated === true,
    eventful_primary_score: toNullableNumber(row.eventful_primary_score ?? row.primary_score),
    selected_stratum_score: toNullableNumber(row.selected_stratum_score),
    one_step_error: toNullableNumber(row.one_step_error),
    five_step_error: toNullableNumber(row.five_step_error ?? row.rollout_5_step_error),
    artifact_refs:
      row.artifact_refs && typeof row.artifact_refs === "object"
        ? (row.artifact_refs as Record<string, string | null>)
        : undefined
  };
}

function normalizeRound2Finding(value: unknown): Round2Finding {
  const row = (value && typeof value === "object" ? value : {}) as Record<string, unknown>;
  return {
    ...row,
    finding_id: row.finding_id ? String(row.finding_id) : row.code ? String(row.code) : undefined,
    severity: row.severity ? String(row.severity) : undefined,
    title: row.title ? String(row.title) : row.finding_id ? String(row.finding_id) : "finding",
    status: row.status ? String(row.status) : undefined,
    detail: row.detail ? String(row.detail) : row.reason ? String(row.reason) : undefined,
    evidence_ref: row.evidence_ref ? String(row.evidence_ref) : row.artifact_ref ? String(row.artifact_ref) : undefined
  };
}

function normalizeRound2Diagnostics(value: unknown, fallbackRunId: string): Round2Diagnostics {
  if (!value || typeof value !== "object") {
    return { status: "missing_artifact", run_id: fallbackRunId, missing_files: ["persistence_trap_diagnostics.json"] };
  }
  const row = value as Round2Diagnostics;
  return {
    ...row,
    status: row.status ? String(row.status) : "present",
    run_id: row.run_id ? String(row.run_id) : fallbackRunId,
    artifact_refs:
      row.artifact_refs && typeof row.artifact_refs === "object"
        ? (row.artifact_refs as Record<string, string | null>)
        : undefined,
    missing_files: Array.isArray(row.missing_files) ? row.missing_files.map(String) : []
  };
}

function normalizeRound2Manifest(value: unknown): Round2Manifest {
  if (!value || typeof value !== "object") {
    return devRound2Data.manifest;
  }
  const row = value as Partial<Round2Manifest> & Record<string, unknown>;
  const candidates = asArray<unknown>(row.candidates).map(normalizeRound2Candidate);
  const leaderboard = asArray<unknown>(row.leaderboard).map(normalizeRound2Candidate);
  const thinker = row.thinker_gate && typeof row.thinker_gate === "object" ? (row.thinker_gate as { locked?: unknown; reason?: unknown; raw?: unknown }) : {};
  return {
    status: String(row.status ?? "artifact_missing") as Round2Manifest["status"],
    run_id: String(row.run_id ?? "round2-artifact-missing"),
    artifact_root: row.artifact_root ? String(row.artifact_root) : undefined,
    source_mode: row.source_mode === "server" ? "server" : "development_fallback",
    generated_at: row.generated_at ? String(row.generated_at) : undefined,
    verifier_status: String(row.verifier_status ?? "missing_artifact"),
    predictive_gate_status: String(row.predictive_gate_status ?? "unknown"),
    thinker_gate: {
      locked: thinker.locked !== false,
      reason: String(thinker.reason ?? "Round 2 keeps Thinker locked."),
      raw: thinker.raw ?? row.thinker_gate
    },
    llm_calls_made: Number(row.llm_calls_made ?? 0),
    coverage_insufficient: row.coverage_insufficient === true,
    candidates,
    leaderboard,
    failure_findings: asArray<unknown>(row.failure_findings).map(normalizeRound2Finding),
    diagnostics: normalizeRound2Diagnostics(row.diagnostics, String(row.run_id ?? "round2-artifact-missing")),
    artifact_refs:
      row.artifact_refs && typeof row.artifact_refs === "object"
        ? (row.artifact_refs as Record<string, string | null>)
        : {},
    artifact_completeness: Array.isArray(row.artifact_completeness)
      ? row.artifact_completeness.map((entry) => {
          const item = entry as unknown as Record<string, unknown>;
          return {
            label: String(item.label ?? item.ref ?? "artifact"),
            ref: String(item.ref ?? ""),
            status: String(item.status ?? "missing")
          };
        })
      : [],
    missing_files: Array.isArray(row.missing_files) ? row.missing_files.map(String) : [],
    detail: row.detail ? String(row.detail) : undefined
  };
}

function normalizeRound2Run(value: unknown, index: number): Round2RunSummary {
  const row = (value && typeof value === "object" ? value : {}) as Record<string, unknown>;
  return {
    run_id: String(row.run_id ?? `round2-run-${index}`),
    artifact_root: row.artifact_root ? String(row.artifact_root) : undefined,
    generated_at: row.generated_at ? String(row.generated_at) : undefined,
    status: String(row.status ?? "unknown"),
    missing_files: Array.isArray(row.missing_files) ? row.missing_files.map(String) : []
  };
}

function normalizeRound2Coverage(value: unknown, fallbackRunId: string): Round2Coverage {
  if (!value || typeof value !== "object") {
    return { ...devRound2Data.coverage, run_id: fallbackRunId };
  }
  const row = value as Partial<Round2Coverage> & Record<string, unknown>;
  return {
    status: String(row.status ?? "missing_artifact"),
    run_id: String(row.run_id ?? fallbackRunId),
    artifact_root: row.artifact_root ? String(row.artifact_root) : undefined,
    source_inventory: row.source_inventory,
    eventful_strata_report: row.eventful_strata_report,
    eventful_quota_report: row.eventful_quota_report,
    eventful_selection_manifest: row.eventful_selection_manifest,
    coverage_insufficient: row.coverage_insufficient === true,
    artifact_refs:
      row.artifact_refs && typeof row.artifact_refs === "object"
        ? (row.artifact_refs as Record<string, string | null>)
        : undefined,
    missing_files: Array.isArray(row.missing_files) ? row.missing_files.map(String) : []
  };
}

function normalizeRound2Leaderboard(value: unknown, fallbackRunId: string): Round2Leaderboard {
  if (!value || typeof value !== "object") {
    return { ...devRound2Data.leaderboard, run_id: fallbackRunId };
  }
  const row = value as Partial<Round2Leaderboard> & Record<string, unknown>;
  return {
    status: String(row.status ?? "missing_artifact"),
    run_id: String(row.run_id ?? fallbackRunId),
    selected_stratum: String(row.selected_stratum ?? "eventful_primary_score"),
    predictive_gate_status: String(row.predictive_gate_status ?? "unknown"),
    entries: asArray<unknown>(row.entries).map(normalizeRound2Candidate),
    strata_scores: row.strata_scores,
    artifact_refs:
      row.artifact_refs && typeof row.artifact_refs === "object"
        ? (row.artifact_refs as Record<string, string | null>)
        : undefined,
    missing_files: Array.isArray(row.missing_files) ? row.missing_files.map(String) : []
  };
}

function normalizeRound2Transition(value: unknown, fallback: Round2TransitionDetail): Round2TransitionDetail {
  if (!value || typeof value !== "object") return fallback;
  const row = value as Partial<Round2TransitionDetail>;
  return {
    status: String(row.status ?? fallback.status) as Round2TransitionDetail["status"],
    run_id: String(row.run_id ?? fallback.run_id),
    transition_id: String(row.transition_id ?? fallback.transition_id),
    candidate_id: row.candidate_id === null ? null : row.candidate_id ? String(row.candidate_id) : fallback.candidate_id,
    display_name: row.display_name ? String(row.display_name) : fallback.display_name,
    transition: row.transition ?? fallback.transition,
    candidate_input: row.candidate_input ?? fallback.candidate_input,
    prediction: row.prediction ?? fallback.prediction,
    actual_observation_t1: row.actual_observation_t1 ?? fallback.actual_observation_t1,
    actual_state_t1: row.actual_state_t1 ?? fallback.actual_state_t1,
    predicted_observation_features_t1: row.predicted_observation_features_t1 ?? fallback.predicted_observation_features_t1,
    predicted_state_t1: row.predicted_state_t1 ?? fallback.predicted_state_t1,
    error_decomposition: row.error_decomposition ?? fallback.error_decomposition,
    diagnostics: row.diagnostics ?? fallback.diagnostics,
    candidate_diagnostics: row.candidate_diagnostics ?? fallback.candidate_diagnostics,
    source_refs: row.source_refs ?? fallback.source_refs,
    visual_ref: row.visual_ref ?? fallback.visual_ref,
    artifact_refs: row.artifact_refs ?? fallback.artifact_refs,
    missing_files: Array.isArray(row.missing_files) ? row.missing_files.map(String) : fallback.missing_files
  };
}

function normalizeRound2Visual(value: unknown, fallback: Round2VisualPreview): Round2VisualPreview {
  if (!value || typeof value !== "object") return fallback;
  const row = value as Partial<Round2VisualPreview>;
  return {
    status: String(row.status ?? fallback.status) as Round2VisualPreview["status"],
    run_id: String(row.run_id ?? fallback.run_id),
    ref: String(row.ref ?? fallback.ref),
    content_type: row.content_type ? String(row.content_type) : fallback.content_type,
    data_url: row.data_url === null ? null : row.data_url ? String(row.data_url) : fallback.data_url,
    read_guard: row.read_guard ? String(row.read_guard) : fallback.read_guard,
    missing_files: Array.isArray(row.missing_files) ? row.missing_files.map(String) : fallback.missing_files
  };
}

function normalizeRound2Dependency(value: unknown, fallback: Round2DependencyDetail): Round2DependencyDetail {
  if (!value || typeof value !== "object") return fallback;
  const row = value as Partial<Round2DependencyDetail>;
  return {
    status: String(row.status ?? fallback.status) as Round2DependencyDetail["status"],
    run_id: String(row.run_id ?? fallback.run_id),
    candidate_id: String(row.candidate_id ?? fallback.candidate_id),
    dependency_status: String(row.dependency_status ?? fallback.dependency_status),
    integrated: row.integrated === true,
    manifest: row.manifest ?? fallback.manifest,
    artifact_refs: row.artifact_refs ?? fallback.artifact_refs,
    missing_files: Array.isArray(row.missing_files) ? row.missing_files.map(String) : fallback.missing_files
  };
}

function normalizeRound2ActionTrace(value: unknown, fallback: Round2ActionTrace): Round2ActionTrace {
  if (!value || typeof value !== "object") return fallback;
  const row = value as Partial<Round2ActionTrace>;
  return {
    status: String(row.status ?? fallback.status) as Round2ActionTrace["status"],
    run_id: String(row.run_id ?? fallback.run_id),
    candidate_id: String(row.candidate_id ?? fallback.candidate_id),
    transition_id: String(row.transition_id ?? fallback.transition_id),
    read_only: row.read_only !== false,
    allowed_action_types: Array.isArray(row.allowed_action_types) ? row.allowed_action_types.map(String) : fallback.allowed_action_types,
    trace: row.trace ?? fallback.trace,
    artifact_refs: row.artifact_refs ?? fallback.artifact_refs,
    missing_files: Array.isArray(row.missing_files) ? row.missing_files.map(String) : fallback.missing_files
  };
}

function toNullableNumber(value: unknown): number | null | undefined {
  if (value === null) return null;
  if (value === undefined || value === "") return undefined;
  const parsed = Number(value);
  return Number.isFinite(parsed) ? parsed : null;
}

async function loadBakeoffData(): Promise<BakeoffData> {
  const [manifestResponse, leaderboardResponse, candidatesResponse, spikesResponse] = await Promise.allSettled([
    fetchJson<unknown>("/api/bakeoff/manifest"),
    fetchJson<unknown>("/api/bakeoff/leaderboard"),
    fetchJson<unknown>("/api/bakeoff/candidates"),
    fetchJson<unknown>("/api/bakeoff/error-spikes")
  ]);
  if (manifestResponse.status !== "fulfilled") {
    return devBakeoffData;
  }
  const manifest = normalizeBakeoffManifest(manifestResponse.value);
  const leaderboard =
    leaderboardResponse.status === "fulfilled"
      ? normalizeLeaderboardEntries((leaderboardResponse.value as { entries?: unknown }).entries ?? leaderboardResponse.value)
      : [];
  const candidates =
    candidatesResponse.status === "fulfilled"
      ? normalizeCandidates((candidatesResponse.value as { candidates?: unknown }).candidates ?? candidatesResponse.value, leaderboard)
      : leaderboard;
  const errorSpikes =
    spikesResponse.status === "fulfilled"
      ? normalizeErrorSpikes((spikesResponse.value as { spikes?: unknown }).spikes ?? spikesResponse.value)
      : [];
  const selectedPrediction =
    errorSpikes.length > 0
      ? await loadBakeoffPrediction(errorSpikes[0], manifest.run_id, manifest.status === "artifact_missing")
      : undefined;
  return {
    sourceMode: manifest.source_mode ?? "server",
    manifest,
    leaderboard,
    candidates,
    errorSpikes,
    selectedPrediction
  };
}

async function loadPredictiveRound1Data(): Promise<PredictiveRound1Data> {
  const [manifestResponse, runsResponse, coverageResponse, scoresResponse] = await Promise.allSettled([
    fetchJson<unknown>("/api/predictive-round1/latest"),
    fetchJson<unknown>("/api/predictive-round1/runs"),
    fetchJson<unknown>("/api/predictive-round1/source-coverage"),
    fetchJson<unknown>("/api/predictive-round1/strata-scores")
  ]);
  if (manifestResponse.status !== "fulfilled") {
    return devPredictiveRound1Data;
  }
  const manifest = normalizeRound1Manifest(manifestResponse.value);
  const runs =
    runsResponse.status === "fulfilled"
      ? asArray<unknown>((runsResponse.value as { runs?: unknown }).runs ?? runsResponse.value).map(normalizeRound1Run)
      : devPredictiveRound1Data.runs;
  const sourceCoverage =
    coverageResponse.status === "fulfilled"
      ? normalizeRound1SourceCoverage(coverageResponse.value, manifest.run_id)
      : { ...devPredictiveRound1Data.sourceCoverage, run_id: manifest.run_id };
  const scores =
    scoresResponse.status === "fulfilled"
      ? normalizeRound1Scores(scoresResponse.value, manifest.run_id)
      : { ...devPredictiveRound1Data.scores, run_id: manifest.run_id };
  const candidates = scores.candidates.length ? scores.candidates : manifest.candidates;
  const selectedSpike = scores.error_spikes[0] ?? devPredictiveRound1Data.scores.error_spikes[0];
  const selectedTransition = selectedSpike
    ? await loadPredictiveRound1Transition(selectedSpike, manifest.run_id, manifest.status === "artifact_missing")
    : undefined;
  const selectedVisual =
    selectedTransition?.visual_ref || selectedSpike?.visual_ref
      ? await loadPredictiveRound1Visual(
          selectedTransition?.visual_ref ?? selectedSpike.visual_ref ?? "",
          manifest.run_id,
          manifest.status === "artifact_missing"
        )
      : undefined;
  return {
    sourceMode: manifest.source_mode ?? "server",
    manifest: {
      ...manifest,
      candidates
    },
    runs,
    sourceCoverage,
    scores: {
      ...scores,
      candidates,
      failure_findings: scores.failure_findings.length ? scores.failure_findings : manifest.failure_findings
    },
    selectedTransition,
    selectedVisual
  };
}

async function loadRound2Data(): Promise<Round2Data> {
  const [manifestResponse, runsResponse, coverageResponse, leaderboardResponse, candidatesResponse] = await Promise.allSettled([
    fetchJson<unknown>("/api/round2/latest"),
    fetchJson<unknown>("/api/round2/runs"),
    fetchJson<unknown>("/api/round2/coverage"),
    fetchJson<unknown>("/api/round2/leaderboard"),
    fetchJson<unknown>("/api/round2/candidates")
  ]);
  if (manifestResponse.status !== "fulfilled") {
    return devRound2Data;
  }
  const manifest = normalizeRound2Manifest(manifestResponse.value);
  if (manifest.status === "artifact_missing") {
    return devRound2Data;
  }
  const runs =
    runsResponse.status === "fulfilled"
      ? asArray<unknown>((runsResponse.value as { runs?: unknown }).runs ?? runsResponse.value).map(normalizeRound2Run)
      : devRound2Data.runs;
  const coverage =
    coverageResponse.status === "fulfilled"
      ? normalizeRound2Coverage(coverageResponse.value, manifest.run_id)
      : { ...devRound2Data.coverage, run_id: manifest.run_id };
  const leaderboard =
    leaderboardResponse.status === "fulfilled"
      ? normalizeRound2Leaderboard(leaderboardResponse.value, manifest.run_id)
      : { ...devRound2Data.leaderboard, run_id: manifest.run_id };
  const candidates =
    candidatesResponse.status === "fulfilled"
      ? asArray<unknown>((candidatesResponse.value as { candidates?: unknown }).candidates ?? candidatesResponse.value).map(
          normalizeRound2Candidate
        )
      : [];
  const combinedCandidates = candidates.length ? candidates : manifest.candidates.length ? manifest.candidates : leaderboard.entries;
  const selectedCandidate = combinedCandidates.find((item) => item.integrated === false) ?? combinedCandidates[0];
  const selectedEntry = leaderboard.entries[0] ?? selectedCandidate;
  const useRound2Fallback = manifest.status === "development_fallback";
  const transitionId = String(
    (selectedEntry as Record<string, unknown> | undefined)?.transition_id ??
      (useRound2Fallback ? devRound2Data.selectedTransition?.transition_id : "") ??
      ""
  );
  const selectedTransition =
    transitionId && selectedCandidate
      ? await loadRound2Transition(
          transitionId,
          selectedCandidate.candidate_id,
          manifest.run_id,
          useRound2Fallback
        )
      : useRound2Fallback
        ? { ...devRound2Data.selectedTransition!, run_id: manifest.run_id }
        : undefined;
  const selectedVisual =
    selectedTransition?.visual_ref || devRound2Data.selectedVisual?.ref
      ? await loadRound2Visual(
          selectedTransition?.visual_ref ?? devRound2Data.selectedVisual?.ref ?? "",
          manifest.run_id,
          useRound2Fallback
        )
      : undefined;
  const selectedDependency = selectedCandidate
    ? await loadRound2Dependency(selectedCandidate.candidate_id, manifest.run_id, useRound2Fallback)
    : undefined;
  const traceCandidate = combinedCandidates.find((item) => item.candidate_id.includes("action_trace")) ?? selectedCandidate;
  const selectedActionTrace =
    traceCandidate && selectedTransition
      ? await loadRound2ActionTrace(
          traceCandidate.candidate_id,
          selectedTransition.transition_id,
          manifest.run_id,
          useRound2Fallback
        )
      : undefined;
  return {
    sourceMode: manifest.source_mode,
    manifest: {
      ...manifest,
      candidates: combinedCandidates,
      leaderboard: leaderboard.entries.length ? leaderboard.entries : manifest.leaderboard
    },
    runs,
    coverage,
    diagnostics: manifest.diagnostics,
    leaderboard: {
      ...leaderboard,
      entries: leaderboard.entries.length ? leaderboard.entries : manifest.leaderboard
    },
    candidates: combinedCandidates,
    selectedTransition,
    selectedVisual,
    selectedDependency,
    selectedActionTrace
  };
}

export async function loadWorldbenchData(): Promise<AppData> {
  try {
    const manifest = await fetchJson<WorldbenchManifest>("/api/manifest");
    const runParam = encodeURIComponent(manifest.run_id ?? "");
    const [rawResponse, snapshotResponse, crashResponse, thinkerResponse] = await Promise.allSettled([
      fetchJson<unknown>(`/api/raw-activity?run_id=${runParam}`),
      fetchJson<unknown>(`/api/field-snapshot?tick=latest&run_id=${runParam}`),
      fetchJson<unknown>(`/api/crash?run_id=${runParam}`),
      fetchJson<unknown>(`/api/thinker-runs?run_id=${runParam}`)
    ]);

    const rawActivities =
      rawResponse.status === "fulfilled" ? normalizeRawActivity(asArray<unknown>(rawResponse.value)) : devRawActivities;
    const fieldSnapshot =
      snapshotResponse.status === "fulfilled" ? normalizeFieldSnapshot(snapshotResponse.value) : devFieldSnapshot;
    const selectedActivity = rawActivities[0] ?? devRawActivities[0];

    const [traceResponse, eventsProbe] = await Promise.allSettled([
      fetchJson<unknown>(`/api/trace?activity_id=${encodeURIComponent(selectedActivity.activity_id)}&run_id=${runParam}`),
      fetch("/api/events", { headers: { Accept: "text/event-stream" }, cache: "no-store" })
    ]);
    if (eventsProbe.status === "fulfilled") {
      eventsProbe.value.body?.cancel().catch(() => undefined);
    }

    const [bakeoff, predictiveRound1, round2] = await Promise.all([loadBakeoffData(), loadPredictiveRound1Data(), loadRound2Data()]);

    return {
      sourceMode: "server",
      manifest,
      rawActivities,
      fieldSnapshot,
      trace: traceResponse.status === "fulfilled" ? normalizeTrace(traceResponse.value, selectedActivity) : devTrace,
      crash: crashResponse.status === "fulfilled" ? normalizeCrash(crashResponse.value) : devCrash,
      thinkerRuns:
        thinkerResponse.status === "fulfilled"
          ? asArray<ThinkerRun>(thinkerResponse.value)
          : devThinkerRuns,
      diagnostics: normalizeDiagnostics({
        attractor_candidates: (snapshotResponse.status === "fulfilled"
          ? (snapshotResponse.value as { attractor_candidates?: unknown }).attractor_candidates
          : undefined),
        prediction_error_hotspots: (snapshotResponse.status === "fulfilled"
          ? (snapshotResponse.value as { prediction_error_hotspots?: unknown }).prediction_error_hotspots
          : undefined),
        propagation: (snapshotResponse.status === "fulfilled"
          ? (snapshotResponse.value as { propagation_trace?: unknown }).propagation_trace
          : undefined)
      }),
      missingEvidence: Array.isArray(manifest.missing_files) ? manifest.missing_files : [],
      bakeoff,
      predictiveRound1,
      round2
    };
  } catch (error) {
    console.warn("Worldbench server unavailable; using missing-server/development fallback fixture.", error);
    return devAppData;
  }
}

export async function loadTrace(activity: RawActivity, runId: string): Promise<ActivityTrace> {
  try {
    const response = await fetchJson<unknown>(
      `/api/trace?activity_id=${encodeURIComponent(activity.activity_id)}&run_id=${encodeURIComponent(runId)}`
    );
    return normalizeTrace(response, activity);
  } catch (error) {
    console.warn("Trace endpoint unavailable; using development fallback trace.", error);
    return normalizeTrace(devTrace, activity);
  }
}

export async function loadBakeoffPrediction(
  spike: BakeoffErrorSpike,
  runId: string,
  useFallback = false
): Promise<BakeoffPredictionDetail> {
  const fallback = {
    ...devBakeoffData.selectedPrediction!,
    candidate_id: spike.candidate_id,
    display_name: spike.display_name,
    transition_id: spike.transition_id
  };
  if (useFallback) {
    return {
      ...fallback,
      status: "missing_artifact",
      run_id: runId,
      missing_files: ["server reported bakeoff artifact_missing"]
    };
  }
  try {
    const response = await fetchJson<unknown>(
      `/api/bakeoff/prediction?run_id=${encodeURIComponent(runId)}&transition_id=${encodeURIComponent(
        spike.transition_id
      )}&candidate=${encodeURIComponent(spike.candidate_id)}`
    );
    return normalizeBakeoffPrediction(response, fallback);
  } catch (error) {
    console.warn("Bakeoff prediction endpoint unavailable; using marked development fallback detail.", error);
    return fallback;
  }
}

export async function loadPredictiveRound1Transition(
  spike: PredictiveRound1ErrorSpike,
  runId: string,
  useFallback = false
): Promise<PredictiveRound1TransitionDetail> {
  const fallback = {
    ...devPredictiveRound1Data.selectedTransition!,
    candidate_id: spike.candidate_id,
    display_name: spike.display_name,
    transition_id: spike.transition_id,
    run_id: runId
  };
  if (useFallback) {
    return {
      ...fallback,
      status: "missing_artifact",
      missing_files: ["server reported Predictive Round 1 artifact_missing"]
    };
  }
  try {
    const response = await fetchJson<unknown>(
      `/api/predictive-round1/transition/${encodeURIComponent(spike.transition_id)}?run_id=${encodeURIComponent(
        runId
      )}&candidate=${encodeURIComponent(spike.candidate_id)}`
    );
    return normalizeRound1Transition(response, fallback);
  } catch (error) {
    console.warn("Predictive Round 1 transition endpoint unavailable; using development fallback detail.", error);
    return fallback;
  }
}

export async function loadPredictiveRound1Visual(
  ref: string,
  runId: string,
  useFallback = false
): Promise<PredictiveRound1VisualPreview> {
  const fallback = {
    ...devPredictiveRound1Data.selectedVisual!,
    ref,
    run_id: runId
  };
  if (!ref || useFallback) {
    return {
      ...fallback,
      status: useFallback ? "missing_artifact" : fallback.status,
      missing_files: useFallback ? ["server reported Predictive Round 1 artifact_missing"] : fallback.missing_files
    };
  }
  try {
    const response = await fetchJson<unknown>(
      `/api/predictive-round1/visual/${encodeURIComponent(ref)}?run_id=${encodeURIComponent(runId)}`
    );
    return normalizeRound1Visual(response, fallback);
  } catch (error) {
    console.warn("Predictive Round 1 visual endpoint unavailable; using development fallback visual preview.", error);
    return fallback;
  }
}

export async function loadRound2Transition(
  transitionId: string,
  candidateId: string,
  runId: string,
  useFallback = false
): Promise<Round2TransitionDetail> {
  const fallback = {
    ...devRound2Data.selectedTransition!,
    transition_id: transitionId,
    candidate_id: candidateId,
    run_id: runId
  };
  if (useFallback) {
    return {
      ...fallback,
      status: "development_fallback",
      missing_files: ["server reported Round 2 artifact_missing"]
    };
  }
  try {
    const response = await fetchJson<unknown>(
      `/api/round2/transition/${encodeURIComponent(transitionId)}?run_id=${encodeURIComponent(runId)}&candidate=${encodeURIComponent(
        candidateId
      )}`
    );
    return normalizeRound2Transition(response, fallback);
  } catch (error) {
    console.warn("Round 2 transition endpoint unavailable; using development fallback detail.", error);
    return fallback;
  }
}

export async function loadRound2Visual(
  ref: string,
  runId: string,
  useFallback = false
): Promise<Round2VisualPreview> {
  const fallback = {
    ...devRound2Data.selectedVisual!,
    ref,
    run_id: runId
  };
  if (!ref || useFallback) {
    return {
      ...fallback,
      status: "development_fallback",
      missing_files: useFallback ? ["server reported Round 2 artifact_missing"] : fallback.missing_files
    };
  }
  try {
    const response = await fetchJson<unknown>(`/api/round2/visual/${encodeURIComponent(ref)}?run_id=${encodeURIComponent(runId)}`);
    return normalizeRound2Visual(response, fallback);
  } catch (error) {
    console.warn("Round 2 visual endpoint unavailable; using development fallback visual preview.", error);
    return fallback;
  }
}

export async function loadRound2Dependency(
  candidateId: string,
  runId: string,
  useFallback = false
): Promise<Round2DependencyDetail> {
  const fallback = {
    ...devRound2Data.selectedDependency!,
    candidate_id: candidateId,
    run_id: runId
  };
  if (useFallback) {
    return {
      ...fallback,
      status: "development_fallback",
      missing_files: ["server reported Round 2 artifact_missing"]
    };
  }
  try {
    const response = await fetchJson<unknown>(`/api/round2/dependency/${encodeURIComponent(candidateId)}?run_id=${encodeURIComponent(runId)}`);
    return normalizeRound2Dependency(response, fallback);
  } catch (error) {
    console.warn("Round 2 dependency endpoint unavailable; using development fallback dependency detail.", error);
    return fallback;
  }
}

export async function loadRound2ActionTrace(
  candidateId: string,
  transitionId: string,
  runId: string,
  useFallback = false
): Promise<Round2ActionTrace> {
  const fallback = {
    ...devRound2Data.selectedActionTrace!,
    candidate_id: candidateId,
    transition_id: transitionId,
    run_id: runId
  };
  if (useFallback) {
    return {
      ...fallback,
      status: "development_fallback",
      missing_files: ["server reported Round 2 artifact_missing"]
    };
  }
  try {
    const response = await fetchJson<unknown>(
      `/api/round2/action-trace/${encodeURIComponent(candidateId)}/${encodeURIComponent(transitionId)}?run_id=${encodeURIComponent(runId)}`
    );
    return normalizeRound2ActionTrace(response, fallback);
  } catch (error) {
    console.warn("Round 2 action trace endpoint unavailable; using development fallback action trace.", error);
    return fallback;
  }
}

export function subscribeEvents(onMessage: (event: MessageEvent) => void): () => void {
  if (!("EventSource" in window)) {
    return () => undefined;
  }
  const source = new EventSource("/api/events");
  source.onmessage = onMessage;
  source.addEventListener("hello", onMessage);
  source.addEventListener("heartbeat", onMessage);
  source.onopen = () => onMessage(new MessageEvent("open", { data: "event-stream-open" }));
  source.onerror = () => {
    onMessage(new MessageEvent("error", { data: "event-stream-error" }));
  };
  return () => source.close();
}
