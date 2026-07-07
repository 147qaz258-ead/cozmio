import type { ReactElement } from "react";
import type { WakeObservationRecord } from "@/contracts/wake";

interface WakeDecisionTraceProps {
  record: WakeObservationRecord | null;
}

function TraceField({
  label,
  value,
}: {
  label: string;
  value: ReactElement | string;
}): ReactElement {
  return (
    <div data-wake-trace-field="1" className="border-b border-border/60 py-3">
      <div className="text-[11px] font-medium uppercase text-fg-tertiary">
        {label}
      </div>
      <div className="mt-1 break-words text-sm text-fg">{value}</div>
    </div>
  );
}

function decisionClass(decisionType: string | null | undefined): string {
  if (decisionType === "surface") return "border-primary/40 bg-primary/10 text-primary";
  if (decisionType === "null") return "border-fg-tertiary/30 bg-fg-tertiary/10 text-fg-secondary";
  if (decisionType === "prepare") return "border-warning/40 bg-warning/10 text-warning";
  return "border-border bg-warm-200 text-fg-secondary";
}

export function WakeDecisionTrace({ record }: WakeDecisionTraceProps): ReactElement {
  if (!record) {
    return (
      <div className="rounded-radius-sm border border-dashed border-border px-4 py-4 text-sm text-fg-tertiary">
        选择一条 Wake 事件查看证据链
      </div>
    );
  }

  return (
    <div className="min-h-0">
      <div className="mb-4 flex items-start justify-between gap-4">
        <div className="min-w-0">
          <h2 className="truncate text-lg font-semibold text-fg">
            {record.event_id}
          </h2>
          <div className="mt-1 text-xs text-fg-tertiary">
            {record.source ?? "unknown source"} · {record.captured_at ?? "unknown time"}
          </div>
        </div>
        <span
          className={`shrink-0 rounded-radius-sm border px-2.5 py-1 text-xs font-semibold ${decisionClass(record.decision_type)}`}
        >
          {record.decision_type ?? "unknown"}
        </span>
      </div>

      <div className="rounded-radius-sm border border-border bg-surface px-4 py-1">
        <TraceField label="OCR snippet" value={record.raw_text_snippet ?? ""} />
        <TraceField label="winner_anchor_id" value={record.winner_anchor_id ?? "none"} />
        <TraceField
          label="ranked_anchor_ids"
          value={
            <div className="flex flex-wrap gap-1.5">
              {record.ranked_anchor_ids.map((anchorId, index) => (
                <span
                  key={`${anchorId}-${index}`}
                  className="rounded-px bg-warm-200 px-1.5 py-0.5 text-xs text-fg-secondary"
                >
                  {index + 1}. {anchorId}
                </span>
              ))}
            </div>
          }
        />
        <TraceField
          label="null_anchor_position"
          value={record.null_anchor_position === null || record.null_anchor_position === undefined
            ? "not ranked"
            : String(record.null_anchor_position)}
        />
        <TraceField label="reason_text" value={record.reason_text ?? ""} />
        <TraceField
          label="surface_message"
          value={record.surface_message ?? "null decision: no visible surface message"}
        />
        <TraceField
          label="evidence_refs"
          value={record.evidence_refs.length > 0 ? record.evidence_refs.join(", ") : "none"}
        />
      </div>
    </div>
  );
}
