import { useCallback, useState } from "react";
import { useTauriInvoke } from "./useTauriEvents";

interface UseRuntimeAction {
  invoke: (
    capabilityId: string,
    actionId: string,
    params?: Record<string, unknown>,
  ) => Promise<unknown>;
  loading: boolean;
  error: string | null;
}

function errorMessage(error: unknown): string {
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}

export function useRuntimeAction(): UseRuntimeAction {
  const tauriInvoke = useTauriInvoke();
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const invokeAction = useCallback(
    async (
      capabilityId: string,
      actionId: string,
      params?: Record<string, unknown>,
    ): Promise<unknown> => {
      setLoading(true);
      setError(null);
      try {
        const result = await tauriInvoke<unknown, Record<string, unknown>>(
          "runtime_invoke_action",
          {
            capabilityId,
            actionId,
            params: params ?? {},
          },
        );
        return result;
      } catch (invokeError: unknown) {
        setError(errorMessage(invokeError));
        throw invokeError;
      } finally {
        setLoading(false);
      }
    },
    [tauriInvoke],
  );

  return { invoke: invokeAction, loading, error };
}
