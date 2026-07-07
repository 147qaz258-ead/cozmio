export type DataSourceMode = "server" | "missing-server/development fallback" | "development_fallback";
export type FieldMode =
  | "energy"
  | "activation"
  | "prediction_error"
  | "stability"
  | "drift"
  | "propagation"
  | "attractor"
  | "crash";

export interface WorldbenchManifest {
  run_id: string;
  artifact_root?: string;
  created_at?: string;
  field_cells?: number;
  tick_count?: number;
  renderer_config_ref?: string;
  raw_activity_log_ref?: string;
  field_snapshot_index?: Record<string, string> | string[];
  terrain_snapshot_index?: Record<string, string> | string[];
  crash_artifact_index?: CrashRecord[];
  recovery_marker_index?: RecoveryRecord[];
  missing_files?: string[];
}

export interface RawActivity {
  activity_id: string;
  source_ref: string;
  timestamp: string;
  source_type: string;
  raw_payload: unknown;
  arrival_order: number;
  injection_status: string;
  encoder_status: string;
  disturbance_id?: string;
  backlog_position?: number;
  error_marker?: string;
}

export interface FieldSnapshot {
  tick: number;
  cells: number;
  energy: number[];
  activation: number[];
  prediction_error: number[];
  stability: number[];
  context_persistence?: number[];
  drift: number[];
  propagation?: number[];
  attractor_candidate_cells?: number[];
  crash_marker_cells?: number[];
  last_disturbance_refs?: string[];
}

export interface TraceSection {
  title: string;
  status: "present" | "missing" | "failure";
  artifact_ref?: string;
  body: unknown;
}

export interface ActivityTrace {
  activity_id: string;
  raw_activity: TraceSection;
  activity_signal: TraceSection;
  encoder_result: TraceSection;
  projection_fusion_trace: TraceSection;
  disturbance_vector: TraceSection;
  world_inject: TraceSection;
  field_delta: TraceSection;
  propagation_trace: TraceSection;
  terrain_snapshot: TraceSection;
  thinker_impact: TraceSection;
}

export interface CrashRecord {
  failure_id: string;
  run_id: string;
  tick: number;
  affected_artifact_refs: string[];
  last_10_disturbances: string[];
  last_100_tick_snapshot_refs: string[];
  restart_count: number;
  recovery_marker_id?: string;
  replay_entry?: string;
}

export interface RecoveryRecord {
  marker_id: string;
  tick: number;
  field_snapshot_ref: string;
}

export interface ThinkerRun {
  run_id: string;
  terrain_snapshot_ref: string;
  condition_a_prompt: string;
  condition_a_output: string;
  condition_b_prompt: string;
  condition_b_output: string;
  hypothesis_disturbance_id?: string;
  write_back_field_delta?: unknown;
  conclusion?: string;
  provenance?: unknown;
}

export interface Diagnostics {
  attractor_candidates: Array<{
    candidate_id: string;
    trajectory_variance: number | string;
    convergence_window: string;
    supporting_ticks: number[];
    failure_reason?: string;
  }>;
  prediction_error_hotspots: Array<{
    cell_id: number;
    tick: number;
    value: number;
    evidence_ref?: string;
  }>;
  propagation: Array<{
    disturbance_id: string;
    affected_cells: number[];
    radius: number;
    tick_range: string;
  }>;
}

export interface BakeoffManifest {
  status: "present" | "partial" | "artifact_missing" | "development_fallback";
  run_id: string;
  artifact_root?: string;
  source_mode?: DataSourceMode;
  created_at?: string;
  candidate_count?: number;
  artifact_completeness: ArtifactCompletenessItem[];
  missing_files: string[];
  detail?: string;
}

export interface ArtifactCompletenessItem {
  label: string;
  ref: string;
  status: "present" | "missing" | string;
}

export interface BakeoffLeaderboardEntry {
  candidate_id: string;
  display_name: string;
  status: string;
  primary_error?: number | null;
  rollout_error?: number | null;
  artifact_completeness?: unknown;
  runtime_cost?: unknown;
  friction?: unknown;
}

export interface BakeoffCandidate extends BakeoffLeaderboardEntry {
  fit_report?: unknown;
  score?: unknown;
  failure?: unknown;
  artifact_refs?: Record<string, string | null>;
}

export interface BakeoffErrorSpike {
  transition_id: string;
  candidate_id: string;
  display_name: string;
  tick?: number | string;
  error: number;
  source_ref?: string;
  channel_errors?: unknown;
  artifact_ref?: string;
}

export interface BakeoffPredictionDetail {
  status: "present" | "missing_artifact" | "development_fallback";
  run_id: string;
  candidate_id: string;
  display_name: string;
  transition_id: string;
  raw_activity?: unknown;
  candidate_input?: unknown;
  predicted_state?: unknown;
  actual_state_t1?: unknown;
  error_decomposition?: unknown;
  source_refs?: unknown;
  candidate_diagnostics?: unknown;
  artifact_refs?: Record<string, string | null>;
  missing_files?: string[];
}

export interface BakeoffData {
  sourceMode: DataSourceMode;
  manifest: BakeoffManifest;
  leaderboard: BakeoffLeaderboardEntry[];
  candidates: BakeoffCandidate[];
  errorSpikes: BakeoffErrorSpike[];
  selectedPrediction?: BakeoffPredictionDetail;
}

export interface PredictiveRound1RunSummary {
  run_id: string;
  artifact_root?: string;
  created_at?: string;
  status: "present" | "partial" | "artifact_missing" | "development_fallback" | string;
  missing_files?: string[];
}

export interface PredictiveRound1Candidate {
  candidate_id: string;
  display_name: string;
  status: string;
  one_step_error?: number | null;
  five_step_error?: number | null;
  changed_transition_error?: number | null;
  copy_rate?: number | null;
  learned_dynamics?: unknown;
}

export interface PredictiveRound1Manifest {
  status: "present" | "partial" | "artifact_missing" | "development_fallback";
  run_id: string;
  artifact_root?: string;
  source_mode?: DataSourceMode;
  created_at?: string;
  candidate_count?: number;
  run_manifest?: unknown;
  dataset_manifest?: unknown;
  scores?: unknown;
  candidates: PredictiveRound1Candidate[];
  strata_summary: PredictiveRound1Stratum[];
  failure_findings: PredictiveRound1Finding[];
  thinker_gate: PredictiveRound1ThinkerGate;
  artifact_completeness: ArtifactCompletenessItem[];
  missing_files: string[];
  detail?: string;
}

export interface PredictiveRound1SourceCoverage {
  status: "present" | "missing_artifact" | "artifact_missing" | "development_fallback" | string;
  run_id: string;
  artifact_root?: string;
  source_inventory?: unknown;
  coverage_report?: unknown;
  projection_freshness?: unknown;
  visual_sidecars: unknown[];
  visual_ref_count: number;
  missing_files: string[];
}

export interface PredictiveRound1Stratum {
  stratum: string;
  candidate_id?: string;
  winner_candidate_id?: string;
  status?: string;
  sample_count?: number | null;
  one_step_error?: number | null;
  five_step_error?: number | null;
  improvement_vs_persistence?: number | null;
  copy_rate?: number | null;
  [key: string]: unknown;
}

export interface PredictiveRound1ErrorSpike {
  transition_id: string;
  candidate_id: string;
  display_name: string;
  timestamp_ms?: number | string;
  error: number;
  stratum?: string;
  visual_ref?: string;
  artifact_ref?: string;
}

export interface PredictiveRound1Finding {
  finding_id?: string;
  severity?: string;
  title?: string;
  status?: string;
  detail?: string;
  evidence_ref?: string;
  [key: string]: unknown;
}

export interface PredictiveRound1ThinkerGate {
  locked: boolean;
  reason: string;
  raw?: unknown;
}

export interface PredictiveRound1Scores {
  status: "present" | "missing_artifact" | "artifact_missing" | "development_fallback" | string;
  run_id: string;
  strata_scores?: unknown;
  winner_by_stratum?: unknown;
  scores?: unknown;
  candidates: PredictiveRound1Candidate[];
  learning_curves?: unknown;
  failure_findings: PredictiveRound1Finding[];
  error_spikes: PredictiveRound1ErrorSpike[];
  missing_files: string[];
}

export interface PredictiveRound1TransitionDetail {
  status: "present" | "missing_artifact" | "development_fallback";
  run_id: string;
  transition_id: string;
  candidate_id?: string | null;
  display_name?: string;
  transition?: unknown;
  candidate_input?: unknown;
  prediction?: unknown;
  actual_observation_t1?: unknown;
  actual_state_t1?: unknown;
  predicted_observation_features_t1?: unknown;
  predicted_state_t1?: unknown;
  error_decomposition?: unknown;
  candidate_diagnostics?: unknown;
  source_refs?: unknown;
  visual_ref?: string | null;
  artifact_refs?: Record<string, string | null>;
  missing_files?: string[];
}

export interface PredictiveRound1VisualPreview {
  status: "present" | "missing_artifact" | "development_fallback";
  run_id: string;
  ref: string;
  sidecar?: unknown;
  content_type?: string;
  data_url?: string | null;
  read_guard?: string;
  missing_files?: string[];
}

export interface PredictiveRound1Data {
  sourceMode: DataSourceMode;
  manifest: PredictiveRound1Manifest;
  runs: PredictiveRound1RunSummary[];
  sourceCoverage: PredictiveRound1SourceCoverage;
  scores: PredictiveRound1Scores;
  selectedTransition?: PredictiveRound1TransitionDetail;
  selectedVisual?: PredictiveRound1VisualPreview;
}

export interface Round2RunSummary {
  run_id: string;
  artifact_root?: string;
  generated_at?: string;
  status: "present" | "partial" | "artifact_missing" | "development_fallback" | string;
  missing_files?: string[];
}

export interface Round2Candidate {
  candidate_id: string;
  display_name: string;
  status: string;
  dependency_status: string;
  integrated: boolean;
  eventful_primary_score?: number | null;
  selected_stratum_score?: number | null;
  one_step_error?: number | null;
  five_step_error?: number | null;
  artifact_refs?: Record<string, string | null>;
  [key: string]: unknown;
}

export interface Round2Finding {
  finding_id?: string;
  severity?: string;
  title?: string;
  status?: string;
  detail?: string;
  evidence_ref?: string;
  [key: string]: unknown;
}

export interface Round2Diagnostics {
  status?: string;
  run_id?: string;
  persistence_trap?: unknown;
  evaluation_vector_schema?: unknown;
  metric_variant_scores?: unknown;
  per_feature_error_by_candidate?: unknown;
  candidate_value_diff_summary?: unknown;
  artifact_refs?: Record<string, string | null>;
  missing_files?: string[];
  [key: string]: unknown;
}

export interface Round2Manifest {
  status: "present" | "partial" | "artifact_missing" | "development_fallback";
  run_id: string;
  artifact_root?: string;
  source_mode: DataSourceMode;
  generated_at?: string;
  verifier_status: string;
  predictive_gate_status: string;
  thinker_gate: { locked: boolean; reason: string; raw?: unknown };
  llm_calls_made: number;
  coverage_insufficient: boolean;
  candidates: Round2Candidate[];
  leaderboard: Round2Candidate[];
  failure_findings: Round2Finding[];
  diagnostics?: Round2Diagnostics;
  artifact_refs: Record<string, string | null>;
  artifact_completeness: ArtifactCompletenessItem[];
  missing_files: string[];
  detail?: string;
}

export interface Round2Coverage {
  status: "present" | "missing_artifact" | "artifact_missing" | "development_fallback" | string;
  run_id: string;
  artifact_root?: string;
  source_inventory?: unknown;
  eventful_strata_report?: unknown;
  eventful_quota_report?: unknown;
  eventful_selection_manifest?: unknown;
  coverage_insufficient: boolean;
  artifact_refs?: Record<string, string | null>;
  missing_files: string[];
}

export interface Round2Leaderboard {
  status: "present" | "missing_artifact" | "artifact_missing" | "development_fallback" | string;
  run_id: string;
  selected_stratum: string;
  predictive_gate_status: string;
  entries: Round2Candidate[];
  strata_scores?: unknown;
  artifact_refs?: Record<string, string | null>;
  missing_files: string[];
}

export interface Round2TransitionDetail {
  status: "present" | "missing_artifact" | "development_fallback";
  run_id: string;
  transition_id: string;
  candidate_id?: string | null;
  display_name?: string;
  transition?: unknown;
  candidate_input?: unknown;
  prediction?: unknown;
  actual_observation_t1?: unknown;
  actual_state_t1?: unknown;
  predicted_observation_features_t1?: unknown;
  predicted_state_t1?: unknown;
  error_decomposition?: unknown;
  diagnostics?: unknown;
  candidate_diagnostics?: unknown;
  source_refs?: unknown;
  visual_ref?: string | null;
  artifact_refs?: Record<string, string | null>;
  missing_files?: string[];
}

export interface Round2VisualPreview {
  status: "present" | "missing_artifact" | "development_fallback";
  run_id: string;
  ref: string;
  content_type?: string;
  data_url?: string | null;
  read_guard?: string;
  missing_files?: string[];
}

export interface Round2DependencyDetail {
  status: "present" | "missing_artifact" | "development_fallback";
  run_id: string;
  candidate_id: string;
  dependency_status: string;
  integrated: boolean;
  manifest?: unknown;
  artifact_refs?: Record<string, string | null>;
  missing_files?: string[];
}

export interface Round2ActionTrace {
  status: "present" | "missing_artifact" | "development_fallback";
  run_id: string;
  candidate_id: string;
  transition_id: string;
  read_only: boolean;
  allowed_action_types: string[];
  trace?: unknown;
  artifact_refs?: Record<string, string | null>;
  missing_files?: string[];
}

export interface Round2Data {
  sourceMode: DataSourceMode;
  manifest: Round2Manifest;
  runs: Round2RunSummary[];
  coverage: Round2Coverage;
  diagnostics?: Round2Diagnostics;
  leaderboard: Round2Leaderboard;
  candidates: Round2Candidate[];
  selectedTransition?: Round2TransitionDetail;
  selectedVisual?: Round2VisualPreview;
  selectedDependency?: Round2DependencyDetail;
  selectedActionTrace?: Round2ActionTrace;
}

export interface AppData {
  sourceMode: DataSourceMode;
  manifest: WorldbenchManifest;
  rawActivities: RawActivity[];
  fieldSnapshot: FieldSnapshot;
  trace: ActivityTrace;
  crash: CrashRecord | null;
  thinkerRuns: ThinkerRun[];
  diagnostics: Diagnostics;
  missingEvidence: string[];
  bakeoff: BakeoffData;
  predictiveRound1: PredictiveRound1Data;
  round2: Round2Data;
}

declare global {
  interface Window {
    __worldbench?: {
      cellCount: number;
      sourceMode: DataSourceMode;
      viewMode?: "replay" | "bakeoff" | "round1" | "round2" | "live";
      selectedActivityId?: string;
      selectedBakeoffTransitionId?: string;
      selectedRound1TransitionId?: string;
      selectedRound1CandidateId?: string;
      selectedRound2TransitionId?: string;
      selectedRound2CandidateId?: string;
      round2VisualPreviewLoaded?: boolean;
      selectedTick?: number;
      canvasNonblank?: boolean;
      round1ChartNonempty?: boolean;
      round1VisualPreviewLoaded?: boolean;
    };
  }
}
