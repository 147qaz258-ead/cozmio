import {
  type ReactElement,
  type ReactNode,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { useTauriEvent, useTauriInvoke } from "@/hooks/useTauriEvents";
import type { LucideIcon } from "lucide-react";
import {
  Activity,
  AlertTriangle,
  CheckCircle2,
  ChevronRight,
  Circle,
  Clock3,
  Cpu,
  Database,
  Download,
  FileAudio,
  Link2,
  ListChecks,
  Pause,
  Play,
  Radio,
  RefreshCw,
  Server,
  ShieldCheck,
  Trash2,
  Unplug,
  Upload,
  Wifi,
} from "lucide-react";

type EvidenceState =
  | "normal"
  | "pending"
  | "syncing"
  | "partial"
  | "failed"
  | "not_available";

type BusyAction =
  | "refresh"
  | "connect"
  | "disconnect"
  | "sync"
  | "import-session"
  | "import-audio"
  | "timeline"
  | null;

interface DeviceStatus {
  online: boolean;
  device_id: string;
  session_id: string;
  battery: {
    percent?: number;
    charging?: boolean;
    adc_raw?: number;
    vbat?: number;
  };
  storage: {
    status: string;
    free_bytes?: number;
    total_bytes?: number;
    bytes_total?: number;
  };
  wifi?: {
    mode?: string;
    ip?: string;
    status?: string;
    sta_ip?: string;
    ap_ip?: string;
    sta_ssid?: string;
    ap_ssid?: string;
    mdns?: string;
    sta_configured?: boolean;
    sta_connected?: boolean;
    ap_active?: boolean;
    mdns_active?: boolean;
    rssi?: number;
  };
  privacy_audio?: string;
  recording_state?: string;
  audio_active?: boolean;
  sample_rate?: number;
  bits?: number;
  channels?: number;
  audio_chunk_count?: number;
  audio_bytes_total?: number;
  last_audio_error?: string;
  ble?: {
    connected?: boolean;
    demo_enabled?: boolean;
  };
  firmware?: {
    version?: string;
  };
  last_seen_ms?: number;
}

interface DeviceConnectionState {
  state: "disconnected" | "connecting" | "connected" | string;
  ip?: string;
  device_id?: string;
  last_seen_ms?: number;
}

interface DeviceEvent {
  device_id?: string;
  session_id?: string;
  seq?: number;
  ts_ms?: number;
  event_type?: string;
  frame?: number;
  rms?: number;
  peak?: number;
  adc_raw?: number;
  vbat?: number;
  percent_bucket?: number;
  charging?: boolean;
  full?: boolean;
  status?: string;
  action?: string;
}

interface DeviceSession {
  session_id: string;
  device_id?: string;
  event_count?: number;
  events_count?: number;
  started_at_ms?: number;
  first_event_ts_ms?: number;
  last_event_ts_ms?: number;
  duration_ms?: number;
  sync_state?: string;
  storage_path?: string;
  timeline_path?: string;
  device_time_offset_ms?: number;
  bytes_total?: number;
  total_bytes?: number;
}

interface AudioChunk {
  chunk_id?: string | number;
  file?: string;
  start_frame?: number;
  end_frame?: number;
  start_ts_ms?: number;
  end_ts_ms?: number;
  sample_rate?: number;
  bits?: number;
  channels?: number;
  byte_size?: number;
  cumulative_bytes?: number;
  duration_ms?: number;
}

interface PebbleSyncProgress {
  session_id?: string;
  status?: string;
  state?: string;
  events_count?: number;
  audio_chunk_count?: number;
  bytes_total?: number;
  message?: string;
}

interface PebbleSyncResult {
  device_id?: string;
  session_id?: string;
  events_count?: number;
  audio_chunk_count?: number;
  audio_bytes_total?: number;
  audio_manifest_path?: string | null;
  audio_status?: string;
  timeline_path?: string;
  events_jsonl_path?: string;
}

interface SyncState {
  state: string;
  message: string;
  sessionId?: string;
  eventsCount?: number;
  audioChunkCount?: number;
  bytesTotal?: number;
  updatedAt?: number;
}

const MAX_EVENTS = 160;
const DEFAULT_DEVICE_BASE = "http://cozmio-pebble.local";
const FALLBACK_AP_BASE = "http://192.168.4.1";

const FILTERS: readonly { key: string; label: string }[] = [
  { key: "all", label: "全部" },
  { key: "mark", label: "标记" },
  { key: "audio", label: "音频" },
  { key: "status", label: "状态" },
  { key: "hid", label: "HID" },
];

const EVENT_LABELS: Record<string, string> = {
  mark_pressed: "标记",
  privacy_audio_enabled: "隐私开",
  privacy_audio_disabled: "隐私关",
  audio_level: "音频电平",
  battery_status: "电池",
  storage_status: "存储",
  hid_action_sent: "HID",
  session_started: "Session 开始",
  session_end_requested: "Session 结束请求",
  session_ended: "Session 结束",
  record_toggle_pressed: "录制按钮",
};

const STATE_STYLE: Record<
  EvidenceState,
  { dot: string; badge: string; text: string; rail: string }
> = {
  normal: {
    dot: "bg-success",
    badge: "border-success/30 bg-success/10 text-success",
    text: "text-success",
    rail: "bg-success",
  },
  pending: {
    dot: "bg-warning",
    badge: "border-warning/30 bg-warning/10 text-warm-700",
    text: "text-warm-700",
    rail: "bg-warning",
  },
  syncing: {
    dot: "bg-focus",
    badge: "border-focus/30 bg-focus/10 text-focus",
    text: "text-focus",
    rail: "bg-focus",
  },
  partial: {
    dot: "bg-warning",
    badge: "border-warning/30 bg-warning/10 text-warm-700",
    text: "text-warm-700",
    rail: "bg-warning",
  },
  failed: {
    dot: "bg-danger",
    badge: "border-danger/30 bg-danger/10 text-danger",
    text: "text-danger",
    rail: "bg-danger",
  },
  not_available: {
    dot: "bg-fg-muted",
    badge: "border-border bg-warm-100 text-fg-tertiary",
    text: "text-fg-tertiary",
    rail: "bg-fg-muted",
  },
};

export function DevicePanel(): ReactElement {
  const invoke = useTauriInvoke();
  const [deviceStatus, setDeviceStatus] = useState<DeviceStatus>(
    offlineStatus("未连接"),
  );
  const [deviceState, setDeviceState] = useState<DeviceConnectionState>({
    state: "disconnected",
  });
  const [sessions, setSessions] = useState<DeviceSession[]>([]);
  const [audioChunks, setAudioChunks] = useState<AudioChunk[]>([]);
  const [events, setEvents] = useState<DeviceEvent[]>([]);
  const [selectedSessionId, setSelectedSessionId] = useState("");
  const [eventFilter, setEventFilter] = useState("all");
  const [streamPaused, setStreamPaused] = useState(false);
  const [pausedEventCount, setPausedEventCount] = useState(0);
  const [syncState, setSyncState] = useState<SyncState>({
    state: "no_device",
    message: "待连接",
  });
  const [actionMessage, setActionMessage] = useState("");
  const [busyAction, setBusyAction] = useState<BusyAction>(null);
  const [lastRefreshAt, setLastRefreshAt] = useState<number | null>(null);
  const [audioError, setAudioError] = useState<string | null>(null);
  const [timelineText, setTimelineText] = useState("");
  const [timelineError, setTimelineError] = useState<string | null>(null);
  const [deviceEndpoint, setDeviceEndpoint] = useState(DEFAULT_DEVICE_BASE);

  const eventKeysRef = useRef<Set<string>>(new Set());
  const bufferedEventsRef = useRef<DeviceEvent[]>([]);
  const streamPausedRef = useRef(false);

  useEffect(() => {
    streamPausedRef.current = streamPaused;
  }, [streamPaused]);

  const loadSessions = useCallback(async (): Promise<DeviceSession[]> => {
    try {
      const nextSessions = await invoke<DeviceSession[], Record<string, unknown>>(
        "list_pebble_sessions",
        {},
      );
      const list = Array.isArray(nextSessions) ? nextSessions : [];
      setSessions(list);
      return list;
    } catch (error: unknown) {
      setActionMessage(`Session 列表不可用：${errorMessage(error)}`);
      return [];
    }
  }, [invoke]);

  const loadSessionEvidence = useCallback(
    async (sessionId: string): Promise<void> => {
      if (!sessionId) {
        setAudioChunks([]);
        setTimelineText("");
        setAudioError(null);
        setTimelineError(null);
        return;
      }

      setBusyAction((current) => current ?? "timeline");
      const [audioResult, timelineResult] = await Promise.allSettled([
        invoke<AudioChunk[], Record<string, unknown>>("list_pebble_audio", {
          sessionId,
        }),
        invoke<string, Record<string, unknown>>("read_pebble_timeline", {
          sessionId,
        }),
      ]);

      if (audioResult.status === "fulfilled") {
        setAudioChunks(Array.isArray(audioResult.value) ? audioResult.value : []);
        setAudioError(null);
      } else {
        setAudioChunks([]);
        setAudioError(errorMessage(audioResult.reason));
      }

      if (timelineResult.status === "fulfilled") {
        setTimelineText(timelineResult.value || "");
        setTimelineError(null);
      } else {
        setTimelineText("");
        setTimelineError(errorMessage(timelineResult.reason));
      }

      setBusyAction((current) => (current === "timeline" ? null : current));
    },
    [invoke],
  );

  const loadDevice = useCallback(async (): Promise<void> => {
    setBusyAction("refresh");
    setActionMessage("");

    const [stateResult, sessionsResult, statusResult] = await Promise.allSettled([
      invoke<DeviceConnectionState, Record<string, unknown>>(
        "get_device_connection_state",
        {},
      ),
      invoke<DeviceSession[], Record<string, unknown>>("list_pebble_sessions", {}),
      invoke<DeviceStatus, Record<string, unknown>>("get_device_status", {}),
    ]);

    if (stateResult.status === "fulfilled" && stateResult.value) {
      setDeviceState(stateResult.value);
    }

    const loadedSessions =
      sessionsResult.status === "fulfilled" && Array.isArray(sessionsResult.value)
        ? sessionsResult.value
        : [];
    setSessions(loadedSessions);

    if (statusResult.status === "fulfilled") {
      const status = statusResult.value || offlineStatus("未连接");
      setDeviceStatus(status);
      setSyncState((current) =>
        preserveSyncState(current)
          ? current
          : deriveSyncState(status, loadedSessions),
      );
    } else {
      setDeviceStatus(offlineStatus(errorMessage(statusResult.reason)));
      setSyncState((current) =>
        current.state === "syncing"
          ? current
          : { state: "no_device", message: "设备状态不可用" },
      );
    }

    setLastRefreshAt(Date.now());
    setBusyAction(null);
  }, [invoke]);

  const refreshSessionsAndEvidence = useCallback(
    async (sessionId?: string): Promise<void> => {
      const nextSessions = await loadSessions();
      const nextSessionId =
        sessionId ||
        selectedSessionId ||
        deviceStatus.session_id ||
        nextSessions[0]?.session_id ||
        "";
      if (nextSessionId) {
        setSelectedSessionId(nextSessionId);
        await loadSessionEvidence(nextSessionId);
      }
    },
    [
      deviceStatus.session_id,
      loadSessionEvidence,
      loadSessions,
      selectedSessionId,
    ],
  );

  useEffect(() => {
    void loadDevice();
  }, [loadDevice]);

  useEffect(() => {
    setSelectedSessionId((current) =>
      preferredSessionId(current, deviceStatus, sessions),
    );
  }, [deviceStatus, sessions]);

  useEffect(() => {
    let cancelled = false;
    async function load(): Promise<void> {
      await loadSessionEvidence(selectedSessionId);
      if (cancelled) return;
    }
    void load();
    return () => {
      cancelled = true;
    };
  }, [loadSessionEvidence, selectedSessionId]);

  useEffect(() => {
    setSyncState((current) =>
      preserveSyncState(current) ? current : deriveSyncState(deviceStatus, sessions),
    );
  }, [deviceStatus, sessions]);

  const appendDeviceEvents = useCallback((payload: DeviceEvent | DeviceEvent[]) => {
    const incoming = normalizeEvents(payload).filter((event) =>
      registerEvent(eventKeysRef.current, event),
    );
    if (!incoming.length) return;

    if (streamPausedRef.current) {
      bufferedEventsRef.current = trimEvents([
        ...bufferedEventsRef.current,
        ...incoming,
      ]);
      setPausedEventCount(bufferedEventsRef.current.length);
      return;
    }

    setEvents((current) => trimEvents([...current, ...incoming]));
  }, []);

  useTauriEvent<DeviceStatus>("device-status", (payload) => {
    setDeviceStatus(payload || offlineStatus("未连接"));
    setLastRefreshAt(Date.now());
    if (payload?.online) {
      setActionMessage("");
    }
  });

  useTauriEvent<DeviceEvent | DeviceEvent[]>(
    "device-events",
    appendDeviceEvents,
  );

  useTauriEvent<PebbleSyncProgress>("device-sync-progress", (payload) => {
    const progress = payload || {};
    setSyncState(syncStateFromProgress(progress));
    if (isTerminalSync(progress.status || progress.state)) {
      void refreshSessionsAndEvidence(progress.session_id);
    }
  });

  const currentSession = useMemo(
    () => currentSessionFrom(sessions, selectedSessionId, deviceStatus),
    [deviceStatus, selectedSessionId, sessions],
  );

  const visibleEvents = useMemo(
    () =>
      events.filter(
        (event) => eventFilter === "all" || eventGroup(event) === eventFilter,
      ),
    [eventFilter, events],
  );

  const markEvents = useMemo(
    () => events.filter((event) => event.event_type === "mark_pressed"),
    [events],
  );

  const batteryPercent = clamp(Number(deviceStatus.battery?.percent || 0), 0, 100);
  const targetEndpoint = normalizeDeviceEndpoint(deviceEndpoint);
  const endpoint = endpointLabel(deviceState, deviceStatus);
  const connectionState = connectionEvidenceState(deviceStatus);
  const recordingState = recordingEvidenceState(deviceStatus);
  const deviceAudioChunkCount = Number(deviceStatus.audio_chunk_count || 0);
  const localAudioBytes = audioChunks.reduce(
    (sum, chunk) => sum + Number(chunk.byte_size || 0),
    0,
  );
  const audioBytesTotal =
    localAudioBytes || Number(deviceStatus.audio_bytes_total || 0);
  const effectiveAudioChunkCount = audioChunks.length || deviceAudioChunkCount;
  const audioState = audioEvidenceState(
    audioChunks,
    currentSession,
    audioError,
    deviceStatus,
  );
  const liveEventState =
    events.length > 0 ? "normal" : deviceStatus.online ? "pending" : "not_available";
  const storageState = storageEvidenceState(deviceStatus.storage);
  const syncEvidenceState = syncStateToEvidence(syncState.state);

  const evidenceStats = [
    {
      label: "连接",
      value: deviceStatus.online ? "ONLINE" : "OFFLINE",
      detail: connectionStateLabel(deviceState),
      icon: Wifi,
      state: connectionState,
    },
    {
      label: "Session",
      value: String(sessions.length),
      detail: currentSession?.session_id || "no local session",
      icon: Database,
      state: sessions.length ? "normal" : deviceStatus.online ? "pending" : "not_available",
    },
    {
      label: "实时事件",
      value: String(events.length),
      detail: streamPaused ? `paused · ${pausedEventCount} buffered` : "device-events",
      icon: Activity,
      state: liveEventState,
    },
    {
      label: "录音",
      value: recordingSummaryLabel(deviceStatus),
      detail: audioSummaryDetail(
        deviceStatus,
        effectiveAudioChunkCount,
        audioBytesTotal,
      ),
      icon: FileAudio,
      state: recordingState,
    },
    {
      label: "实机 M3",
      value: "PENDING",
      detail: "需要 Pebble D1 实测",
      icon: ListChecks,
      state: "pending",
    },
  ] satisfies readonly {
    label: string;
    value: string;
    detail: string;
    icon: LucideIcon;
    state: EvidenceState;
  }[];

  async function connectDevice(): Promise<void> {
    setBusyAction("connect");
    setDeviceEndpoint(targetEndpoint);
    setActionMessage(`正在连接 Pebble D1：${targetEndpoint}`);
    try {
      const status = await invoke<DeviceStatus, Record<string, unknown>>(
        "connect_device",
        { ip: targetEndpoint },
      );
      setDeviceStatus(status || offlineStatus("未连接"));
      const state = await invoke<DeviceConnectionState, Record<string, unknown>>(
        "get_device_connection_state",
        {},
      );
      setDeviceState(state);
      const nextSessions = await loadSessions();
      setSyncState(deriveSyncState(status, nextSessions));
      setActionMessage(`设备连接已刷新：${targetEndpoint}`);
    } catch (error: unknown) {
      setActionMessage(`连接失败：${errorMessage(error)}`);
      setDeviceStatus(offlineStatus(errorMessage(error)));
    } finally {
      setBusyAction(null);
    }
  }

  async function disconnectDevice(): Promise<void> {
    setBusyAction("disconnect");
    try {
      const state = await invoke<DeviceConnectionState, Record<string, unknown>>(
        "disconnect_device",
        {},
      );
      setDeviceState(state);
      setDeviceStatus(offlineStatus("已断开"));
      setSyncState({ state: "no_device", message: "已断开设备轮询" });
      setActionMessage("设备轮询已停止，本地 session 仍可检查");
    } catch (error: unknown) {
      setActionMessage(`断开失败：${errorMessage(error)}`);
    } finally {
      setBusyAction(null);
    }
  }

  async function syncFromDevice(): Promise<void> {
    setBusyAction("sync");
    setActionMessage("");
    setSyncState({
      state: "syncing",
      message: "正在调用 sync_pebble_session_from_device",
      updatedAt: Date.now(),
    });

    try {
      const result = await invoke<
        PebbleSyncResult[] | PebbleSyncResult,
        Record<string, unknown>
      >("sync_pebble_session_from_device", {});
      const results = Array.isArray(result) ? result : result ? [result] : [];
      if (!results.length) {
        throw new Error("sync_pebble_session_from_device 未返回结果");
      }

      const selected = results.find((item) => item.session_id) || results[0];
      const selectedId = selected?.session_id || selectedSessionId;
      await refreshSessionsAndEvidence(selectedId);

      setSyncState({
        state: syncResultState(results),
        message: syncResultText(results),
        sessionId: selectedId,
        eventsCount: results.reduce(
          (sum, item) => sum + Number(item.events_count || 0),
          0,
        ),
        audioChunkCount: results.reduce(
          (sum, item) => sum + Number(item.audio_chunk_count || 0),
          0,
        ),
        bytesTotal: results.reduce(
          (sum, item) => sum + Number(item.audio_bytes_total || 0),
          0,
        ),
        updatedAt: Date.now(),
      });
      setActionMessage("同步完成，本地证据已重新读取");
    } catch (error: unknown) {
      setSyncState({
        state: "failed",
        message: errorMessage(error),
        updatedAt: Date.now(),
      });
      setActionMessage(`同步失败：${errorMessage(error)}`);
    } finally {
      setBusyAction(null);
    }
  }

  async function importSessionFile(): Promise<void> {
    setBusyAction("import-session");
    try {
      const path = await pickPath({
        title: "选择 Pebble events.jsonl",
        directory: false,
        fallbackPrompt: "events.jsonl 路径",
      });
      if (!path) return;

      const result = await invoke<PebbleSyncResult, Record<string, unknown>>(
        "sync_pebble_session_from_file",
        { path },
      );
      const selectedId = result.session_id || "";
      await refreshSessionsAndEvidence(selectedId);
      setSyncState({
        state: "synced",
        message: `文件导入 ${result.events_count || 0} events`,
        sessionId: selectedId,
        updatedAt: Date.now(),
      });
      setActionMessage("Session 文件已导入");
    } catch (error: unknown) {
      setActionMessage(`文件导入失败：${errorMessage(error)}`);
    } finally {
      setBusyAction(null);
    }
  }

  async function importAudio(): Promise<void> {
    if (!currentSession?.device_id || !currentSession.session_id) {
      setActionMessage("需要先选择包含 device_id 的 session");
      return;
    }

    setBusyAction("import-audio");
    try {
      const audioSourceDir = await pickPath({
        title: "选择 Pebble audio 目录",
        directory: true,
        fallbackPrompt: "audio 目录路径",
      });
      if (!audioSourceDir) return;

      const count = await invoke<number, Record<string, unknown>>(
        "import_pebble_audio",
        {
          deviceId: currentSession.device_id,
          sessionId: currentSession.session_id,
          audioSourceDir,
        },
      );
      await loadSessionEvidence(currentSession.session_id);
      setActionMessage(`已导入 ${count || 0} 个音频 chunk`);
    } catch (error: unknown) {
      setActionMessage(`音频导入失败：${errorMessage(error)}`);
    } finally {
      setBusyAction(null);
    }
  }

  function toggleStream(): void {
    if (streamPaused) {
      flushBufferedEvents();
      setStreamPaused(false);
      return;
    }
    setStreamPaused(true);
  }

  function flushBufferedEvents(): void {
    const buffered = bufferedEventsRef.current;
    if (buffered.length) {
      setEvents((current) => trimEvents([...current, ...buffered]));
    }
    bufferedEventsRef.current = [];
    setPausedEventCount(0);
  }

  function clearEvents(): void {
    eventKeysRef.current.clear();
    bufferedEventsRef.current = [];
    setPausedEventCount(0);
    setEvents([]);
  }

  return (
    <div className="flex h-full flex-col overflow-hidden bg-bg">
      <header className="border-b border-border bg-[linear-gradient(180deg,#FFFCF6_0%,#F4F1EA_100%)] px-6 py-4">
        <div className="flex flex-wrap items-start justify-between gap-4">
          <div className="min-w-0">
            <div className="mb-2 flex flex-wrap items-center gap-2">
              <StatusPill
                label={deviceStatus.online ? "在线" : "离线"}
                state={connectionState}
              />
              <span className="text-xs text-fg-tertiary">
                Pebble D1 硬件证据台
              </span>
            </div>
            <h1 className="text-2xl font-semibold text-fg">硬件同步与录制证据</h1>
            <p className="mt-1 max-w-3xl text-sm text-fg-secondary">
              连接、事件、SD 音频与桌面同步状态都从真实命令和事件流读取；缺证据时保持 pending。
            </p>
          </div>

          <div className="flex flex-wrap items-end justify-end gap-3">
            <EndpointControl
              value={deviceEndpoint}
              activeValue={endpoint || targetEndpoint}
              busy={busyAction === "connect"}
              onChange={setDeviceEndpoint}
              onSubmit={() => void connectDevice()}
              onUseDefault={() => setDeviceEndpoint(DEFAULT_DEVICE_BASE)}
              onUseFallback={() => setDeviceEndpoint(FALLBACK_AP_BASE)}
            />
            <div className="flex flex-wrap items-center justify-end gap-2">
              <ActionButton
                icon={Download}
                variant="primary"
                busy={busyAction === "sync"}
                onClick={() => void syncFromDevice()}
              >
                同步新数据
              </ActionButton>
              <IconButton
                icon={RefreshCw}
                label="刷新状态"
                busy={busyAction === "refresh"}
                onClick={() => void loadDevice()}
              />
              <ActionButton
                icon={Link2}
                busy={busyAction === "connect"}
                onClick={() => void connectDevice()}
              >
                连接
              </ActionButton>
              <IconButton
                icon={Unplug}
                label="断开设备轮询"
                busy={busyAction === "disconnect"}
                onClick={() => void disconnectDevice()}
              />
            </div>
          </div>
        </div>

        <div className="mt-4 grid gap-3 xl:grid-cols-[minmax(0,1fr)_minmax(340px,0.62fr)]">
          <div className="grid gap-2 md:grid-cols-4">
            <CommandFact
              label="Endpoint"
              value={endpoint || targetEndpoint}
              muted={!endpoint}
              icon={Server}
            />
            <CommandFact
              label="Device"
              value={deviceStatus.device_id || "device id pending"}
              muted={!deviceStatus.device_id}
              icon={Cpu}
            />
            <CommandFact
              label="Current Session"
              value={currentSession?.session_id || "session pending"}
              muted={!currentSession?.session_id}
              icon={Database}
            />
            <CommandFact
              label="Last Seen"
              value={formatTimeMs(deviceStatus.last_seen_ms) || "pending"}
              muted={!deviceStatus.last_seen_ms}
              icon={Clock3}
            />
          </div>

          <SyncStrip
            state={syncEvidenceState}
            label={syncLabel(syncState.state)}
            message={syncState.message || syncEvidence(syncState.state)}
            detail={syncProgressDetail(syncState)}
          />
        </div>

        {(actionMessage || lastRefreshAt) && (
          <div className="mt-3 flex flex-wrap items-center gap-3 text-xs text-fg-tertiary">
            {actionMessage && (
              <span aria-live="polite" className="text-fg-secondary">
                {actionMessage}
              </span>
            )}
            {lastRefreshAt && <span>刷新 {formatTimeMs(lastRefreshAt)}</span>}
          </div>
        )}
      </header>

      <div className="min-h-0 flex-1 overflow-y-auto px-6 py-5">
        <div className="mx-auto grid max-w-[1480px] gap-5">
          <section className="grid gap-3 sm:grid-cols-2 xl:grid-cols-5">
            {evidenceStats.map((item) => (
              <EvidenceStat key={item.label} {...item} />
            ))}
          </section>

          <div className="grid gap-5 xl:grid-cols-[minmax(0,1.38fr)_minmax(360px,0.82fr)]">
            <div className="grid min-w-0 gap-5">
              <ConsolePanel
                icon={Radio}
                title="设备遥测"
                subtitle="来自 /status 与桌面连接状态"
              >
                <div className="grid gap-4 lg:grid-cols-[240px_minmax(0,1fr)]">
                  <DeviceSchematic
                    online={deviceStatus.online}
                    sessionId={deviceStatus.session_id}
                    batteryPercent={batteryPercent}
                    endpoint={endpoint}
                  />
                  <div className="grid gap-2 sm:grid-cols-2">
                    <StatusRow
                      label="音频隐私"
                      value={privacyLabel(deviceStatus.privacy_audio)}
                      state={knownState(deviceStatus.privacy_audio)}
                    />
                    <StatusRow
                      label="录音状态"
                      value={recordingStatusEvidence(deviceStatus)}
                      state={recordingState}
                    />
                    <StatusRow
                      label="音频格式"
                      value={statusAudioFormat(deviceStatus)}
                      state={
                        hasNumber(deviceStatus.sample_rate)
                          ? "normal"
                          : "not_available"
                      }
                    />
                    <StatusRow
                      label="音频累计"
                      value={`${effectiveAudioChunkCount} chunks · ${bytesLabel({
                        bytes_total: audioBytesTotal,
                      })}`}
                      state={audioState}
                    />
                    {deviceStatus.last_audio_error && (
                      <StatusRow
                        label="音频错误"
                        value={deviceStatus.last_audio_error}
                        state="failed"
                      />
                    )}
                    <StatusRow
                      label="电池"
                      value={`${hasNumber(deviceStatus.battery?.percent) ? `${batteryPercent}%` : "不可用"} · ${
                        deviceStatus.battery?.charging ? "充电中" : "未充电/未知"
                      }`}
                      state={hasNumber(deviceStatus.battery?.percent) ? "normal" : "not_available"}
                    />
                    <StatusRow
                      label="存储"
                      value={`${deviceStatus.storage?.status || "不可用"} · ${storageCapacityLabel(
                        deviceStatus.storage,
                      )}`}
                      state={storageState}
                    />
                    <StatusRow
                      label="Wi-Fi"
                      value={wifiStatusLabel(deviceStatus.wifi, endpoint)}
                      state={wifiEvidenceState(deviceStatus.wifi, endpoint)}
                    />
                    <StatusRow
                      label="BLE Demo"
                      value={bleLabel(deviceStatus)}
                      state={deviceStatus.ble ? "pending" : "not_available"}
                    />
                    <StatusRow
                      label="固件"
                      value={deviceStatus.firmware?.version || "不可用"}
                      state={
                        deviceStatus.firmware?.version ? "normal" : "not_available"
                      }
                    />
                  </div>
                </div>
              </ConsolePanel>

              <ConsolePanel
                icon={Activity}
                title="实时设备流"
                subtitle="订阅 device-events，支持暂停缓冲"
                action={
                  <div className="flex flex-wrap items-center gap-2">
                    <SegmentedControl
                      items={FILTERS}
                      value={eventFilter}
                      onChange={setEventFilter}
                    />
                    <IconButton
                      icon={streamPaused ? Play : Pause}
                      label={streamPaused ? "继续事件流" : "暂停事件流"}
                      onClick={toggleStream}
                    />
                    <IconButton
                      icon={Trash2}
                      label="清空事件流"
                      onClick={clearEvents}
                    />
                  </div>
                }
              >
                {streamPaused && (
                  <div className="mb-3 rounded-[var(--radius-xs)] border border-warning/30 bg-warning/10 px-3 py-2 text-xs text-warm-700">
                    可见流已暂停，后台已缓冲 {pausedEventCount} 条新事件。
                  </div>
                )}
                {visibleEvents.length ? (
                  <div className="scrollbar-transient max-h-[286px] overflow-y-auto">
                    <div className="grid gap-1">
                      {visibleEvents.map((event) => (
                        <EventRow key={eventKey(event)} event={event} />
                      ))}
                    </div>
                  </div>
                ) : (
                  <EmptyState
                    icon={Activity}
                    title={deviceStatus.online ? "未收到 device-events" : "等待设备连接"}
                    detail={
                      deviceStatus.online
                        ? "轮询器已存在，但当前没有实时事件进入 React 状态。"
                        : "连接 Pebble D1 后会显示按钮、音频、电池、存储等事件。"
                    }
                  />
                )}
              </ConsolePanel>

              <ConsolePanel
                icon={Database}
                title="Session 同步"
                subtitle="本地 hardware_sessions 索引"
                action={
                  <div className="flex flex-wrap items-center gap-2">
                    <ActionButton
                      icon={Upload}
                      busy={busyAction === "import-session"}
                      onClick={() => void importSessionFile()}
                    >
                      文件导入
                    </ActionButton>
                    <ActionButton
                      icon={Download}
                      variant="primary"
                      busy={busyAction === "sync"}
                      onClick={() => void syncFromDevice()}
                    >
                      同步
                    </ActionButton>
                  </div>
                }
              >
                {sessions.length ? (
                  <div className="grid gap-2">
                    {sessions.map((session) => (
                      <SessionRow
                        key={session.session_id}
                        session={session}
                        selected={session.session_id === selectedSessionId}
                        onSelect={() => setSelectedSessionId(session.session_id)}
                      />
                    ))}
                  </div>
                ) : (
                  <EmptyState
                    icon={Database}
                    title={deviceStatus.online ? "本地暂无 session" : "未连接设备"}
                    detail={
                      deviceStatus.online
                        ? "可点击同步，从 /sessions 与 /sessions/{id}/events 拉取。"
                        : "本地没有可展示的硬件 session，连接或导入后会出现在这里。"
                    }
                  />
                )}
              </ConsolePanel>
            </div>

            <aside className="grid min-w-0 content-start gap-5">
              <ConsolePanel
                icon={ShieldCheck}
                title="当前 Session"
                subtitle="选中会触发 audio manifest 与 timeline 读取"
              >
                {currentSession ? (
                  <KeyValueGrid
                    items={[
                      ["Session ID", currentSession.session_id],
                      ["Device", currentSession.device_id || "unknown-device"],
                      ["开始", startLabel(currentSession)],
                      ["时长", durationLabel(currentSession)],
                      ["事件数", String(eventCount(currentSession))],
                      ["时间偏移", String(currentSession.device_time_offset_ms ?? "pending")],
                      [
                        "存储路径",
                        currentSession.storage_path ||
                          currentSession.timeline_path ||
                          "不可用",
                      ],
                    ]}
                  />
                ) : (
                  <EmptyState
                    icon={ShieldCheck}
                    title="Session 不可用"
                    detail="还没有设备当前 session 或本地同步记录。"
                  />
                )}
              </ConsolePanel>

              <ConsolePanel
                icon={FileAudio}
                title="音频与标记"
                subtitle="list_pebble_audio + mark_pressed 对齐"
                action={
                  <ActionButton
                    icon={Upload}
                    busy={busyAction === "import-audio"}
                    onClick={() => void importAudio()}
                  >
                    导入音频目录
                  </ActionButton>
                }
              >
                <AudioWaveform
                  chunks={audioChunks}
                  events={events}
                  marks={markEvents}
                  session={currentSession}
                />
                <div className="mt-3 flex flex-wrap items-center gap-2 text-xs text-fg-tertiary">
                  <StatusPill
                    label={recordingSummaryLabel(deviceStatus)}
                    state={recordingState}
                  />
                  <StatusPill
                    label={
                      audioChunks.length
                        ? "local chunks"
                        : deviceAudioChunkCount
                          ? "status chunks"
                          : "audio pending"
                    }
                    state={audioState}
                  />
                  <span>{statusAudioFormat(deviceStatus)}</span>
                  <span>marks:{markEvents.length}</span>
                  <span>chunks:{effectiveAudioChunkCount}</span>
                  <span>{bytesLabel({ bytes_total: audioBytesTotal })}</span>
                  {audioError && <span className="text-danger">{audioError}</span>}
                  {deviceStatus.last_audio_error && (
                    <span className="text-danger">{deviceStatus.last_audio_error}</span>
                  )}
                </div>
                <div className="mt-3 max-h-[172px] overflow-y-auto">
                  {audioChunks.length ? (
                    <div className="grid gap-1">
                      {audioChunks.map((chunk) => (
                        <AudioChunkRow key={String(chunk.chunk_id ?? chunk.file)} chunk={chunk} />
                      ))}
                    </div>
                  ) : (
                    <EmptyState
                      icon={FileAudio}
                      title="audio manifest 未同步"
                      detail={
                        currentSession
                          ? audioStatusFallbackDetail(
                              deviceAudioChunkCount,
                              audioBytesTotal,
                            )
                          : "需要先选择一个 session。"
                      }
                    />
                  )}
                </div>
              </ConsolePanel>

              <ConsolePanel
                icon={Server}
                title="Timeline"
                subtitle="read_pebble_timeline"
                action={
                  <IconButton
                    icon={RefreshCw}
                    label="重新读取 timeline"
                    busy={busyAction === "timeline"}
                    onClick={() => void loadSessionEvidence(selectedSessionId)}
                  />
                }
              >
                {timelineText ? (
                  <pre className="max-h-[180px] overflow-y-auto whitespace-pre-wrap break-words rounded-[var(--radius-xs)] border border-border bg-warm-50 px-3 py-2 font-mono text-[11px] leading-5 text-fg-secondary">
                    {timelinePreview(timelineText)}
                  </pre>
                ) : (
                  <EmptyState
                    icon={Server}
                    title="timeline pending"
                    detail={timelineError || "选中同步后的 session 才能读取 timeline.md。"}
                  />
                )}
              </ConsolePanel>

              <ConsolePanel icon={ListChecks} title="验证清单" subtitle="不把静态 fixture 当实机通过">
                <div className="grid gap-2">
                  <VerificationRow
                    label="设备状态"
                    state={connectionState}
                    evidence={deviceStatus.online ? deviceStatus.device_id : deviceStatus.storage?.status}
                  />
                  <VerificationRow
                    label="/status endpoint"
                    state={deviceStatus.online ? "normal" : connectionState}
                    evidence={deviceStatus.online ? formatTimeMs(deviceStatus.last_seen_ms) : "pending"}
                  />
                  <VerificationRow
                    label="/sessions ledger"
                    state={sessions.length ? "normal" : deviceStatus.online ? "pending" : "not_available"}
                    evidence={sessions.length ? `${sessions.length} local sessions` : "pending"}
                  />
                  <VerificationRow
                    label="device-events stream"
                    state={liveEventState}
                    evidence={events.length ? `${events.length} events` : "no event payload yet"}
                  />
                  <VerificationRow
                    label="ESP32 recording state"
                    state={recordingState}
                    evidence={recordingStatusEvidence(deviceStatus)}
                  />
                  <VerificationRow
                    label="SD audio files"
                    state={audioState}
                    evidence={
                      effectiveAudioChunkCount
                        ? `${effectiveAudioChunkCount} chunks · ${bytesLabel({
                            bytes_total: audioBytesTotal,
                          })}`
                        : "audio manifest pending"
                    }
                  />
                  <VerificationRow
                    label="UI click-through"
                    state="pending"
                    evidence="需要桌面端实测截图"
                  />
                  <VerificationRow
                    label="Live hardware M3"
                    state="pending"
                    evidence="真实 Pebble D1 录制传输仍待验证"
                  />
                </div>
              </ConsolePanel>
            </aside>
          </div>
        </div>
      </div>
    </div>
  );
}

function ConsolePanel({
  icon: Icon,
  title,
  subtitle,
  action,
  children,
}: {
  icon: LucideIcon;
  title: string;
  subtitle?: string;
  action?: ReactNode;
  children: ReactNode;
}): ReactElement {
  return (
    <section className="overflow-hidden rounded-[var(--radius-sm)] border border-border bg-surface">
      <div className="flex flex-wrap items-start justify-between gap-3 border-b border-border px-4 py-3">
        <div className="flex min-w-0 items-start gap-3">
          <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-[var(--radius-xs)] border border-border bg-warm-50 text-primary">
            <Icon className="h-4 w-4" aria-hidden />
          </div>
          <div className="min-w-0">
            <h2 className="text-sm font-semibold text-fg">{title}</h2>
            {subtitle && (
              <p className="mt-0.5 truncate text-xs text-fg-tertiary">
                {subtitle}
              </p>
            )}
          </div>
        </div>
        {action}
      </div>
      <div className="p-4">{children}</div>
    </section>
  );
}

function EvidenceStat({
  label,
  value,
  detail,
  icon: Icon,
  state,
}: {
  label: string;
  value: string;
  detail: string;
  icon: LucideIcon;
  state: EvidenceState;
}): ReactElement {
  const tone = STATE_STYLE[state];
  return (
    <div className="relative overflow-hidden rounded-[var(--radius-sm)] border border-border bg-surface p-3">
      <div className={`absolute inset-x-0 top-0 h-0.5 ${tone.rail}`} />
      <div className="flex items-start justify-between gap-3">
        <div className="min-w-0">
          <div className="text-xs text-fg-tertiary">{label}</div>
          <div className="mt-1 truncate font-mono text-lg font-semibold text-fg">
            {value}
          </div>
        </div>
        <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-[var(--radius-xs)] border border-border bg-warm-50 text-fg-secondary">
          <Icon className="h-4 w-4" aria-hidden />
        </div>
      </div>
      <div className="mt-2 truncate text-xs text-fg-tertiary">{detail}</div>
    </div>
  );
}

function EndpointControl({
  value,
  activeValue,
  busy,
  onChange,
  onSubmit,
  onUseDefault,
  onUseFallback,
}: {
  value: string;
  activeValue: string;
  busy?: boolean;
  onChange: (value: string) => void;
  onSubmit: () => void;
  onUseDefault: () => void;
  onUseFallback: () => void;
}): ReactElement {
  return (
    <div className="grid min-w-[280px] max-w-[420px] gap-1">
      <div className="flex items-center justify-between gap-3">
        <label
          htmlFor="pebble-device-endpoint"
          className="text-[11px] font-medium uppercase tracking-normal text-fg-tertiary"
        >
          目标地址
        </label>
        <span className="truncate font-mono text-[11px] text-fg-muted">
          {activeValue}
        </span>
      </div>
      <div className="flex h-10 items-center gap-2 rounded-[var(--radius-xs)] border border-border bg-surface px-2 focus-within:border-focus">
        <Server className="h-4 w-4 shrink-0 text-fg-muted" aria-hidden />
        <input
          id="pebble-device-endpoint"
          value={value}
          spellCheck={false}
          placeholder={DEFAULT_DEVICE_BASE}
          className="min-w-0 flex-1 bg-transparent font-mono text-xs text-fg outline-none placeholder:text-fg-muted"
          onChange={(event) => onChange(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter" && !busy) {
              onSubmit();
            }
          }}
        />
      </div>
      <div className="inline-flex h-7 w-fit items-center overflow-hidden rounded-[var(--radius-xs)] border border-border bg-warm-50">
        <button
          type="button"
          className={`px-2 text-[11px] transition-colors ${
            normalizeDeviceEndpoint(value) === DEFAULT_DEVICE_BASE
              ? "bg-primary-soft text-primary"
              : "text-fg-tertiary hover:bg-warm-100"
          }`}
          onClick={onUseDefault}
        >
          mDNS
        </button>
        <button
          type="button"
          className={`border-l border-border px-2 text-[11px] transition-colors ${
            normalizeDeviceEndpoint(value) === FALLBACK_AP_BASE
              ? "bg-primary-soft text-primary"
              : "text-fg-tertiary hover:bg-warm-100"
          }`}
          onClick={onUseFallback}
        >
          AP
        </button>
      </div>
    </div>
  );
}

function CommandFact({
  label,
  value,
  icon: Icon,
  muted,
}: {
  label: string;
  value: string;
  icon: LucideIcon;
  muted?: boolean;
}): ReactElement {
  return (
    <div className="min-w-0 rounded-[var(--radius-xs)] border border-border bg-surface px-3 py-2">
      <div className="flex items-center gap-2 text-xs text-fg-tertiary">
        <Icon className="h-3.5 w-3.5" aria-hidden />
        <span>{label}</span>
      </div>
      <div
        className={`mt-1 truncate font-mono text-xs ${
          muted ? "text-fg-muted" : "text-fg"
        }`}
      >
        {value}
      </div>
    </div>
  );
}

function SyncStrip({
  state,
  label,
  message,
  detail,
}: {
  state: EvidenceState;
  label: string;
  message: string;
  detail: string;
}): ReactElement {
  const tone = STATE_STYLE[state];
  return (
    <div
      aria-live="polite"
      className={`grid gap-2 rounded-[var(--radius-xs)] border px-3 py-2 ${tone.badge}`}
    >
      <div className="flex items-center justify-between gap-3">
        <div className="flex items-center gap-2">
          <span className={`h-2 w-2 rounded-full ${tone.dot}`} />
          <span className="text-xs font-semibold">{label}</span>
        </div>
        <span className="font-mono text-[11px]">{detail}</span>
      </div>
      <div className="truncate text-xs">{message}</div>
    </div>
  );
}

function DeviceSchematic({
  online,
  sessionId,
  batteryPercent,
  endpoint,
}: {
  online: boolean;
  sessionId: string;
  batteryPercent: number;
  endpoint: string;
}): ReactElement {
  return (
    <div className="rounded-[var(--radius-sm)] border border-warm-700 bg-warm-950 p-4 text-warm-50">
      <div className="flex items-center justify-between gap-3">
        <div className="text-xs text-warm-300">Pebble D1</div>
        <span
          className={`h-2 w-2 rounded-full ${
            online ? "bg-success" : "bg-warm-500"
          }`}
        />
      </div>
      <div className="mt-4 flex items-center justify-center">
        <div className="relative h-32 w-24 rounded-[22px] border border-warm-500 bg-[linear-gradient(145deg,#3A3832,#141413)] p-3 shadow-[inset_0_0_0_1px_rgba(255,255,255,0.06)]">
          <div className="flex h-14 flex-col items-center justify-center rounded-[var(--radius-xs)] border border-warm-600 bg-warm-900 text-center">
            <span className="font-mono text-lg font-semibold">
              {online ? "D1" : "--"}
            </span>
            <span className="mt-0.5 max-w-[68px] truncate text-[10px] text-warm-300">
              {sessionId || "no session"}
            </span>
          </div>
          <div className="absolute left-1/2 top-[86px] h-2.5 w-2.5 -translate-x-1/2 rounded-full border border-warm-500 bg-warm-800" />
          <div className="absolute bottom-3 left-1/2 h-1.5 w-8 -translate-x-1/2 rounded-full bg-warm-700" />
        </div>
      </div>
      <div className="mt-4">
        <div className="flex items-center justify-between text-[11px] text-warm-300">
          <span>Battery</span>
          <span>{batteryPercent}%</span>
        </div>
        <div className="mt-1 h-1.5 overflow-hidden rounded-full bg-warm-800">
          <div
            className="h-full rounded-full bg-success transition-[width] duration-200"
            style={{ width: `${batteryPercent}%` }}
          />
        </div>
      </div>
      <div className="mt-3 truncate font-mono text-[11px] text-warm-300">
        {endpoint || "endpoint pending"}
      </div>
    </div>
  );
}

function StatusRow({
  label,
  value,
  state,
}: {
  label: string;
  value: string;
  state: EvidenceState;
}): ReactElement {
  const tone = STATE_STYLE[state];
  return (
    <div className="flex min-h-12 items-center justify-between gap-3 rounded-[var(--radius-xs)] border border-border bg-warm-50 px-3 py-2">
      <div className="flex min-w-0 items-center gap-2">
        <span className={`h-2 w-2 shrink-0 rounded-full ${tone.dot}`} />
        <span className="shrink-0 text-xs text-fg-secondary">{label}</span>
      </div>
      <span className="min-w-0 truncate text-right text-xs font-medium text-fg">
        {value}
      </span>
    </div>
  );
}

function SegmentedControl({
  items,
  value,
  onChange,
}: {
  items: readonly { key: string; label: string }[];
  value: string;
  onChange: (value: string) => void;
}): ReactElement {
  return (
    <div className="inline-flex overflow-hidden rounded-[var(--radius-xs)] border border-border bg-warm-50">
      {items.map((item) => (
        <button
          key={item.key}
          type="button"
          className={`min-h-9 px-2.5 text-xs font-medium transition-colors ${
            value === item.key
              ? "bg-primary text-white"
              : "text-fg-secondary hover:bg-warm-200"
          }`}
          onClick={() => onChange(item.key)}
        >
          {item.label}
        </button>
      ))}
    </div>
  );
}

function ActionButton({
  icon: Icon,
  children,
  onClick,
  busy,
  variant = "secondary",
}: {
  icon: LucideIcon;
  children: ReactNode;
  onClick: () => void;
  busy?: boolean;
  variant?: "primary" | "secondary";
}): ReactElement {
  return (
    <button
      type="button"
      disabled={busy}
      className={`inline-flex min-h-10 items-center justify-center gap-2 rounded-[var(--radius-xs)] px-3 text-xs font-medium transition-colors focus-visible:outline focus-visible:outline-2 focus-visible:outline-focus disabled:cursor-wait disabled:opacity-70 ${
        variant === "primary"
          ? "bg-primary text-white hover:bg-primary-hover"
          : "border border-border bg-surface text-fg-secondary hover:bg-warm-200 hover:text-fg"
      }`}
      onClick={onClick}
    >
      <Icon className={`h-3.5 w-3.5 ${busy ? "animate-spin" : ""}`} aria-hidden />
      <span>{children}</span>
    </button>
  );
}

function IconButton({
  icon: Icon,
  label,
  onClick,
  busy,
}: {
  icon: LucideIcon;
  label: string;
  onClick: () => void;
  busy?: boolean;
}): ReactElement {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      disabled={busy}
      className="inline-flex h-10 w-10 items-center justify-center rounded-[var(--radius-xs)] border border-border bg-surface text-fg-secondary transition-colors hover:bg-warm-200 hover:text-fg focus-visible:outline focus-visible:outline-2 focus-visible:outline-focus disabled:cursor-wait disabled:opacity-70"
      onClick={onClick}
    >
      <Icon className={`h-4 w-4 ${busy ? "animate-spin" : ""}`} aria-hidden />
    </button>
  );
}

function EventRow({ event }: { event: DeviceEvent }): ReactElement {
  return (
    <div className="grid min-h-9 grid-cols-[80px_104px_minmax(0,1fr)_56px] items-center gap-2 rounded-[var(--radius-xs)] border border-border bg-warm-50 px-2 py-1 text-xs">
      <span className="font-mono text-fg-muted">
        {timestampOrOffsetLabel(event.ts_ms)}
      </span>
      <span className="truncate font-medium text-fg">
        {EVENT_LABELS[event.event_type || ""] || event.event_type || "事件"}
      </span>
      <span className="truncate text-fg-secondary">{eventDetails(event)}</span>
      <span className="text-right text-fg-muted">{sourceLabel(event)}</span>
    </div>
  );
}

function SessionRow({
  session,
  selected,
  onSelect,
}: {
  session: DeviceSession;
  selected: boolean;
  onSelect: () => void;
}): ReactElement {
  return (
    <button
      type="button"
      className={`grid min-h-[64px] w-full grid-cols-[minmax(0,1fr)_auto] items-center gap-3 rounded-[var(--radius-xs)] border px-3 py-2 text-left transition-colors ${
        selected
          ? "border-primary bg-primary-soft"
          : "border-border bg-warm-50 hover:bg-warm-100"
      }`}
      onClick={onSelect}
    >
      <div className="min-w-0">
        <div className="truncate font-mono text-sm font-semibold text-fg">
          {session.session_id || "unknown-session"}
        </div>
        <div className="mt-1 truncate text-xs text-fg-tertiary">
          {session.device_id || "unknown-device"} · events:{eventCount(session)} ·{" "}
          {durationLabel(session)}
        </div>
      </div>
      <div className="flex items-center gap-2">
        <StatusPill label={session.sync_state || "local"} state="normal" />
        <ChevronRight className="h-4 w-4 text-fg-muted" aria-hidden />
      </div>
    </button>
  );
}

function KeyValueGrid({
  items,
}: {
  items: readonly (readonly [string, string])[];
}): ReactElement {
  return (
    <div className="grid gap-3">
      {items.map(([label, value]) => (
        <div
          key={label}
          className="grid grid-cols-[112px_minmax(0,1fr)] gap-3 border-b border-border-soft pb-2 last:border-b-0 last:pb-0"
        >
          <span className="text-xs text-fg-tertiary">{label}</span>
          <span className="min-w-0 break-words font-mono text-xs text-fg">
            {value || "pending"}
          </span>
        </div>
      ))}
    </div>
  );
}

function AudioWaveform({
  chunks,
  events,
  marks,
  session,
}: {
  chunks: AudioChunk[];
  events: DeviceEvent[];
  marks: DeviceEvent[];
  session: DeviceSession | null;
}): ReactElement {
  const bars = waveformBars(chunks, events);
  const range = audioRange(chunks, marks, session);
  return (
    <div className="relative h-24 overflow-hidden rounded-[var(--radius-xs)] border border-border bg-warm-50 px-3 py-3">
      <div className="flex h-full items-end gap-1">
        {bars.map((height, index) => (
          <span
            key={`${index}-${height}`}
            className={`flex-1 rounded-t-[2px] ${
              chunks.length || events.some((event) => event.event_type === "audio_level")
                ? "bg-primary/70"
                : "bg-warm-300"
            }`}
            style={{ height }}
          />
        ))}
      </div>
      {range &&
        marks.map((event) => (
          <span
            key={`mark-${eventKey(event)}`}
            className="absolute bottom-2 top-2 w-px bg-warning"
            style={{
              left: `${clamp(
                ((Number(event.ts_ms || 0) - range.start) /
                  Math.max(1, range.end - range.start)) *
                  100,
                0,
                100,
              )}%`,
            }}
          />
        ))}
    </div>
  );
}

function AudioChunkRow({ chunk }: { chunk: AudioChunk }): ReactElement {
  return (
    <div className="grid min-h-9 grid-cols-[minmax(0,1fr)_72px_76px_104px] items-center gap-2 rounded-[var(--radius-xs)] border border-border bg-warm-50 px-2 py-1 text-xs">
      <span className="min-w-0 truncate font-mono text-fg">
        {chunk.file || `chunk_${chunk.chunk_id ?? "unknown"}`}
      </span>
      <span className="text-fg-tertiary">
        {audioChunkDuration(chunk)}
      </span>
      <span className="text-fg-tertiary">
        {bytesLabel({ bytes_total: chunk.byte_size })}
      </span>
      <span className="text-right text-fg-tertiary">{audioFormat(chunk)}</span>
    </div>
  );
}

function VerificationRow({
  label,
  state,
  evidence,
}: {
  label: string;
  state: EvidenceState;
  evidence?: string;
}): ReactElement {
  const tone = STATE_STYLE[state];
  return (
    <div className="grid grid-cols-[minmax(0,1fr)_92px] items-start gap-3 rounded-[var(--radius-xs)] border border-border bg-warm-50 px-3 py-2">
      <div className="min-w-0">
        <div className="text-xs font-medium text-fg">{label}</div>
        <div className="mt-0.5 truncate text-[11px] text-fg-tertiary">
          {evidence || "pending"}
        </div>
      </div>
      <div className={`inline-flex items-center justify-center gap-1 rounded-[var(--radius-xs)] border px-2 py-1 text-[11px] ${tone.badge}`}>
        {state === "normal" ? (
          <CheckCircle2 className="h-3 w-3" aria-hidden />
        ) : state === "failed" ? (
          <AlertTriangle className="h-3 w-3" aria-hidden />
        ) : (
          <Circle className="h-3 w-3" aria-hidden />
        )}
        <span>{stateLabel(state)}</span>
      </div>
    </div>
  );
}

function EmptyState({
  icon: Icon,
  title,
  detail,
}: {
  icon: LucideIcon;
  title: string;
  detail: string;
}): ReactElement {
  return (
    <div className="flex min-h-[92px] items-center gap-3 rounded-[var(--radius-xs)] border border-dashed border-border bg-warm-50 px-3 py-3">
      <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-[var(--radius-xs)] border border-border bg-surface text-fg-muted">
        <Icon className="h-4 w-4" aria-hidden />
      </div>
      <div className="min-w-0">
        <div className="text-sm font-medium text-fg">{title}</div>
        <div className="mt-0.5 text-xs text-fg-tertiary">{detail}</div>
      </div>
    </div>
  );
}

function StatusPill({
  label,
  state,
}: {
  label: string;
  state: EvidenceState;
}): ReactElement {
  const tone = STATE_STYLE[state];
  return (
    <span
      className={`inline-flex min-h-6 items-center gap-1.5 rounded-[var(--radius-xs)] border px-2 text-[11px] font-medium ${tone.badge}`}
    >
      <span className={`h-1.5 w-1.5 rounded-full ${tone.dot}`} />
      {label}
    </span>
  );
}

function offlineStatus(message: string): DeviceStatus {
  return {
    device_id: "",
    session_id: "",
    privacy_audio: "unknown",
    recording_state: "offline",
    audio_active: false,
    sample_rate: 0,
    bits: 0,
    channels: 0,
    audio_chunk_count: 0,
    audio_bytes_total: 0,
    last_audio_error: "",
    battery: { adc_raw: 0, vbat: 0, percent: 0 },
    storage: { status: message || "offline" },
    wifi: { ip: "" },
    ble: undefined,
    firmware: undefined,
    online: false,
    last_seen_ms: Date.now(),
  };
}

function normalizeEvents(payload: DeviceEvent | DeviceEvent[]): DeviceEvent[] {
  return (Array.isArray(payload) ? payload : [payload]).filter(Boolean);
}

function registerEvent(keys: Set<string>, event: DeviceEvent): boolean {
  const key = eventKey(event);
  if (keys.has(key)) return false;
  keys.add(key);
  return true;
}

function trimEvents(next: DeviceEvent[]): DeviceEvent[] {
  return next.slice(-MAX_EVENTS);
}

function eventKey(event: DeviceEvent): string {
  return [
    event.session_id || "session",
    event.seq ?? event.ts_ms ?? "time",
    event.event_type || "event",
    event.frame ?? "",
  ].join(":");
}

function preferredSessionId(
  current: string,
  status: DeviceStatus,
  sessions: DeviceSession[],
): string {
  if (current && (sessions.some((s) => s.session_id === current) || current === status.session_id)) {
    return current;
  }
  if (status.session_id) return status.session_id;
  return sessions[0]?.session_id || "";
}

function currentSessionFrom(
  sessions: DeviceSession[],
  selectedSessionId: string,
  status: DeviceStatus,
): DeviceSession | null {
  return (
    sessions.find((session) => session.session_id === selectedSessionId) ||
    (status.session_id
      ? {
          device_id: status.device_id,
          session_id: status.session_id,
        }
      : null) ||
    sessions[0] ||
    null
  );
}

function preserveSyncState(state: SyncState): boolean {
  return ["syncing", "failed", "partial", "synced"].includes(state.state);
}

function deriveSyncState(
  status: DeviceStatus,
  sessions: DeviceSession[],
): SyncState {
  if (!status?.online) return { state: "no_device", message: "无设备连接" };
  if (!sessions.length) {
    return { state: "no_sessions", message: "设备在线，但本地还没有 session 证据" };
  }
  return { state: "new_data", message: "可检查设备端新数据" };
}

function syncStateFromProgress(progress: PebbleSyncProgress): SyncState {
  return {
    state: progress.status || progress.state || "syncing",
    message: syncProgressText(progress),
    sessionId: progress.session_id,
    eventsCount: progress.events_count,
    audioChunkCount: progress.audio_chunk_count,
    bytesTotal: progress.bytes_total,
    updatedAt: Date.now(),
  };
}

function syncProgressText(progress: PebbleSyncProgress): string {
  return [
    progress.message,
    progress.session_id,
    progress.events_count != null ? `${progress.events_count} events` : null,
    progress.audio_chunk_count != null ? `${progress.audio_chunk_count} chunks` : null,
  ]
    .filter(Boolean)
    .join(" · ") || "sync progress pending";
}

function syncProgressDetail(sync: SyncState): string {
  return [
    sync.eventsCount != null ? `${sync.eventsCount} ev` : null,
    sync.audioChunkCount != null ? `${sync.audioChunkCount} audio` : null,
    sync.bytesTotal ? bytesLabel({ bytes_total: sync.bytesTotal }) : null,
  ]
    .filter(Boolean)
    .join(" · ") || "progress";
}

function isTerminalSync(state?: string): boolean {
  return ["synced", "partial", "failed", "not_available"].includes(state || "");
}

function syncResultState(results: PebbleSyncResult[]): string {
  if (results.some((result) => result.audio_status === "failed")) return "partial";
  return "synced";
}

function syncResultText(results: PebbleSyncResult[]): string {
  const eventsCount = results.reduce(
    (sum, item) => sum + Number(item.events_count || 0),
    0,
  );
  const audioCount = results.reduce(
    (sum, item) => sum + Number(item.audio_chunk_count || 0),
    0,
  );
  const firstSession = results.find((item) => item.session_id)?.session_id;
  return [
    `${results.length} sessions`,
    `${eventsCount} events`,
    `${audioCount} audio chunks`,
    firstSession,
  ]
    .filter(Boolean)
    .join(" · ");
}

function syncLabel(state: string): string {
  const labels: Record<string, string> = {
    no_device: "无设备",
    no_sessions: "无 session",
    new_data: "待同步",
    syncing: "同步中",
    synced: "已同步",
    partial: "部分同步",
    failed: "失败",
    not_available: "不可用",
    pending: "pending",
  };
  return labels[state] || state || "pending";
}

function syncEvidence(state: string): string {
  if (state === "failed") return "可重试";
  if (state === "synced") return "本地 session 已刷新";
  if (state === "syncing") return "设备同步命令运行中";
  if (state === "no_sessions") return "等待 /sessions 或文件导入";
  return "pending";
}

function syncStateToEvidence(state: string): EvidenceState {
  if (state === "synced") return "normal";
  if (state === "syncing") return "syncing";
  if (state === "partial") return "partial";
  if (state === "failed") return "failed";
  if (state === "not_available") return "not_available";
  return "pending";
}

function connectionEvidenceState(status: DeviceStatus): EvidenceState {
  if (status.online) return "normal";
  if (status.storage?.status?.includes("浏览器预览")) return "not_available";
  if (status.storage?.status && !["未连接", "已断开", "offline"].includes(status.storage.status)) {
    return "failed";
  }
  return "pending";
}

function audioEvidenceState(
  chunks: AudioChunk[],
  session: DeviceSession | null,
  error: string | null,
  status: DeviceStatus,
): EvidenceState {
  if (chunks.length) return "normal";
  if (Number(status.audio_chunk_count || 0) || Number(status.audio_bytes_total || 0)) {
    return "partial";
  }
  if (status.audio_active) return "syncing";
  if (status.last_audio_error) return "failed";
  if (error) return "pending";
  return session ? "pending" : "not_available";
}

function recordingEvidenceState(status: DeviceStatus): EvidenceState {
  const state = status.recording_state || "";
  if (!status.online) return "not_available";
  if (status.last_audio_error || state === "failed") return "failed";
  if (status.audio_active || state === "recording") return "syncing";
  if (state.startsWith("blocked_")) return "partial";
  if (state && state !== "unknown") return "normal";
  return "pending";
}

function recordingSummaryLabel(status: DeviceStatus): string {
  if (!status.online) return "OFFLINE";
  if (status.audio_active || status.recording_state === "recording") return "REC";
  return (status.recording_state || "pending").toUpperCase();
}

function recordingStatusEvidence(status: DeviceStatus): string {
  return [
    status.recording_state || "pending",
    status.audio_active ? "audio active" : "audio idle",
    status.last_audio_error || null,
  ]
    .filter(Boolean)
    .join(" · ");
}

function statusAudioFormat(status: DeviceStatus): string {
  if (!hasNumber(status.sample_rate)) return "format pending";
  return `${status.sample_rate}Hz · ${status.bits || "?"}bit · ${
    status.channels || "?"
  }ch`;
}

function audioSummaryDetail(
  status: DeviceStatus,
  chunkCount: number,
  bytesTotal: number,
): string {
  return [
    recordingStatusEvidence(status),
    `${chunkCount} chunks`,
    bytesLabel({ bytes_total: bytesTotal }),
  ]
    .filter(Boolean)
    .join(" · ");
}

function audioStatusFallbackDetail(chunkCount: number, bytesTotal: number): string {
  if (chunkCount || bytesTotal) {
    return `/status 已报告 ${chunkCount} chunks · ${bytesLabel({
      bytes_total: bytesTotal,
    })}，本地 manifest 仍待同步。`;
  }
  return "同步命令会尝试拉取 /audio/manifest 与 raw chunk。";
}

function storageEvidenceState(storage?: DeviceStatus["storage"]): EvidenceState {
  const status = storage?.status || "";
  if (!status) return "not_available";
  if (["ready", "ok", "mounted"].includes(status.toLowerCase())) return "normal";
  if (status.includes("failed") || status.includes("error")) return "failed";
  return "pending";
}

function wifiEvidenceState(
  wifi: DeviceStatus["wifi"],
  endpoint: string,
): EvidenceState {
  if (wifi?.sta_connected || endpoint) return "normal";
  if (wifi?.ap_active) return "partial";
  if (wifi?.status?.includes("failed")) return "failed";
  return "not_available";
}

function wifiStatusLabel(wifi: DeviceStatus["wifi"], endpoint: string): string {
  if (!wifi) return endpoint || "不可用";
  const mode = wifi.mode || "unknown";
  const address = endpoint || wifi.ip || wifi.sta_ip || wifi.ap_ip || "";
  const status = wifi.status || (wifi.sta_connected ? "sta_connected" : "");
  return [mode, status, address].filter(Boolean).join(" · ") || "不可用";
}

function knownState(value?: string): EvidenceState {
  return value && value !== "unknown" ? "normal" : "pending";
}

function eventGroup(event: DeviceEvent): string {
  const type = event.event_type || "";
  if (type.includes("mark") || type.includes("record")) return "mark";
  if (type.includes("audio")) return "audio";
  if (type.includes("hid")) return "hid";
  return "status";
}

function eventDetails(event: DeviceEvent): string {
  return [
    event.seq != null ? `#${event.seq}` : null,
    event.frame != null ? `frame ${event.frame}` : null,
    event.rms != null ? `rms ${formatNumber(event.rms)}` : null,
    event.peak != null ? `peak ${formatNumber(event.peak)}` : null,
    event.vbat != null ? `vbat ${formatNumber(event.vbat)}` : null,
    event.percent_bucket != null ? `% ${event.percent_bucket}` : null,
    event.status ? `status ${event.status}` : null,
    event.action ? `action ${event.action}` : null,
  ]
    .filter(Boolean)
    .join(" · ") || "raw device fact";
}

function sourceLabel(event: DeviceEvent): string {
  const group = eventGroup(event);
  if (group === "mark") return "用户";
  if (group === "hid") return "系统";
  return "设备";
}

function connectionStateLabel(state: DeviceConnectionState): string {
  if (!state?.state) return "未连接";
  if (state.state === "connected") return `已连接 ${state.ip || ""}`.trim();
  if (state.state === "connecting") return `连接中 ${state.ip || ""}`.trim();
  return "未连接";
}

function normalizeDeviceEndpoint(value: string): string {
  const trimmed = (value || "").trim().replace(/\/+$/, "");
  if (!trimmed) return DEFAULT_DEVICE_BASE;
  if (trimmed.startsWith("http://") || trimmed.startsWith("https://")) {
    return trimmed;
  }
  return `http://${trimmed}`;
}

function endpointLabel(state: DeviceConnectionState, status: DeviceStatus): string {
  const ip =
    state?.ip || status?.wifi?.ip || status?.wifi?.sta_ip || status?.wifi?.ap_ip;
  return ip ? (ip.startsWith("http") ? ip : `http://${ip}`) : "";
}

function privacyLabel(value?: string): string {
  if (value === "enabled") return "音频启用";
  if (value === "disabled") return "音频禁用";
  return "pending";
}

function bleLabel(status: DeviceStatus): string {
  if (!status?.ble) return "不可用";
  return `${status.ble.connected ? "已连接" : "pending"} · demo ${
    status.ble.demo_enabled ? "开" : "关"
  }`;
}

function eventCount(session: DeviceSession): number {
  return Number(session.event_count ?? session.events_count ?? 0);
}

function startLabel(session: DeviceSession): string {
  if (hasNumber(session.started_at_ms)) {
    return timestampOrOffsetLabel(session.started_at_ms);
  }
  if (hasNumber(session.first_event_ts_ms)) {
    return timestampOrOffsetLabel(session.first_event_ts_ms);
  }
  return "pending";
}

function durationLabel(session: DeviceSession): string {
  if (hasNumber(session.duration_ms)) return durationMs(Number(session.duration_ms));
  if (hasNumber(session.first_event_ts_ms) && hasNumber(session.last_event_ts_ms)) {
    return durationMs(
      Number(session.last_event_ts_ms) - Number(session.first_event_ts_ms),
    );
  }
  return "pending";
}

function durationMs(ms: number): string {
  const total = Math.max(0, Math.floor(Number(ms || 0) / 1000));
  return `${Math.floor(total / 60)}m ${String(total % 60).padStart(2, "0")}s`;
}

function audioFormat(chunk: AudioChunk): string {
  return `${chunk.sample_rate || "pending"}Hz · ${chunk.bits || "?"}bit · ${
    chunk.channels || "?"
  }ch`;
}

function audioChunkDuration(chunk: AudioChunk): string {
  if (hasNumber(chunk.duration_ms)) return durationMs(Number(chunk.duration_ms));
  return durationMs(Number(chunk.end_ts_ms || 0) - Number(chunk.start_ts_ms || 0));
}

function audioRange(
  chunks: AudioChunk[],
  marks: DeviceEvent[],
  session: DeviceSession | null,
): { start: number; end: number } | null {
  const starts = chunks
    .map((chunk) => chunk.start_ts_ms)
    .concat(marks.map((event) => event.ts_ms), [session?.first_event_ts_ms])
    .filter(hasNumber)
    .map(Number);
  const ends = chunks
    .map((chunk) => chunk.end_ts_ms)
    .concat(marks.map((event) => event.ts_ms), [session?.last_event_ts_ms])
    .filter(hasNumber)
    .map(Number);
  return starts.length && ends.length
    ? { start: Math.min(...starts), end: Math.max(...ends) }
    : null;
}

function waveformBars(chunks: AudioChunk[], events: DeviceEvent[]): string[] {
  const audioLevels = events
    .filter((event) => event.event_type === "audio_level")
    .slice(-36);
  if (audioLevels.length) {
    return audioLevels.map((event) => {
      const value = Number(event.rms ?? event.peak ?? 1);
      return `${clamp(value, 8, 72)}%`;
    });
  }
  if (chunks.length) {
    return chunks.slice(0, 36).map((chunk) => {
      const duration = Number(chunk.end_ts_ms || 0) - Number(chunk.start_ts_ms || 0);
      return `${clamp(18 + duration / 600, 18, 76)}%`;
    });
  }
  return Array.from({ length: 18 }, (_, index) => `${14 + (index % 5) * 4}%`);
}

function storageCapacityLabel(storage?: DeviceStatus["storage"]): string {
  if (!storage) return "不可用";
  const free = storage.free_bytes;
  const total = storage.total_bytes ?? storage.bytes_total;
  if (hasNumber(free) && hasNumber(total)) {
    return `${bytesLabel({ bytes_total: free })} free / ${bytesLabel({
      bytes_total: total,
    })}`;
  }
  return bytesLabel({ bytes_total: total });
}

function bytesLabel(value: Record<string, unknown>): string {
  const bytes =
    value.bytes_total ??
    value.total_bytes ??
    value.audio_bytes_total ??
    (value.storage as Record<string, unknown> | undefined)?.total_bytes;
  if (!hasNumber(bytes)) return "不可用";
  const num = Number(bytes);
  if (num >= 1073741824) return `${(num / 1073741824).toFixed(1)} GB`;
  if (num >= 1048576) return `${(num / 1048576).toFixed(1)} MB`;
  if (num >= 1024) return `${(num / 1024).toFixed(1)} KB`;
  return `${num} B`;
}

function timelinePreview(value: string): string {
  const lines = value.split(/\r?\n/).filter((line) => line.trim().length > 0);
  return lines.slice(0, 14).join("\n");
}

function formatTimeMs(value?: number | null): string {
  const num = Number(value || 0);
  if (!num) return "";
  const date = new Date(num);
  if (Number.isNaN(date.getTime())) return `${num}ms`;
  return `${String(date.getHours()).padStart(2, "0")}:${String(
    date.getMinutes(),
  ).padStart(2, "0")}:${String(date.getSeconds()).padStart(2, "0")}`;
}

function timestampOrOffsetLabel(value?: number | null): string {
  const num = Number(value || 0);
  if (!num) return "-";
  return num > 946684800000 ? formatTimeMs(num) : `${num}ms`;
}

function stateLabel(state: EvidenceState): string {
  const labels: Record<EvidenceState, string> = {
    normal: "normal",
    pending: "pending",
    syncing: "syncing",
    partial: "partial",
    failed: "failed",
    not_available: "n/a",
  };
  return labels[state];
}

function formatNumber(value: number): string {
  return Number.isInteger(value) ? String(value) : value.toFixed(2);
}

function errorMessage(error: unknown): string {
  const message = error instanceof Error ? error.message : String(error || "unknown error");
  if (
    message.includes("reading 'invoke'") ||
    message.includes("reading \"invoke\"")
  ) {
    return "浏览器预览无 Tauri 运行时";
  }
  if (message.includes("transformCallback")) {
    return "浏览器预览无 Tauri 事件总线";
  }
  return message;
}

function hasNumber(value: unknown): boolean {
  return value != null && value !== "" && !Number.isNaN(Number(value));
}

function clamp(value: number, min: number, max: number): number {
  return Number.isNaN(value) ? min : Math.max(min, Math.min(max, value));
}

async function pickPath({
  title,
  directory,
  fallbackPrompt,
}: {
  title: string;
  directory: boolean;
  fallbackPrompt: string;
}): Promise<string | null> {
  try {
    const dialog = await import("@tauri-apps/plugin-dialog");
    const selected = await dialog.open({
      title,
      directory,
      multiple: false,
    });
    if (Array.isArray(selected)) return selected[0] || null;
    return typeof selected === "string" ? selected : null;
  } catch {
    return window.prompt(fallbackPrompt);
  }
}
