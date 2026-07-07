/**
 * useIntegrationStatus — Generic hook for managing integration lifecycle.
 *
 * Replaces the Injective-specific useInjectiveSpace hook with a generic
 * integration registry that supports any registered integration.
 *
 * On mount, fetches the full integration list via integration_list.
 * Listens for Tauri event "integration:status_changed" to keep state in sync.
 * Exposes activate / deactivate / configure actions.
 */

import { useState, useEffect, useCallback } from "react";
import { useTauriInvoke, useTauriEvent } from "@/hooks/useTauriEvents";

// ---------------------------------------------------------------------------
// Types — mirror the Rust structs in cozmio/src-tauri/src/integration_types.rs
// ---------------------------------------------------------------------------

/** Matches the Rust IntegrationStatus enum. */
export type IntegrationStatus =
  | "unconfigured"
  | "active"
  | "inactive"
  | { error: string };

/** Matches the Rust ConfigField struct. */
export interface ConfigField {
  key: string;
  label: string;
  field_type: "string" | "password" | "url" | "number" | "boolean";
  required: boolean;
  placeholder?: string;
  secret: boolean;
}

/** Matches the Rust IntegrationManifest struct. */
export interface IntegrationManifest {
  name: string;
  display_name: string;
  description: string;
  icon?: string;
  integration_type: string;
  config_schema: ConfigField[];
}

/** Matches the Rust IntegrationState struct. */
export interface IntegrationState {
  name: string;
  status: IntegrationStatus;
  identity?: Record<string, unknown>;
  error?: string;
}

/** Manifest + state for a single integration. */
export interface IntegrationInfo {
  manifest: IntegrationManifest;
  state: IntegrationState;
}

/** Payload for the "integration:status_changed" Tauri event. */
interface IntegrationStatusPayload {
  name: string;
  status: IntegrationStatus;
  identity?: Record<string, unknown>;
}

// ---------------------------------------------------------------------------
// Hook
// ---------------------------------------------------------------------------

interface UseIntegrationStatusReturn {
  integrations: IntegrationInfo[];
  activate: (name: string) => Promise<IntegrationState>;
  deactivate: (name: string) => Promise<IntegrationState>;
  configure: (name: string, config: Record<string, string>) => Promise<IntegrationState>;
}

export function useIntegrationStatus(): UseIntegrationStatusReturn {
  const [integrations, setIntegrations] = useState<IntegrationInfo[]>([]);
  const invoke = useTauriInvoke();

  // On mount: fetch the full integration list once
  useEffect(() => {
    async function load(): Promise<void> {
      try {
        const list = await invoke<IntegrationInfo[], Record<string, unknown>>(
          "integration_list",
          {},
        );
        setIntegrations(list);
      } catch {
        // Dev mode without Tauri runtime — leave integrations empty
      }
    }
    load();
  }, [invoke]);

  // Listen for Tauri event "integration:status_changed"
  useTauriEvent<IntegrationStatusPayload>(
    "integration:status_changed",
    (payload) => {
      setIntegrations((prev) =>
        prev.map((info) =>
          info.manifest.name === payload.name
            ? {
                ...info,
                state: {
                  ...info.state,
                  status: payload.status,
                  identity: payload.identity,
                },
              }
            : info,
        ),
      );
    },
  );

  // activate(name) → invoke integration_activate
  const activate = useCallback(
    async (name: string): Promise<IntegrationState> => {
      const state = await invoke<IntegrationState, Record<string, unknown>>(
        "integration_activate",
        { name },
      );
      setIntegrations((prev) =>
        prev.map((info) =>
          info.manifest.name === name ? { ...info, state } : info,
        ),
      );
      return state;
    },
    [invoke],
  );

  // deactivate(name) → invoke integration_deactivate
  const deactivate = useCallback(
    async (name: string): Promise<IntegrationState> => {
      const state = await invoke<IntegrationState, Record<string, unknown>>(
        "integration_deactivate",
        { name },
      );
      setIntegrations((prev) =>
        prev.map((info) =>
          info.manifest.name === name ? { ...info, state } : info,
        ),
      );
      return state;
    },
    [invoke],
  );

  // configure(name, config) → invoke integration_configure
  const configure = useCallback(
    async (name: string, config: Record<string, string>): Promise<IntegrationState> => {
      const state = await invoke<IntegrationState, Record<string, unknown>>(
        "integration_configure",
        { request: { name, config } },
      );
      setIntegrations((prev) =>
        prev.map((info) =>
          info.manifest.name === name ? { ...info, state } : info,
        ),
      );
      return state;
    },
    [invoke],
  );

  return { integrations, activate, deactivate, configure };
}
