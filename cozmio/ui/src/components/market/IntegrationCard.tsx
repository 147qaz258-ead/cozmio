/**
 * IntegrationCard — Single integration card with status indicator and actions.
 *
 * Shows the integration name, icon, description, current status, and
 * provides activate/deactivate/configure buttons.
 */

import type { ReactElement } from "react";
import { useState } from "react";
import { Globe, Power, PowerOff, Settings, AlertCircle, CheckCircle2, MinusCircle } from "lucide-react";
import type { IntegrationInfo, IntegrationState } from "@/hooks/useIntegrationStatus";
import { ConfigForm } from "./ConfigForm";

interface IntegrationCardProps {
  info: IntegrationInfo;
  onActivate: (name: string) => Promise<IntegrationState>;
  onDeactivate: (name: string) => Promise<IntegrationState>;
  onConfigure: (name: string, config: Record<string, string>) => Promise<IntegrationState>;
}

function statusIcon(status: IntegrationInfo["state"]["status"]): ReactElement {
  if (status === "active") return <CheckCircle2 className="h-4 w-4 text-success" />;
  if (status === "inactive") return <MinusCircle className="h-4 w-4 text-warning" />;
  if (status === "unconfigured") return <MinusCircle className="h-4 w-4 text-fg-muted" />;
  if (typeof status === "object" && "error" in status) return <AlertCircle className="h-4 w-4 text-danger" />;
  return <MinusCircle className="h-4 w-4 text-fg-muted" />;
}

export function IntegrationCard({ info, onActivate, onDeactivate, onConfigure }: IntegrationCardProps): ReactElement {
  const [showConfig, setShowConfig] = useState(false);
  const { manifest, state } = info;
  const isActive = state.status === "active";
  const isError = typeof state.status === "object" && "error" in state.status;

  const Icon = manifest.icon ? Globe : Globe; // Could map icon names to lucide icons

  return (
    <div className="rounded-[var(--radius-md)] border border-border bg-surface p-4 transition-colors hover:border-warm-400">
      <div className="flex items-start gap-3">
        <div className={`flex h-10 w-10 shrink-0 items-center justify-center rounded-[var(--radius-sm)] ${isActive ? "bg-primary/10" : "bg-warm-100"}`}>
          <Icon className={`h-5 w-5 ${isActive ? "text-primary" : "text-fg-muted"}`} />
        </div>
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-2">
            <span className="text-sm font-semibold text-fg">{manifest.display_name}</span>
            {statusIcon(state.status)}
          </div>
          <p className="mt-0.5 text-xs text-fg-secondary">{manifest.description}</p>
          {isError && state.error && (
            <p className="mt-1 text-xs text-danger">{state.error}</p>
          )}
        </div>
      </div>

      {/* Action buttons */}
      <div className="mt-3 flex items-center gap-2">
        {isActive ? (
          <button
            onClick={() => onDeactivate(manifest.name)}
            className="flex items-center gap-1 rounded-[var(--radius-sm)] border border-border px-3 py-1.5 text-xs font-medium text-fg-secondary hover:bg-warm-200 hover:border-warm-400 transition-colors"
          >
            <PowerOff className="h-3.5 w-3.5" />
            停用
          </button>
        ) : (
          <button
            onClick={() => onActivate(manifest.name)}
            className="flex items-center gap-1 rounded-[var(--radius-sm)] bg-primary px-3 py-1.5 text-xs font-medium text-white hover:bg-primary-hover transition-colors"
          >
            <Power className="h-3.5 w-3.5" />
            激活
          </button>
        )}
        <button
          onClick={() => setShowConfig(true)}
          className="flex items-center gap-1 rounded-[var(--radius-sm)] border border-border px-3 py-1.5 text-xs font-medium text-fg-secondary hover:bg-warm-200 hover:border-warm-400 transition-colors"
        >
          <Settings className="h-3.5 w-3.5" />
          配置
        </button>
      </div>

      {/* Config dialog */}
      {showConfig && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-warm-900/30" onClick={() => setShowConfig(false)}>
          <div className="w-full max-w-md rounded-[var(--radius-xl)] border border-border bg-surface p-6 shadow-xl" onClick={(e) => e.stopPropagation()}>
            <h3 className="mb-4 text-lg font-semibold text-fg">
              配置 {manifest.display_name}
            </h3>
            <ConfigForm
              fields={manifest.config_schema}
              onSubmit={(config) => {
                onConfigure(manifest.name, config);
                setShowConfig(false);
              }}
              onCancel={() => setShowConfig(false)}
            />
          </div>
        </div>
      )}
    </div>
  );
}
