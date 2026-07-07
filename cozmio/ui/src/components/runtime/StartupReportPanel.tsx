import type { ReactElement } from "react";
import type {
  RuntimeAgentSurfaceReport,
  RuntimeMigrationReadiness,
  RuntimeMigrationUnitReport,
  RuntimeServiceReport,
  RuntimeStartupReport,
} from "@/contracts/runtime";

interface StartupReportPanelProps {
  report: RuntimeStartupReport | null;
  loading: boolean;
  error: string | null;
}

const readinessLabels: Record<RuntimeMigrationReadiness, string> = {
  active_rust: "active Rust",
  reference_only: "reference only",
  workspace_placeholder: "placeholder",
  deprecated_source_path: "deprecated path",
};

function stateClass(state: string): string {
  if (state.startsWith("failed")) return "text-danger";
  if (state === "running") return "text-success";
  return "text-fg-tertiary";
}

function readinessClass(readiness: RuntimeMigrationReadiness): string {
  if (readiness === "active_rust") return "text-success";
  if (readiness === "workspace_placeholder") return "text-warning";
  if (readiness === "deprecated_source_path") return "text-danger";
  return "text-fg-tertiary";
}

export function StartupReportPanel({
  report,
  loading,
  error,
}: StartupReportPanelProps): ReactElement {
  if (loading && !report) {
    return (
      <div className="rounded-radius-sm border border-border bg-surface px-3 py-2 text-sm text-fg-tertiary">
        Loading startup report
      </div>
    );
  }

  if (error) {
    return (
      <div className="rounded-radius-sm border border-danger/40 bg-danger/10 px-3 py-2 text-sm text-danger">
        {error}
      </div>
    );
  }

  if (!report) {
    return (
      <div className="rounded-radius-sm border border-dashed border-border px-3 py-2 text-sm text-fg-tertiary">
        Startup report unavailable
      </div>
    );
  }

  const runningCount = report.services.filter(
    (service) => service.state === "running",
  ).length;
  const failedCount = report.services.filter((service) =>
    service.state.startsWith("failed"),
  ).length;

  return (
    <div className="space-y-3">
      <div className="grid gap-2 sm:grid-cols-3">
        <Metric label="App" value={report.app_running_state} />
        <Metric label="Services" value={`${runningCount}/${report.services.length}`} />
        <Metric label="Failed" value={String(failedCount)} danger={failedCount > 0} />
      </div>
      <div className="grid gap-3 xl:grid-cols-[minmax(0,1.1fr)_minmax(0,1fr)]">
        <ServiceList services={report.services} />
        <AgentSurfaceList surfaces={report.agent_surfaces} />
      </div>
      <MigrationList units={report.migration_units} />
    </div>
  );
}

function Metric({
  label,
  value,
  danger = false,
}: {
  label: string;
  value: string;
  danger?: boolean;
}): ReactElement {
  return (
    <div className="rounded-radius-sm border border-border bg-surface px-3 py-2">
      <div className="text-xs text-fg-tertiary">{label}</div>
      <div className={`text-sm font-semibold ${danger ? "text-danger" : "text-fg"}`}>
        {value}
      </div>
    </div>
  );
}

function ServiceList({
  services,
}: {
  services: RuntimeServiceReport[];
}): ReactElement {
  return (
    <section className="rounded-radius-sm border border-border bg-surface">
      <div className="border-b border-border px-3 py-2 text-sm font-semibold text-fg">
        Startup Services
      </div>
      <div className="divide-y divide-border">
        {services.map((service) => (
          <div key={service.name} className="px-3 py-2">
            <div className="flex items-center justify-between gap-3">
              <span className="text-sm font-medium text-fg">{service.name}</span>
              <span className={`text-xs ${stateClass(service.state)}`}>
                {service.state}
              </span>
            </div>
            <div className="mt-1 text-xs text-fg-tertiary">{service.effect}</div>
            {service.waits_for_running && (
              <div className="mt-1 text-xs text-warning">waits for Running</div>
            )}
          </div>
        ))}
      </div>
    </section>
  );
}

function AgentSurfaceList({
  surfaces,
}: {
  surfaces: RuntimeAgentSurfaceReport[];
}): ReactElement {
  return (
    <section className="rounded-radius-sm border border-border bg-surface">
      <div className="border-b border-border px-3 py-2 text-sm font-semibold text-fg">
        Agent Surfaces
      </div>
      <div className="divide-y divide-border">
        {surfaces.map((surface) => (
          <div key={surface.id} className="px-3 py-2">
            <div className="flex items-center justify-between gap-3">
              <span className="text-sm font-medium text-fg">{surface.label}</span>
              <span className={`text-xs ${stateClass(surface.service_state ?? "")}`}>
                {surface.service_state ?? "on demand"}
              </span>
            </div>
            <div className="mt-1 text-xs text-fg-tertiary">{surface.start_mode}</div>
            <div className="mt-1 text-xs text-fg-tertiary">{surface.context_entry}</div>
          </div>
        ))}
      </div>
    </section>
  );
}

function MigrationList({
  units,
}: {
  units: RuntimeMigrationUnitReport[];
}): ReactElement {
  return (
    <section className="rounded-radius-sm border border-border bg-surface">
      <div className="border-b border-border px-3 py-2 text-sm font-semibold text-fg">
        Migration Units
      </div>
      <div className="grid gap-px bg-border md:grid-cols-2 xl:grid-cols-3">
        {units.map((unit) => (
          <div key={unit.id} className="bg-surface px-3 py-2">
            <div className="flex items-center justify-between gap-3">
              <span className="text-sm font-medium text-fg">{unit.path}</span>
              <span className={`text-xs ${readinessClass(unit.readiness)}`}>
                {readinessLabels[unit.readiness]}
              </span>
            </div>
            <div className="mt-1 text-xs text-fg-tertiary">{unit.wiring}</div>
            <div className="mt-1 text-xs text-fg-tertiary">
              exists: {unit.exists_in_source_tree ? "yes" : "no"}
            </div>
          </div>
        ))}
      </div>
    </section>
  );
}
