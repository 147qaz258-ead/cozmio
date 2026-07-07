import { useCallback, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { RecallChatReply } from "@/components/chat/chatRuntime";

interface UseRecallSession {
  startSession: () => Promise<string>;
  sendMessage: (
    sessionId: string,
    text: string,
    ids: { requestId: string; turnId: string; runId: string },
  ) => Promise<RecallChatReply>;
  stopGeneration: (sessionId: string, runId?: string) => Promise<void>;
  closeSession: (sessionId: string, reason?: string) => Promise<void>;
  loading: boolean;
  error: string | null;
}

function errorMessage(error: unknown): string {
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}

/**
 * Adapter hook that wraps the runtime invoke_action API for recall-specific
 * operations. Falls back to direct invoke on contract API failure.
 */
export function useRecallSession(): UseRecallSession {
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const startSession = useCallback(async (): Promise<string> => {
    setLoading(true);
    setError(null);
    try {
      // Try contract path first
      const result = await invoke<string | null>("runtime_invoke_action", {
        capabilityId: "assistant.recall",
        actionId: "start_session",
        params: {},
      });
      if (typeof result === "string" && result) {
        return result;
      }
      // Fallback to direct invoke
      return await invoke<string>("recall_start_session", {});
    } catch (contractError: unknown) {
      try {
        return await invoke<string>("recall_start_session", {});
      } catch (directError: unknown) {
        const msg = errorMessage(directError);
        setError(msg);
        throw directError;
      }
    } finally {
      setLoading(false);
    }
  }, []);

  const sendMessage = useCallback(
    async (
      sessionId: string,
      text: string,
      ids: { requestId: string; turnId: string; runId: string },
    ): Promise<RecallChatReply> => {
      setLoading(true);
      setError(null);
      try {
        // Try contract path first
        const result = await invoke<RecallChatReply | null>(
          "runtime_invoke_action",
          {
            capabilityId: "assistant.recall",
            actionId: "send_message",
            params: {
              session_id: sessionId,
              text,
              request_id: ids.requestId,
              turn_id: ids.turnId,
              run_id: ids.runId,
            },
          },
        );
        if (result && typeof result === "object" && "chunks" in result) {
          return result as RecallChatReply;
        }
        // Fallback to direct invoke
        return await invoke<RecallChatReply>("recall_send_message", {
          sessionId,
          text,
          requestId: ids.requestId,
          turnId: ids.turnId,
          runId: ids.runId,
        });
      } catch (contractError: unknown) {
        try {
          return await invoke<RecallChatReply>("recall_send_message", {
            sessionId,
            text,
            requestId: ids.requestId,
            turnId: ids.turnId,
            runId: ids.runId,
          });
        } catch (directError: unknown) {
          const msg = errorMessage(directError);
          setError(msg);
          throw directError;
        }
      } finally {
        setLoading(false);
      }
    },
    [],
  );

  const stopGeneration = useCallback(
    async (sessionId: string, runId?: string): Promise<void> => {
      try {
        await invoke("runtime_invoke_action", {
          capabilityId: "assistant.recall",
          actionId: "stop_generation",
          params: { session_id: sessionId, run_id: runId ?? null },
        });
      } catch {
        await invoke("recall_stop_generation", {
          sessionId,
          runId: runId ?? null,
        });
      }
    },
    [],
  );

  const closeSession = useCallback(
    async (sessionId: string, reason?: string): Promise<void> => {
      try {
        await invoke("runtime_invoke_action", {
          capabilityId: "assistant.recall",
          actionId: "close_session",
          params: { session_id: sessionId, reason: reason ?? null },
        });
      } catch {
        await invoke("recall_close_session", {
          sessionId,
          reason: reason ?? null,
        });
      }
    },
    [],
  );

  return {
    startSession,
    sendMessage,
    stopGeneration,
    closeSession,
    loading,
    error,
  };
}
