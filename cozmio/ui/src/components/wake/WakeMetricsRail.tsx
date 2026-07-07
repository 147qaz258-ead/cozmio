import type { ReactElement } from "react";
import type { WakeMonitorMetrics } from "@/contracts/wake";

interface WakeMetricsRailProps {
  metrics: WakeMonitorMetrics | null;
  source: "tauri" | "fixture";
}

function summaryValue(metrics: WakeMonitorMetrics | null, key: string): string {
  const value = metrics?.summary[key];
  if (value === null || value === undefined) return "0";
  if (typeof value === "number") return Number.isInteger(value) ? String(value) : value.toFixed(2);
  return String(value);
}

function MetricItem({ label, value }: { label: string; value: string }): ReactElement {
  return (
    <div data-wake-metric="1" className="rounded-radius-sm border border-border bg-surface px-3 py-2">
      <div className="text-[11px] text-fg-tertiary">{label}</div>
      <div className="mt-1 text-lg font-semibold text-fg">{value}</div>
    </div>
  );
}

function ArtifactLine({
  label,
  path,
  exists,
}: {
  label: string;
  path: string;
  exists: boolean;
}): ReactElement {
  return (
    <div className="border-b border-border/60 py-2 last:border-0">
      <div className="flex items-center justify-between gap-2">
        <span className="text-xs font-medium text-fg">{label}</span>
        <span className={exists ? "text-xs text-success" : "text-xs text-danger"}>
          {exists ? "exists" : "missing"}
        </span>
      </div>
      <div className="mt-1 break-all text-[11px] text-fg-tertiary">{path}</div>
    </div>
  );
}

export function WakeMetricsRail({ metrics, source }: WakeMetricsRailProps): ReactElement {
  return (
    <aside className="w-[320px] shrink-0 border-l border-border bg-warm-100">
      <div className="border-b border-border px-4 py-3">
        <div className="text-sm font-semibold text-fg">Metrics</div>
        <div className="mt-1 text-xs text-fg-tertiary">
          source: {source}
        </div>
      </div>
      <div className="h-full overflow-y-auto p-3">
        <div className="grid grid-cols-2 gap-2">
          <MetricItem label="processed" value={summaryValue(metrics, "real_events_processed")} />
          <MetricItem label="surface" value={summaryValue(metrics, "surface_decisions")} />
          <MetricItem label="null" value={summaryValue(metrics, "null_decisions")} />
          <MetricItem label="prepare" value={summaryValue(metrics, "prepare_decisions")} />
          <MetricItem label="errors" value={summaryValue(metrics, "errors")} />
          <MetricItem label="dangling" value={summaryValue(metrics, "dangling_refs")} />
          <MetricItem label="p95 ms" value={summaryValue(metrics, "p95_latency_ms")} />
          <MetricItem label="records" value={summaryValue(metrics, "records")} />
        </div>

        {metrics && (
          <div className="mt-4 rounded-radius-sm border border-border bg-surface px-3 py-1">
            <ArtifactLine
              label="wake_decisions"
              path={metrics.wake_decisions.path}
              exists={metrics.wake_decisions.exists}
            />
            <ArtifactLine
              label="shadow_metrics"
              path={metrics.shadow_metrics.path}
              exists={metrics.shadow_metrics.exists}
            />
            <ArtifactLine
              label="observer_metrics"
              path={metrics.wake_observer_metrics.path}
              exists={metrics.wake_observer_metrics.exists}
            />
          </div>
        )}
      </div>
    </aside>
  );
}
