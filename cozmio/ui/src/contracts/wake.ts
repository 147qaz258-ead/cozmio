export type WakeDecisionType = "null" | "prepare" | "surface" | string;

export interface WakeObservationRecord {
  schema_version?: string | null;
  event_id: string;
  decision_id?: string | null;
  evidence_kind?: string | null;
  source?: string | null;
  captured_at?: string | null;
  raw_text_snippet?: string | null;
  winner_anchor_id?: string | null;
  decision_type?: WakeDecisionType | null;
  ranked_anchor_ids: string[];
  null_anchor_position?: number | null;
  reason_text?: string | null;
  surface_message?: string | null;
  evidence_refs: string[];
  artifact_refs: Record<string, string>;
  created_at?: string | null;
  latency_ms?: number | null;
}

export interface WakeArtifactStatus {
  path: string;
  exists: boolean;
  size_bytes?: number | null;
  modified_at?: string | null;
  parse_error?: string | null;
}

export interface WakeMonitorMetrics {
  generated_at: string;
  artifact_root: string;
  artifact_root_exists: boolean;
  shadow_log: WakeArtifactStatus;
  wake_decisions: WakeArtifactStatus;
  shadow_metrics: WakeArtifactStatus;
  wake_observer_metrics: WakeArtifactStatus;
  summary: Record<string, unknown>;
}

export interface WakeMonitorFixture {
  records: WakeObservationRecord[];
  metrics: WakeMonitorMetrics;
}
