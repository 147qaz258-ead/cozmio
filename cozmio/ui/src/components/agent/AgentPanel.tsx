/**
 * OfficePanel — Marvis 办公室 (slim orchestrator)
 *
 * Hero header + Living Workspace scene + Catalog + Execution Lane.
 * Detail panel delegated to AgentDetailPanel.
 * Scene state managed via useSceneStore.
 */

import { useState, useEffect, useCallback } from "react";
import { useTauriInvoke } from "@/hooks/useTauriEvents";
import { useAgentStateStore } from "@/stores";
import { agentStateLabel } from "@/lib/presenceModel";
import { OfficeScene } from "./OfficeScene";
import { AgentDetailPanel } from "./AgentDetailPanel";
import { OfficeTaskRail } from "./OfficeTaskRail";
import { useSceneStore } from "./useSceneStore";
import { Bot, RefreshCw } from "lucide-react";
import { useRuntimeSessions } from "@/hooks/useRuntimeSessions";

// ── Types ─────────────────────────────────────────────────

interface Capability {
  name: string;
  available: boolean;
  reason?: string;
}

export interface OfficeEntity {
  id: string; name: string; kind: string; station: string;
  status: string; statusLabel: string; detail: string; tone: string;
  capabilities: { total: number; active: number };
  capabilityList: Capability[];
  supportedActions: string[];
  discoveryEvidence: { name: string; value: string }[];
  version?: string; path?: string; source?: string; module?: string;
  live?: boolean;
  installManifest?: { publisher?: string; license_ref?: string; version?: string; source_url?: string; risk?: string };
  eventRef?: string; processRef?: string; session?: string;
  lastEventAt?: number; artifactRef?: string;
}

// ── Component ─────────────────────────────────────────────

export function OfficePanel() {
  const agentState = useAgentStateStore((s) => s.agentState);
  const invoke = useTauriInvoke();
  const runtimeSessions = useRuntimeSessions();

  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [snapshot, setSnapshot] = useState<{ live: OfficeEntity[]; catalog: OfficeEntity[] }>({ live: [], catalog: [] });
  const [loadError, setLoadError] = useState<string | null>(null);
  const [lastRefreshAt, setLastRefreshAt] = useState<number | null>(null);
  const [controlResult, setControlResult] = useState<Record<string, unknown> | null>(null);
  const [installConsent, setInstallConsent] = useState<{ adapterId: string; openedAt: number } | null>(null);
  const [installJob, setInstallJob] = useState<Record<string, unknown> | null>(null);

  // Load adapters + sync scene
  const loadOffice = useCallback(async () => {
    try {
      const result = await invoke<Record<string, unknown>, Record<string, unknown>>("refresh_executor_adapters", {});
      const snap = result as Record<string, unknown>;
      const live = normalizeEntities((snap.live || snap.adapters || []) as Record<string, unknown>[]);
      const catalog = normalizeEntities((snap.catalog || snap.unavailable || []) as Record<string, unknown>[]);
      setSnapshot({ live, catalog });
      syncScene(live, invoke);
      setLoadError(null);
    } catch {
      const scene = useSceneStore.getState();
      scene.markRefreshFailed("refresh_executor_adapters failed");
      const useDemo = import.meta.env.VITE_DEMO_AGENTS === "1";
      const fallbackLive = useDemo ? DEFAULT_LIVE_STATIONS : [];
      setSnapshot({ live: fallbackLive, catalog: useDemo ? DEFAULT_CATALOG : [] });
      syncScene(fallbackLive, invoke);
      setLoadError(fallbackLive.length > 0 ? "状态更新失败，展示演示快照" : "状态更新失败，当前无执行体数据");
    }
    setLastRefreshAt(Date.now());
  }, [invoke]);

  useEffect(() => { loadOffice(); const t = setInterval(loadOffice, 4000); return () => clearInterval(t); }, [loadOffice]);

  const selected = selectedId
    ? snapshot.live.find((e) => e.id === selectedId) || snapshot.catalog.find((e) => e.id === selectedId)
    : null;

  const liveCount = snapshot.live.length;
  const runningCount = snapshot.live.filter((e) => e.status === "running").length;
  const connectedCount = snapshot.live.filter((e) => e.status === "installed" || e.status === "available").length;
  const catalogCount = snapshot.catalog.length;

  async function handleControl(action: string, adapterId: string) {
    if (action === "install") {
      setInstallConsent({ adapterId, openedAt: Date.now() });
      setControlResult({ accepted: false, detail: "安装需要确认后才会调用后端接口", status: "awaiting_user_confirm" });
      return;
    }
    try {
      const cmd = action === "summon" ? "summon_executor_adapter" : action === "capture_uia" ? "capture_uia_snapshot" : "control_executor_adapter";
      const result = await invoke<Record<string, unknown>, Record<string, unknown>>(cmd, { adapterId, adapter_id: adapterId, action });
      const r = result as Record<string, unknown>;
      setControlResult({ accepted: (r.accepted as boolean) ?? true, detail: (r.detail as string) ?? "操作已执行",
        status: r.status, session_id: r.session_id, event_ref: r.event_ref || r.event_id,
        process_ref: r.process_ref, job_id: r.job_id || r.jobId });
      if (action === "install") { setInstallJob(r); setInstallConsent(null); }
    } catch { setControlResult({ accepted: false, detail: "操作失败" }); }
    setTimeout(() => setControlResult(null), 5000);
  }

  async function confirmInstall(adapterId: string) {
    setControlResult({ accepted: false, detail: "安装确认已接受，正在请求后端...", status: "install_requested" });
    await handleControl("install", adapterId);
  }
  function cancelInstallConsent() { setInstallConsent(null); setControlResult({ accepted: false, detail: "安装确认已取消", status: "cancelled" }); }

  async function confirmInstallJob(jobId: string) {
    try {
      const r = await invoke<Record<string, unknown>, Record<string, unknown>>("confirm_executor_install_job", { jobId, job_id: jobId });
      setInstallJob(r as Record<string, unknown>);
      setControlResult({ accepted: true, detail: "安装确认已执行", status: "completed" });
    } catch { setControlResult({ accepted: false, detail: "确认安装作业失败" }); }
  }
  async function cancelInstallJob(jobId: string) {
    try {
      const r = await invoke<Record<string, unknown>, Record<string, unknown>>("cancel_executor_install_job", { jobId, job_id: jobId });
      setInstallJob(r as Record<string, unknown>);
      setControlResult({ accepted: true, detail: "安装作业已取消", status: "cancelled" });
    } catch { setControlResult({ accepted: false, detail: "取消安装作业失败" }); }
  }

  function selectEntity(id: string) { setSelectedId(id); setControlResult(null); }

  return (
    <div className="flex h-full flex-col overflow-hidden">
      {/* Hero header */}
      <div className="border-b border-border-soft bg-bg/80 px-6 py-3">
        <div className="flex items-start justify-between gap-4">
          <div>
            <div className="text-[10px] font-bold uppercase tracking-widest text-fg-tertiary">Live Agent Floor</div>
            <h1 className="mt-1 text-xl font-bold text-fg">Marvis 办公室</h1>
            <p className="mt-0.5 text-sm text-fg-secondary">真实后端事件 / 运行会话 / 工位状态</p>
          </div>
          <div className="flex items-center gap-2">
            <button onClick={loadOffice} className="rounded-lg border border-border bg-surface px-3 py-1.5 text-xs font-medium text-fg-secondary transition-colors hover:bg-warm-200">
              <RefreshCw className="mr-1.5 h-3.5 w-3.5" />刷新状态
            </button>
            <div className="flex items-center gap-1.5 rounded-md border border-border bg-surface px-2.5 py-1.5 text-xs font-medium text-fg-secondary">
              <Bot className="h-3.5 w-3.5 text-primary" />{agentStateLabel(agentState)}
            </div>
          </div>
        </div>
        <div className="mt-2 flex items-center gap-2 overflow-x-auto">
          <Pill label="真实工位" count={liveCount} dotColor="bg-success" />
          <Pill label="运行中" count={runningCount} dotColor="bg-[#0a84ff]" />
          <Pill label="已连接/可用" count={connectedCount} dotColor="bg-[#34c759]" />
          <Pill label="运行会话" count={runtimeSessions.sessions.length} dotColor="bg-primary" />
          {lastRefreshAt && <span className="ml-2 text-[10px] text-fg-muted">刷新 {formatTime(lastRefreshAt)}</span>}
          {loadError && <span className="ml-2 text-[10px] text-danger">{loadError}</span>}
        </div>
      </div>

      {/* Main body */}
      <div className="relative min-h-0 flex-1 overflow-hidden bg-[#f6f7fb]">
        <section className="absolute inset-0">
          <OfficeScene />
        </section>

          {selected ? (
            <div className="office-side-overlay">
              <AgentDetailPanel
                entity={selected}
                controlResult={controlResult as AgentDetailPanelProps["controlResult"]}
                onControl={handleControl}
                installConsent={installConsent}
                onConfirmInstall={confirmInstall}
                onCancelInstallConsent={cancelInstallConsent}
                installJob={installJob}
                onConfirmInstallJob={confirmInstallJob}
                onCancelInstallJob={cancelInstallJob}
                stats={{ liveCount, catalogCount }}
              />
            </div>
          ) : (
            <OfficeTaskRail
              live={snapshot.live}
              catalog={snapshot.catalog}
              catalogCount={catalogCount}
              runtimeSessions={runtimeSessions.sessions}
              runtimeLoading={runtimeSessions.loading}
              runtimeError={runtimeSessions.error}
              onSelect={selectEntity}
            />
          )}
      </div>
    </div>
  );
}

// ── Helpers ───────────────────────────────────────────────

type AgentDetailPanelProps = React.ComponentProps<typeof AgentDetailPanel>;

function Pill({ label, count, dotColor }: { label: string; count: number; dotColor: string }) {
  return (
    <div className="flex items-center gap-1.5 rounded-full bg-warm-100 px-2.5 py-1">
      <span className={`h-2 w-2 rounded-full ${dotColor}`} />
      <strong className="text-xs font-bold text-fg">{count}</strong>
      <small className="text-[10px] text-fg-tertiary">{label}</small>
    </div>
  );
}

function formatTime(ts: number): string {
  const d = new Date(ts);
  return `${d.getHours().toString().padStart(2, "0")}:${d.getMinutes().toString().padStart(2, "0")}`;
}

async function syncScene(live: OfficeEntity[], invoke: ReturnType<typeof useTauriInvoke>) {
  const eventsByAdapter: Record<string, { event_kind: string; detail?: string | null; adapter_id: string; timestamp_ms: number }[]> = {};
  for (const e of live) {
    try {
      const evts = await invoke<unknown[], { adapterId: string; adapter_id: string; limit: number }>(
        "read_executor_events", { adapterId: e.id, adapter_id: e.id, limit: 5 }
      );
      eventsByAdapter[e.id] = (evts || []) as typeof eventsByAdapter[string];
    } catch { eventsByAdapter[e.id] = []; }
  }
  useSceneStore.getState().syncFromAdapters(
    live.map((e) => ({ id: e.id, name: e.name, kind: e.kind, status: e.status })),
    eventsByAdapter
  );
}

// ── Preset Data ───────────────────────────────────────────

const DEFAULT_LIVE_STATIONS: OfficeEntity[] = [
  { id: "claude-code", name: "Claude Code", kind: "claude-code", station: "代码执行工位", status: "installed", statusLabel: "已连接", detail: "代码生成与执行引擎", tone: "online", capabilities: { total: 6, active: 5 }, supportedActions: ["cancel", "capture_uia"], discoveryEvidence: [{ name: "进程", value: "cozmio-code-worker" }, { name: "端口", value: "localhost:8765" }], capabilityList: [{ name: "代码生成", available: true }, { name: "代码执行", available: true }, { name: "文件读写", available: true }, { name: "终端命令", available: true }, { name: "搜索", available: true }, { name: "调试", available: false }], version: "0.8.2", path: "/opt/cozmio/bin/code-worker", source: "后端注册", module: "executors", live: true },
  { id: "claude-relay", name: "Relay Engine", kind: "claude-relay", station: "调度工位", status: "running", statusLabel: "运行中", detail: "任务调度和接力执行", tone: "working", capabilities: { total: 4, active: 4 }, supportedActions: ["cancel"], discoveryEvidence: [{ name: "进程", value: "cozmio-relay" }], capabilityList: [{ name: "任务调度", available: true }, { name: "接力执行", available: true }, { name: "状态追踪", available: true }, { name: "结果汇总", available: true }], version: "0.8.2", source: "后端注册", module: "relay", live: true },
  { id: "observer", name: "Observer", kind: "observer", station: "观察工位", status: "available", statusLabel: "可用", detail: "屏幕观察和 OCR 采集", tone: "online", capabilities: { total: 3, active: 2 }, supportedActions: ["summon", "cancel"], discoveryEvidence: [{ name: "后端", value: "screenpipe" }], capabilityList: [{ name: "屏幕捕获", available: true }, { name: "OCR 识别", available: true }, { name: "窗口追踪", available: false }], version: "0.8.0", source: "后端注册", module: "screen", live: true },
  { id: "model", name: "Model Router", kind: "model", station: "模型工位", status: "available", statusLabel: "可用", detail: "本地 Ollama / 云端 API 路由", tone: "online", capabilities: { total: 2, active: 2 }, supportedActions: [], discoveryEvidence: [{ name: "provider", value: "ollama" }], capabilityList: [{ name: "本地模型路由", available: true }, { name: "云端模型路由", available: true }], version: "0.8.2", source: "配置注册", module: "models", live: true },
];

const DEFAULT_CATALOG: OfficeEntity[] = [
  { id: "browser", name: "Browser", kind: "browser", station: "浏览器工位", status: "installable", statusLabel: "可安装", detail: "网页浏览和自动化", tone: "unknown", capabilities: { total: 3, active: 0 }, supportedActions: ["install"], discoveryEvidence: [], capabilityList: [], live: false },
  { id: "desktop-uia", name: "Desktop UIA", kind: "agent", station: "Agent 工位", status: "not_found", statusLabel: "未发现", detail: "桌面 UI 自动化采集", tone: "unknown", capabilities: { total: 0, active: 0 }, supportedActions: [], discoveryEvidence: [], capabilityList: [], live: false },
];

function normalizeEntities(raw: Record<string, unknown>[]): OfficeEntity[] {
  return raw.map((item) => ({
    id: (item.id || item.adapter_id || "") as string,
    name: (item.name || item.adapter_id || "未知执行端") as string,
    kind: (item.kind || item.module || "agent") as string,
    station: (item.station || "") as string,
    status: (item.status || "unknown") as string,
    statusLabel: (item.status_label || item.statusLabel || "") as string,
    detail: (item.detail || item.description || "") as string,
    tone: (item.tone || "unknown") as string,
    capabilities: { total: (item.capabilities_total ?? item.total_capabilities ?? 0) as number, active: (item.capabilities_active ?? item.active_capabilities ?? 0) as number },
    supportedActions: (item.supported_actions || item.supportedActions || []) as string[],
    discoveryEvidence: (item.discovery_evidence || item.discoveryEvidence || []) as { name: string; value: string }[],
    capabilityList: (item.capability_list || item.capabilityList || []) as Capability[],
    version: (item.version || "") as string, path: (item.path || "") as string,
    source: (item.source || "") as string, module: (item.module || "") as string,
    live: (item.live ?? true) as boolean,
  }));
}
