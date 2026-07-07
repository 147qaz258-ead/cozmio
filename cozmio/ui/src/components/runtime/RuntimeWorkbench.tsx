import type { ReactElement } from "react";
import { useEffect, useMemo, useState } from "react";
import {
  useRuntimeAction,
  useRuntimeArtifacts,
  useRuntimeManifest,
  useRuntimeSessions,
  useRuntimeStartupReport,
} from "@/hooks";
import type { RuntimeSessionDetail } from "@/contracts/runtime";
import { ActionRenderer } from "./ActionRenderer";
import { ArtifactRail } from "./ArtifactRail";
import { CapabilityLauncher } from "./CapabilityLauncher";
import { EventTimeline } from "./EventTimeline";
import { SessionRail } from "./SessionRail";
import { StartupReportPanel } from "./StartupReportPanel";

export function RuntimeWorkbench(): ReactElement {
  const manifestState = useRuntimeManifest();
  const startupReportState = useRuntimeStartupReport();
  const sessionState = useRuntimeSessions();
  const actionState = useRuntimeAction();
  const { getSession } = sessionState;
  const [activeCapabilityId, setActiveCapabilityId] = useState<string | null>(null);
  const [activeSessionId, setActiveSessionId] = useState<string | null>(null);
  const [sessionDetail, setSessionDetail] = useState<RuntimeSessionDetail | null>(null);
  const [detailLoading, setDetailLoading] = useState(false);
  const [actionResult, setActionResult] = useState<string | null>(null);
  const artifactState = useRuntimeArtifacts(activeSessionId ?? undefined);

  const capabilities = manifestState.manifest?.capabilities ?? [];
  const activeCapability = useMemo(
    () => capabilities.find((capability) => capability.id === activeCapabilityId) ?? null,
    [activeCapabilityId, capabilities],
  );
  const visibleSessions = useMemo(() => {
    if (!activeCapabilityId) {
      return sessionState.sessions;
    }
    return sessionState.sessions.filter(
      (session) => session.capability_id === activeCapabilityId,
    );
  }, [activeCapabilityId, sessionState.sessions]);

  useEffect(() => {
    if (!activeCapabilityId && capabilities.length > 0) {
      setActiveCapabilityId(capabilities[0]?.id ?? null);
    }
  }, [activeCapabilityId, capabilities]);

  useEffect(() => {
    if (!activeSessionId) {
      setSessionDetail(null);
      return;
    }

    let cancelled = false;
    setDetailLoading(true);
    getSession(activeSessionId)
      .then((detail) => {
        if (!cancelled) {
          setSessionDetail(detail);
        }
      })
      .catch(() => {
        if (!cancelled) {
          setSessionDetail(null);
        }
      })
      .finally(() => {
        if (!cancelled) {
          setDetailLoading(false);
        }
      });

    return () => {
      cancelled = true;
    };
  }, [activeSessionId, getSession]);

  const handleAction = (actionId: string): void => {
    if (!activeCapability) return;
    setActionResult(null);
    actionState
      .invoke(activeCapability.id, actionId)
      .then((result) => {
        if (typeof result === "string") {
          setActionResult(result);
        } else if (result && typeof result === "object") {
          setActionResult(JSON.stringify(result, null, 2).slice(0, 200));
        } else {
          setActionResult("Action completed (no result)");
        }
      })
      .catch((err: unknown) => {
        setActionResult(`Error: ${String(err)}`);
      });
  };

  return (
    <div className="flex h-full min-h-0">
      <SessionRail
        sessions={visibleSessions}
        activeSessionId={activeSessionId}
        onSelect={setActiveSessionId}
      />
      <section className="flex min-w-0 flex-1 flex-col overflow-hidden">
        <div className="border-b border-border px-5 py-4">
          <div className="mb-3 flex items-center justify-between gap-4">
            <div>
              <h1 className="text-xl font-semibold text-fg">Runtime</h1>
              <p className="text-sm text-fg-tertiary">
                Contract v{manifestState.manifest?.contract_version ?? 1}
              </p>
            </div>
            {(manifestState.error || sessionState.error || startupReportState.error) && (
              <div className="text-sm text-danger">
                {manifestState.error ?? sessionState.error ?? startupReportState.error}
              </div>
            )}
          </div>
          <div className="mb-3">
            <StartupReportPanel
              report={startupReportState.report}
              loading={startupReportState.loading}
              error={startupReportState.error}
            />
          </div>
          <CapabilityLauncher
            capabilities={capabilities}
            activeCapabilityId={activeCapabilityId}
            onSelect={setActiveCapabilityId}
          />
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto px-5 py-4">
          <div className="mb-4">
            <ActionRenderer capability={activeCapability} onAction={handleAction} />
            {actionResult && (
              <div className="mt-2 rounded-radius-sm border border-border bg-surface px-3 py-2 text-xs text-fg-secondary">
                {actionResult}
              </div>
            )}
          </div>
          <EventTimeline detail={sessionDetail} loading={detailLoading} />
        </div>
      </section>
      <ArtifactRail
        artifacts={artifactState.artifacts}
        loading={artifactState.loading}
        error={artifactState.error}
      />
    </div>
  );
}
