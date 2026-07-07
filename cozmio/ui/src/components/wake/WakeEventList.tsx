import type { ReactElement } from "react";
import type { WakeObservationRecord } from "@/contracts/wake";

type WakeFilter = "all" | "surface" | "null" | "prepare";

interface WakeEventListProps {
  records: WakeObservationRecord[];
  selectedEventId: string | null;
  filter: WakeFilter;
  onFilterChange: (filter: WakeFilter) => void;
  onSelect: (eventId: string) => void;
}

const FILTERS: readonly WakeFilter[] = ["all", "surface", "null", "prepare"];

function decisionClass(decisionType: string | null | undefined): string {
  if (decisionType === "surface") return "bg-primary/15 text-primary";
  if (decisionType === "null") return "bg-fg-tertiary/15 text-fg-tertiary";
  if (decisionType === "prepare") return "bg-warning/20 text-warning";
  return "bg-warm-300 text-fg-secondary";
}

function filterLabel(filter: WakeFilter): string {
  if (filter === "all") return "全部";
  if (filter === "surface") return "Surface";
  if (filter === "null") return "Null";
  return "Prepare";
}

function shortTime(value: string | null | undefined): string {
  if (!value) return "";
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  return date.toLocaleTimeString();
}

export type { WakeFilter };

export function WakeEventList({
  records,
  selectedEventId,
  filter,
  onFilterChange,
  onSelect,
}: WakeEventListProps): ReactElement {
  const visibleRecords = records.filter(
    (record) => filter === "all" || record.decision_type === filter,
  );

  return (
    <aside className="w-[320px] shrink-0 border-r border-border bg-warm-100">
      <div className="border-b border-border px-4 py-3">
        <div className="text-sm font-semibold text-fg">Wake Events</div>
        <div className="mt-2 grid grid-cols-4 gap-1">
          {FILTERS.map((item) => (
            <button
              key={item}
              type="button"
              className={`rounded-radius-sm px-2 py-1 text-xs transition-colors ${
                filter === item
                  ? "bg-warm-300 text-fg"
                  : "text-fg-tertiary hover:bg-warm-200 hover:text-fg"
              }`}
              onClick={() => onFilterChange(item)}
            >
              {filterLabel(item)}
            </button>
          ))}
        </div>
      </div>
      <div className="h-full overflow-y-auto p-2">
        {visibleRecords.length === 0 ? (
          <div className="rounded-radius-sm border border-dashed border-border px-3 py-3 text-sm text-fg-tertiary">
            没有匹配的 Wake 记录
          </div>
        ) : (
          <div className="space-y-1">
            {visibleRecords.map((record) => {
              const active = record.event_id === selectedEventId;
              return (
                <button
                  key={record.event_id}
                  type="button"
                  data-wake-event-row="1"
                  className={`w-full rounded-radius-sm px-3 py-2 text-left transition-colors ${
                    active
                      ? "bg-warm-300 text-fg"
                      : "text-fg-secondary hover:bg-warm-200 hover:text-fg"
                  }`}
                  onClick={() => onSelect(record.event_id)}
                >
                  <div className="flex items-center gap-2">
                    <span
                      className={`shrink-0 rounded-px px-1.5 py-0.5 text-[11px] font-medium ${decisionClass(record.decision_type)}`}
                    >
                      {record.decision_type ?? "unknown"}
                    </span>
                    <span className="truncate text-xs font-medium">
                      {record.winner_anchor_id ?? "unknown"}
                    </span>
                    <span className="ml-auto shrink-0 text-[11px] text-fg-tertiary">
                      {shortTime(record.captured_at)}
                    </span>
                  </div>
                  <div className="mt-1 line-clamp-2 text-xs text-fg-tertiary">
                    {record.raw_text_snippet ?? record.event_id}
                  </div>
                </button>
              );
            })}
          </div>
        )}
      </div>
    </aside>
  );
}
