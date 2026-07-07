export type RuntimeCapabilityStatus = "available" | "unavailable" | "deprecated";

export interface RuntimeDataProbe {
  id: string;
  path: string;
  exists: boolean;
  kind: string;
  length_bytes?: number | null;
  child_count?: number | null;
  last_write_at?: string | null;
}

export interface RuntimeCapability {
  id: string;
  label: string;
  provider: string;
  status: RuntimeCapabilityStatus;
  command_refs: string[];
  session_kind?: string | null;
  event_kinds: string[];
  artifact_kinds: string[];
  action_refs: string[];
  data_probe_refs: string[];
}

export interface RuntimeCapabilityManifest {
  contract_version: number;
  generated_at: string;
  data_root: string;
  capabilities: RuntimeCapability[];
  data_probes: RuntimeDataProbe[];
}

export interface RuntimeServiceReport {
  name: string;
  critical: boolean;
  state: string;
  waits_for_running: boolean;
  effect: string;
  data_refs: string[];
}

export interface RuntimeAgentSurfaceReport {
  id: string;
  label: string;
  start_mode: string;
  service_ref?: string | null;
  service_state?: string | null;
  context_entry: string;
  tool_entry: string;
  data_refs: string[];
  notes: string;
}

export type RuntimeMigrationReadiness =
  | "active_rust"
  | "reference_only"
  | "workspace_placeholder"
  | "deprecated_source_path";

export interface RuntimeMigrationUnitReport {
  id: string;
  path: string;
  exists_in_source_tree: boolean;
  readiness: RuntimeMigrationReadiness;
  wiring: string;
  next_action: string;
}

export interface RuntimeStartupReport {
  contract_version: number;
  generated_at: string;
  app_running_state: string;
  data_root: string;
  services: RuntimeServiceReport[];
  agent_surfaces: RuntimeAgentSurfaceReport[];
  migration_units: RuntimeMigrationUnitReport[];
}

export interface RuntimeSessionSummary {
  session_id: string;
  capability_id: string;
  provider: string;
  created_at?: string | null;
  updated_at?: string | null;
  status: string;
  title: string;
  event_count: number;
  artifact_count: number;
  last_event_id?: string | null;
  path: string;
}

export interface RuntimeRunSummary {
  run_id: string;
  path: string;
  event_count: number;
  artifact_count: number;
  first_event_at?: string | null;
  last_event_at?: string | null;
  terminal_status?: string | null;
}

export interface RuntimeSessionDetail {
  summary: RuntimeSessionSummary;
  runs: RuntimeRunSummary[];
}

export interface RuntimeArtifactSummary {
  artifact_id: string;
  session_id: string;
  run_id: string;
  kind: string;
  mime: string;
  title: string;
  created_at?: string | null;
  path: string;
  size_bytes: number;
}

export interface RuntimeArtifact {
  summary: RuntimeArtifactSummary;
  text_preview?: string | null;
}

export interface RuntimeEvent {
  seq: number;
  timestamp_ms: number;
  timestamp: string;
  session_id: string;
  run_id: string;
  turn_id: string;
  actor: string;
  kind: string;
  status: string;
  payload_ref?: Record<string, unknown> | null;
  source_ref?: Record<string, unknown> | null;
}

export interface RuntimeEventPage {
  events: RuntimeEvent[];
  next_seq: number | null;
  truncated: boolean;
}
