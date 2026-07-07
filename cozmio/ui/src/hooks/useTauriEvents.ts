import { useEffect, useRef, useCallback } from "react";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

/**
 * Hook to subscribe to a Tauri event.
 * Automatically unsubscribes on unmount.
 *
 * @param event - The Tauri event name to listen for
 * @param handler - Callback invoked when the event fires
 * @returns The unlisten function (rarely needed; cleanup is automatic)
 */
function useTauriEvent<T>(
  event: string,
  handler: (payload: T) => void,
): void {
  const handlerRef = useRef(handler);
  handlerRef.current = handler;

  useEffect(() => {
    let unlisten: UnlistenFn | undefined;

    async function subscribe(): Promise<void> {
      unlisten = await listen<T>(event, (e) => {
        handlerRef.current(e.payload);
      });
    }

    subscribe().catch((error: unknown) => {
      // In dev without Tauri runtime, listen() will fail silently.
      // This is expected and should not crash the app.
      if (import.meta.env.DEV) {
        console.warn(
          `[useTauriEvent] Failed to subscribe to "${event}":`,
          error,
        );
      }
    });

    return () => {
      unlisten?.();
    };
  }, [event]);
}

/**
 * Hook to invoke a Tauri command with type safety.
 * Returns a stable callback that can be used in effects or event handlers.
 *
 * @param command - The Tauri command name
 * @returns An invoke function bound to the command
 */
function useTauriInvoke(): <T, A extends Record<string, unknown>>(
  command: string,
  args?: A,
) => Promise<T> {
  return useCallback(
    async <T, A extends Record<string, unknown>>(
      command: string,
      args?: A,
    ): Promise<T> => {
      try {
        const { invoke } = await import("@tauri-apps/api/core");
        return await invoke<T>(command, args);
      } catch (error: unknown) {
        if (import.meta.env.DEV) {
          console.warn(
            `[useTauriInvoke] Failed to invoke "${command}":`,
            error,
          );
        }
        throw error;
      }
    },
    [],
  );
}

export { useTauriEvent, useTauriInvoke };
