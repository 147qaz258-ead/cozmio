import { useCallback, useEffect, useState } from "react";
import { useTauriInvoke } from "./useTauriEvents";
import type { RuntimeCapabilityManifest } from "@/contracts/runtime";

interface RuntimeManifestState {
  manifest: RuntimeCapabilityManifest | null;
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

export function useRuntimeManifest(): RuntimeManifestState {
  const invoke = useTauriInvoke();
  const [manifest, setManifest] = useState<RuntimeCapabilityManifest | null>(
    null,
  );
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const reload = useCallback(async (): Promise<void> => {
    setLoading(true);
    setError(null);
    try {
      const next = await invoke<
        RuntimeCapabilityManifest,
        Record<string, unknown>
      >("runtime_get_manifest", {});
      setManifest(next);
    } catch (loadError: unknown) {
      setError(errorMessage(loadError));
      setManifest(null);
    } finally {
      setLoading(false);
    }
  }, [invoke]);

  useEffect(() => {
    void reload();
  }, [reload]);

  return { manifest, loading, error, reload };
}
