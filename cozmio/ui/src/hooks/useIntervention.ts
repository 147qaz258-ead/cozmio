import { useState, useCallback, useRef, useEffect } from "react";
import { useTauriEvent, useTauriInvoke } from "./useTauriEvents";

/** Shape of the ForegroundIntervention payload from the backend. */
export interface ForegroundInterventionPayload {
  interventionId: string;
  intentDescription: string;
  actionTier: "ReadOnly" | "StateChanging";
  sourceRecordId: string;
  createdAt: string;
}

export type InterventionResponse = "do" | "dont" | "skip";

export interface VisibleIntervention {
  payload: ForegroundInterventionPayload;
  responded: boolean;
}

/**
 * Hook to manage foreground intervention events from the backend.
 *
 * - Listens for `evaluation://foreground_intervention` Tauri events
 * - Maintains a queue of pending interventions
 * - Provides functions for Do / Don't / Skip actions
 * - Auto-dismisses after 30 seconds (treated as Skip)
 */
export function useIntervention(): {
  current: VisibleIntervention | null;
  respond: (response: InterventionResponse) => void;
  queueLength: number;
} {
  const [queue, setQueue] = useState<VisibleIntervention[]>([]);
  const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const invoke = useTauriInvoke();

  const current = queue.length > 0 ? queue[0] : null;

  const advanceQueue = useCallback(() => {
    if (timerRef.current) {
      clearTimeout(timerRef.current);
      timerRef.current = null;
    }
    setQueue((prev) => prev.slice(1));
  }, []);

  const respond = useCallback(
    (response: InterventionResponse) => {
      if (queue.length === 0) return;
      const intervention = queue[0];
      if (intervention.responded) return;

      // Mark as responded and advance
      setQueue((prev) => {
        const next = [...prev];
        next[0] = { ...next[0], responded: true };
        return next;
      });

      // Fire the Tauri command (best-effort, non-blocking)
      invoke("respond_to_intervention", {
        interventionId: intervention.payload.interventionId,
        response,
        sessionId: intervention.payload.sourceRecordId,
      }).catch((err: unknown) => {
        console.warn("[useIntervention] respond_to_intervention failed:", err);
      });

      advanceQueue();
    },
    [queue, invoke, advanceQueue],
  );

  // Listen for new intervention events
  useTauriEvent<ForegroundInterventionPayload>(
    "evaluation://foreground_intervention",
    (payload) => {
      setQueue((prev) => [
        ...prev,
        { payload, responded: false },
      ]);
    },
  );

  // Auto-dismiss after 30 seconds (Skip)
  useEffect(() => {
    if (current && !current.responded) {
      if (timerRef.current) clearTimeout(timerRef.current);
      timerRef.current = setTimeout(() => {
        respond("skip");
      }, 30_000);
    }
    return () => {
      if (timerRef.current) {
        clearTimeout(timerRef.current);
        timerRef.current = null;
      }
    };
  }, [current, respond]);

  return { current, respond, queueLength: queue.length };
}
