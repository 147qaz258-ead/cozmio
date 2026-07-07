import type { ReactElement } from "react";
import type { RuntimeCapability } from "@/contracts/runtime";

interface ActionRendererProps {
  capability: RuntimeCapability | null;
  onAction?: (actionId: string) => void;
}

export function ActionRenderer({
  capability,
  onAction,
}: ActionRendererProps): ReactElement | null {
  if (!capability || capability.action_refs.length === 0) {
    return null;
  }

  return (
    <div className="flex flex-wrap gap-2">
      {capability.action_refs.map((action) => (
        <button
          key={action}
          type="button"
          className="rounded-radius-sm border border-border bg-surface px-3 py-1.5 text-xs font-medium text-fg-secondary transition-colors hover:bg-warm-200 hover:text-fg"
          onClick={() => onAction?.(action)}
        >
          {action}
        </button>
      ))}
    </div>
  );
}
