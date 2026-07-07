import { useCallback, useEffect, useState } from "react";
import { useTauriInvoke } from "./useTauriEvents";
import type { RuntimeSessionDetail, RuntimeSessionSummary } from "@/contracts/runtime";

interface RuntimeSessionsState {
  sessions: RuntimeSessionSummary[];
  loading: boolean;
  error: string | null;
  reload: () => Promise<void>;
  getSession: (sessionId: string) => Promise<RuntimeSessionDetail>;
}

function errorMessage(error: unknown): string {
  if (error instanceof Error) {
    return normalizeRuntimeError(error.message);
  }
  return normalizeRuntimeError(String(error));
}

function normalizeRuntimeError(message: string): string {
  if (
    message.includes("Cannot read properties of undefined") ||
    message.toLowerCase().includes("invoke")
  ) {
    return "运行会话仅在桌面运行时可读";
  }
  return message;
}

export function useRuntimeSessions(): RuntimeSessionsState {
  const invoke = useTauriInvoke();
  const [sessions, setSessions] = useState<RuntimeSessionSummary[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const reload = useCallback(async (): Promise<void> => {
    setLoading(true);
    setError(null);
    try {
      const next = await invoke<
        RuntimeSessionSummary[],
        Record<string, unknown>
      >("runtime_list_sessions", {});
      setSessions(next);
    } catch (loadError: unknown) {
      setError(errorMessage(loadError));
      setSessions([]);
    } finally {
      setLoading(false);
    }
  }, [invoke]);

  const getSession = useCallback(
    async (sessionId: string): Promise<RuntimeSessionDetail> =>
      invoke<RuntimeSessionDetail, { sessionId: string }>(
        "runtime_get_session",
        { sessionId },
      ),
    [invoke],
  );

  useEffect(() => {
    void reload();
  }, [reload]);

  return { sessions, loading, error, reload, getSession };
}
