import { useCallback, useState } from "react";
import { useTauriInvoke } from "./useTauriEvents";
import type { RuntimeEvent, RuntimeEventPage } from "@/contracts/runtime";

interface RuntimeEventsState {
  events: RuntimeEvent[];
  loading: boolean;
  error: string | null;
  nextSeq: number | null;
  truncated: boolean;
  loadMore: () => Promise<void>;
  reload: (sessionId: string, runId?: string) => Promise<void>;
}

function errorMessage(error: unknown): string {
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}

export function useRuntimeEvents(): RuntimeEventsState {
  const invoke = useTauriInvoke();
  const [events, setEvents] = useState<RuntimeEvent[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [nextSeq, setNextSeq] = useState<number | null>(null);
  const [truncated, setTruncated] = useState(false);
  const [currentSessionId, setCurrentSessionId] = useState<string | null>(null);
  const [currentRunId, setCurrentRunId] = useState<string | null>(null);

  const reload = useCallback(
    async (sessionId: string, runId?: string): Promise<void> => {
      setLoading(true);
      setError(null);
      setCurrentSessionId(sessionId);
      setCurrentRunId(runId ?? null);
      try {
        const page = await invoke<RuntimeEventPage, Record<string, unknown>>(
          "runtime_list_events",
          { sessionId, runId: runId ?? null },
        );
        setEvents(page.events);
        setNextSeq(page.next_seq);
        setTruncated(page.truncated);
      } catch (loadError: unknown) {
        setError(errorMessage(loadError));
        setEvents([]);
        setNextSeq(null);
        setTruncated(false);
      } finally {
        setLoading(false);
      }
    },
    [invoke],
  );

  const loadMore = useCallback(async (): Promise<void> => {
    if (!currentSessionId || !nextSeq) return;
    setLoading(true);
    setError(null);
    try {
      const page = await invoke<RuntimeEventPage, Record<string, unknown>>(
        "runtime_list_events",
        {
          sessionId: currentSessionId,
          runId: currentRunId ?? null,
          fromSeq: nextSeq,
        },
      );
      setEvents((prev) => [...prev, ...page.events]);
      setNextSeq(page.next_seq);
      setTruncated(page.truncated);
    } catch (loadError: unknown) {
      setError(errorMessage(loadError));
    } finally {
      setLoading(false);
    }
  }, [invoke, currentSessionId, currentRunId, nextSeq]);

  // Do not auto-load — the caller decides when to load events.

  return { events, loading, error, nextSeq, truncated, loadMore, reload };
}
