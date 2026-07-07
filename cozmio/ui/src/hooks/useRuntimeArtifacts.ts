import { useCallback, useEffect, useState } from "react";
import { useTauriInvoke } from "./useTauriEvents";
import type { RuntimeArtifact, RuntimeArtifactSummary } from "@/contracts/runtime";

interface RuntimeArtifactsState {
  artifacts: RuntimeArtifactSummary[];
  loading: boolean;
  error: string | null;
  reload: (sessionId?: string) => Promise<void>;
  readArtifact: (artifactId: string) => Promise<RuntimeArtifact>;
}

function errorMessage(error: unknown): string {
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}

export function useRuntimeArtifacts(sessionId?: string): RuntimeArtifactsState {
  const invoke = useTauriInvoke();
  const [artifacts, setArtifacts] = useState<RuntimeArtifactSummary[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const reload = useCallback(
    async (nextSessionId?: string): Promise<void> => {
      setLoading(true);
      setError(null);
      try {
        const next = await invoke<
          RuntimeArtifactSummary[],
          { sessionId?: string }
        >("runtime_list_artifacts", { sessionId: nextSessionId ?? sessionId });
        setArtifacts(next);
      } catch (loadError: unknown) {
        setError(errorMessage(loadError));
        setArtifacts([]);
      } finally {
        setLoading(false);
      }
    },
    [invoke, sessionId],
  );

  const readArtifact = useCallback(
    async (artifactId: string): Promise<RuntimeArtifact> =>
      invoke<RuntimeArtifact, { artifactId: string }>(
        "runtime_read_artifact",
        { artifactId },
      ),
    [invoke],
  );

  useEffect(() => {
    void reload(sessionId);
  }, [reload, sessionId]);

  return { artifacts, loading, error, reload, readArtifact };
}
