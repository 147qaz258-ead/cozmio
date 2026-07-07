import type { ReactElement } from "react";
import { useState } from "react";
import { RefreshCw } from "lucide-react";
import { useWakeMonitor } from "@/hooks";
import { WakeDecisionTrace } from "./WakeDecisionTrace";
import { WakeEventList, type WakeFilter } from "./WakeEventList";
import { WakeMetricsRail } from "./WakeMetricsRail";

export function WakeMonitorPanel(): ReactElement {
  const wake = useWakeMonitor();
  const [filter, setFilter] = useState<WakeFilter>("all");

  return (
    <div className="flex h-full min-h-0">
      <WakeEventList
        records={wake.records}
        selectedEventId={wake.selectedEventId}
        filter={filter}
        onFilterChange={setFilter}
        onSelect={(eventId) => {
          void wake.selectEvent(eventId);
        }}
      />

      <section className="flex min-w-0 flex-1 flex-col overflow-hidden">
        <div className="border-b border-border px-5 py-4">
          <div className="flex items-center justify-between gap-4">
            <div>
              <h1 className="text-xl font-semibold text-fg">Wake Monitor</h1>
              <p className="text-sm text-fg-tertiary">
                Evidence Event {"->"} WakeDecision {"->"} observation artifact
              </p>
            </div>
            <button
              type="button"
              className="flex items-center gap-2 rounded-radius-sm border border-border bg-surface px-3 py-2 text-sm text-fg-secondary transition-colors hover:bg-warm-200 hover:text-fg"
              onClick={() => {
                void wake.reload();
              }}
            >
              <RefreshCw className={`h-4 w-4 ${wake.loading ? "animate-spin" : ""}`} />
              <span>刷新</span>
            </button>
          </div>
          {wake.error && (
            <div className="mt-3 rounded-radius-sm border border-warning/40 bg-warning/10 px-3 py-2 text-xs text-fg-secondary">
              {wake.error}
            </div>
          )}
        </div>

        <div className="min-h-0 flex-1 overflow-y-auto px-5 py-4">
          <WakeDecisionTrace record={wake.detail} />
        </div>
      </section>

      <WakeMetricsRail metrics={wake.metrics} source={wake.source} />
    </div>
  );
}
