import { useCallback, useEffect, useState } from "react";
import { useTauriInvoke } from "./useTauriEvents";
import type {
  WakeMonitorFixture,
  WakeMonitorMetrics,
  WakeObservationRecord,
} from "@/contracts/wake";
import fixture from "@/components/wake/__fixtures__/wakeMonitor.fixture.json";

export interface WakeMonitorState {
  records: WakeObservationRecord[];
  detail: WakeObservationRecord | null;
  metrics: WakeMonitorMetrics | null;
  loading: boolean;
  error: string | null;
  source: "tauri" | "fixture";
  selectedEventId: string | null;
  reload: () => Promise<void>;
  selectEvent: (eventId: string) => Promise<void>;
}

function errorMessage(error: unknown): string {
  if (error instanceof Error) {
    return normalizeError(error.message);
  }
  return normalizeError(String(error));
}

function normalizeError(message: string): string {
  if (
    message.includes("Cannot read properties of undefined") ||
    message.toLowerCase().includes("invoke")
  ) {
    return "Wake Monitor 仅在桌面运行时读取实时 artifact";
  }
  return message;
}

function fixtureData(): WakeMonitorFixture {
  return fixture as WakeMonitorFixture;
}

function canUseFixture(): boolean {
  return import.meta.env.DEV || import.meta.env.VITE_WAKE_MONITOR_FIXTURE === "1";
}

function chooseDefault(records: WakeObservationRecord[]): WakeObservationRecord | null {
  return records.find((record) => record.decision_type === "surface") ?? records[0] ?? null;
}

export function useWakeMonitor(): WakeMonitorState {
  const invoke = useTauriInvoke();
  const [records, setRecords] = useState<WakeObservationRecord[]>([]);
  const [detail, setDetail] = useState<WakeObservationRecord | null>(null);
  const [metrics, setMetrics] = useState<WakeMonitorMetrics | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [source, setSource] = useState<"tauri" | "fixture">("tauri");
  const [selectedEventId, setSelectedEventId] = useState<string | null>(null);

  const applyFixture = useCallback((message: string | null): void => {
    const next = fixtureData();
    const selected = chooseDefault(next.records);
    setRecords(next.records);
    setMetrics(next.metrics);
    setDetail(selected);
    setSelectedEventId(selected?.event_id ?? null);
    setSource("fixture");
    setError(message);
  }, []);

  const reload = useCallback(async (): Promise<void> => {
    setLoading(true);
    setError(null);
    try {
      const [nextRecords, nextMetrics] = await Promise.all([
        invoke<WakeObservationRecord[], { limit: number }>("wake_monitor_recent", {
          limit: 80,
        }),
        invoke<WakeMonitorMetrics, Record<string, unknown>>("wake_monitor_metrics", {}),
      ]);
      const selected = chooseDefault(nextRecords);
      setRecords(nextRecords);
      setMetrics(nextMetrics);
      setDetail(selected);
      setSelectedEventId(selected?.event_id ?? null);
      setSource("tauri");
    } catch (loadError: unknown) {
      const message = errorMessage(loadError);
      if (canUseFixture()) {
        applyFixture(message);
      } else {
        setRecords([]);
        setMetrics(null);
        setDetail(null);
        setSelectedEventId(null);
        setError(message);
      }
    } finally {
      setLoading(false);
    }
  }, [applyFixture, invoke]);

  const selectEvent = useCallback(
    async (eventId: string): Promise<void> => {
      setSelectedEventId(eventId);
      const localRecord = records.find((record) => record.event_id === eventId) ?? null;
      if (source === "fixture") {
        setDetail(localRecord);
        return;
      }
      try {
        const next = await invoke<WakeObservationRecord, { eventId: string }>(
          "wake_monitor_detail",
          { eventId },
        );
        setDetail(next);
      } catch {
        setDetail(localRecord);
      }
    },
    [invoke, records, source],
  );

  useEffect(() => {
    void reload();
  }, [reload]);

  return {
    records,
    detail,
    metrics,
    loading,
    error,
    source,
    selectedEventId,
    reload,
    selectEvent,
  };
}
