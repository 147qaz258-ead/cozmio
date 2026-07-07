import type { ReactElement } from "react";
import type { RuntimeCapability } from "@/contracts/runtime";

interface CapabilityLauncherProps {
  capabilities: RuntimeCapability[];
  activeCapabilityId: string | null;
  onSelect: (capabilityId: string) => void;
}

export function CapabilityLauncher({
  capabilities,
  activeCapabilityId,
  onSelect,
}: CapabilityLauncherProps): ReactElement {
  if (capabilities.length === 0) {
    return (
      <div className="rounded-radius-sm border border-dashed border-border px-3 py-3 text-sm text-fg-tertiary">
        No runtime capabilities reported by backend.
      </div>
    );
  }

  return (
    <div className="flex flex-wrap gap-2">
      {capabilities.map((capability) => {
        const active = capability.id === activeCapabilityId;
        return (
          <button
            key={capability.id}
            type="button"
            className={`rounded-radius-sm border px-3 py-2 text-left text-sm transition-colors ${
              active
                ? "border-primary bg-primary/10 text-fg"
                : "border-border bg-surface text-fg-secondary hover:bg-warm-200 hover:text-fg"
            }`}
            onClick={() => onSelect(capability.id)}
          >
            <span className="block font-medium">{capability.label}</span>
            <span className="block text-xs text-fg-tertiary">
              {capability.status} · {capability.provider}
            </span>
          </button>
        );
      })}
    </div>
  );
}
