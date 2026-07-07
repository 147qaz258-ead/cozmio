import type { ReactElement } from "react";
import {
  useIntervention,
  type InterventionResponse,
} from "../../hooks/useIntervention";

/**
 * InterventionToast — displays a foreground intervention notification.
 *
 * Renders when a `evaluation://foreground_intervention` event arrives.
 * Shows the intent description and three action buttons (Do / Don't / Skip)
 * plus a visible-but-disabled Mute button (v1 placeholder).
 *
 * Auto-dismisses after 30 seconds (treated as Skip).
 * Positioned bottom-right, like a notification toast.
 */
export function InterventionToast(): ReactElement | null {
  const { current, respond } = useIntervention();

  if (!current || current.responded) return null;

  const { payload } = current;

  function handleResponse(action: InterventionResponse): void {
    respond(action);
  }

  return (
    <div className="fixed bottom-4 right-4 z-50 w-80 rounded-lg border border-border bg-surface shadow-lg">
      <div className="px-4 py-3">
        <div className="mb-1 text-xs font-semibold uppercase tracking-wide text-fg-tertiary">
          Intervention
        </div>
        <p className="text-sm text-fg">{payload.intentDescription}</p>
      </div>

      <div className="flex items-center gap-2 border-t border-border px-4 py-2">
        <button
          type="button"
          className="rounded bg-success/90 px-3 py-1.5 text-xs font-medium text-white transition-colors hover:bg-success"
          onClick={() => handleResponse("do")}
        >
          Do
        </button>
        <button
          type="button"
          className="rounded bg-danger/90 px-3 py-1.5 text-xs font-medium text-white transition-colors hover:bg-danger"
          onClick={() => handleResponse("dont")}
        >
          Don&apos;t
        </button>
        <button
          type="button"
          className="rounded bg-warm-300 px-3 py-1.5 text-xs font-medium text-fg-secondary transition-colors hover:bg-warm-400"
          onClick={() => handleResponse("skip")}
        >
          Skip
        </button>

        <div className="ml-auto">
          <button
            type="button"
            disabled
            className="cursor-not-allowed rounded bg-warm-200 px-2 py-1.5 text-xs text-fg-tertiary"
            title="Mute interventions (coming soon)"
          >
            🔇 Mute
          </button>
        </div>
      </div>

      <div className="border-t border-border px-4 py-1.5 text-[10px] text-fg-tertiary">
        Auto-skip in 30s &middot; {payload.actionTier}
      </div>
    </div>
  );
}
