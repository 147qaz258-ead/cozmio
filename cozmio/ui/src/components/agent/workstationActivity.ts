export type WorkstationForm = "browser" | "code" | "design" | "file" | "terminal" | "docs";

export interface ExecutorEvent {
  event_kind: string;
  detail?: string | null;
  adapter_id: string;
  timestamp_ms: number;
}

export interface AdapterSnapshot {
  id: string;
  name: string;
  kind: string;
  status: string;
}

export interface WorkstationActivity {
  form: WorkstationForm;
  status: "idle" | "working" | "running";
  sublabel: string;
  statusColor: string;
}

const KIND_TO_FORM: Record<string, WorkstationForm> = {
  "claude-code": "code",
  codex: "code",
  browser: "browser",
  "claude-relay": "terminal",
  observer: "file",
  model: "docs",
};

const DETAIL_RULES: Array<{ form: WorkstationForm; pattern: RegExp }> = [
  { form: "browser", pattern: /browse|fetch|web|http|url/i },
  { form: "code", pattern: /edit|write_file|code|create_file|patch/i },
  { form: "design", pattern: /design|image|screenshot|canvas|figma/i },
  { form: "file", pattern: /read|directory|list|file|glob/i },
  { form: "terminal", pattern: /bash|shell|exec|command|run/i },
  { form: "docs", pattern: /note|summarize|document/i },
];

export function inferFormFromEvents(events: ExecutorEvent[]): WorkstationForm | null {
  const ordered = [...events].sort((a, b) => b.timestamp_ms - a.timestamp_ms);
  for (const event of ordered) {
    const text = `${event.event_kind} ${event.detail ?? ""}`;
    for (const rule of DETAIL_RULES) {
      if (rule.pattern.test(text)) return rule.form;
    }
    if (event.event_kind === "file_changed") return "file";
    if (/stdout|stderr/i.test(event.event_kind)) return "terminal";
  }
  return null;
}

export function fallbackFormForKind(kind: string): WorkstationForm {
  return KIND_TO_FORM[kind] ?? "design";
}

export function activityFromAdapter(
  adapter: AdapterSnapshot,
  events: ExecutorEvent[]
): WorkstationActivity {
  return {
    form: inferFormFromEvents(events) ?? fallbackFormForKind(adapter.kind),
    ...statusFromAdapter(adapter.status),
  };
}

export function statusFromAdapter(
  status: string
): Omit<WorkstationActivity, "form"> {
  switch (status) {
    case "running":
      return { status: "running", sublabel: "执行中", statusColor: "#10b981" };
    case "installed":
    case "available":
      return { status: "working", sublabel: "待命中", statusColor: "#f59e0b" };
    default:
      return { status: "idle", sublabel: "离线", statusColor: "#9ca3af" };
  }
}

export function fixtureFormsCovered(): WorkstationForm[] {
  const now = Date.now();
  const fixtures: ExecutorEvent[][] = [
    [{ event_kind: "tool_call", detail: "fetch https://example.com", adapter_id: "a", timestamp_ms: now }],
    [{ event_kind: "tool_call", detail: "apply patch edit_file", adapter_id: "a", timestamp_ms: now }],
    [{ event_kind: "tool_call", detail: "inspect screenshot image", adapter_id: "a", timestamp_ms: now }],
    [{ event_kind: "tool_call", detail: "read directory list files", adapter_id: "a", timestamp_ms: now }],
    [{ event_kind: "stdout", detail: "cargo run", adapter_id: "a", timestamp_ms: now }],
    [{ event_kind: "tool_call", detail: "summarize document notes", adapter_id: "a", timestamp_ms: now }],
  ];
  return fixtures.map((events) => inferFormFromEvents(events)).filter((form): form is WorkstationForm => form !== null);
}
