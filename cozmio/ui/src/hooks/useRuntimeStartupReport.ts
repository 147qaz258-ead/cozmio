import { useCallback, useEffect, useState } from "react";
import { useTauriInvoke } from "./useTauriEvents";
import type { RuntimeStartupReport } from "@/contracts/runtime";

interface RuntimeStartupReportState {
  report: RuntimeStartupReport | null;
  loading: boolean;
  error: string | null;
  reload: () => Promise<void>;
}

function errorMessage(error: unknown): string {
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}

export function useRuntimeStartupReport(): RuntimeStartupReportState {
  const invoke = useTauriInvoke();
  const [report, setReport] = useState<RuntimeStartupReport | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const reload = useCallback(async (): Promise<void> => {
    setLoading(true);
    setError(null);
    try {
      const next = await invoke<RuntimeStartupReport, Record<string, unknown>>(
        "runtime_get_startup_report",
        {},
      );
      setReport(next);
    } catch (loadError: unknown) {
      setError(errorMessage(loadError));
      setReport(null);
    } finally {
      setLoading(false);
    }
  }, [invoke]);

  useEffect(() => {
    void reload();
  }, [reload]);

  return { report, loading, error, reload };
}
