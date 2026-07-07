import type { ReactElement } from "react";
import { useState, useEffect, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  type PanelId,
  useNavigationStore,
  useAgentStateStore,
  useChatSessionStore,
  useChatStore,
  useProjectStore,
} from "./stores";
import { ChatPanel } from "./components/chat";
import { OfficePanel } from "./components/agent";
import { HomePanel } from "./components/home";
import { MarketPanel } from "./components/market";
import { DevicePanel } from "./components/device";
import { WakeMonitorPanel } from "./components/wake/WakeMonitorPanel";
import { RuntimeWorkbench } from "./components/runtime";
import { PetWindow } from "./components/pet/PetWindow";
import { SettingsPanel } from "./components/settings";
import { InterventionToast } from "./components/evaluation/InterventionToast";
import { BrandMark } from "./components/shared";
import { ProjectSwitcher } from "./components/sidebar";
import { useRuntimeSessions } from "./hooks";
import { agentStateLabel } from "./lib/presenceModel";
import {
  Home,
  MessageSquare,
  Building2,
  ShoppingBag,
  Smartphone,
  Activity,
  ServerCog,
  Settings,
  Plus,
  ChevronDown,
} from "lucide-react";

interface NavItem {
  readonly id: PanelId;
  readonly label: string;
  readonly subLabel?: string;
  readonly icon: typeof Home;
}

const NAV_ITEMS: readonly NavItem[] = [
  { id: "home", label: "主页", icon: Home },
  { id: "recall", label: "助理", subLabel: "Claw", icon: MessageSquare },
  { id: "office", label: "办公室", subLabel: "团队协作", icon: Building2 },
  { id: "market", label: "专家", subLabel: "技能/连接器", icon: ShoppingBag },
  { id: "device", label: "硬件", subLabel: "设备资源", icon: Smartphone },
  { id: "wake", label: "Wake", subLabel: "证据链", icon: Activity },
  { id: "runtime", label: "运行时", subLabel: "启动/模块", icon: ServerCog },
];

function agentStateColor(state: string): string {
  const colorMap: Record<string, string> = {
    idle: "bg-warm-500",
    monitoring: "bg-primary",
    analyzing: "bg-primary",
    confirm: "bg-warning",
    executing: "bg-warning",
    done: "bg-success",
    error: "bg-danger",
    offline: "bg-warm-400",
  };
  return colorMap[state] ?? "bg-warm-500";
}

function agentStateRing(state: string): string {
  const ringMap: Record<string, string> = {
    monitoring: "ring-2 ring-primary/30",
    analyzing: "ring-2 ring-primary/30",
    confirm: "ring-2 ring-warning/30",
    executing: "ring-2 ring-warning/30",
    done: "ring-2 ring-success/30",
    error: "ring-2 ring-danger/30",
    idle: "",
    offline: "",
  };
  return ringMap[state] ?? "";
}

function Sidebar(): ReactElement {
  const { activePanel, setActivePanel } = useNavigationStore();
  const agentState = useAgentStateStore((s) => s.agentState);
  const sessions = useChatSessionStore((s) => s.sessions);
  const activeSessionId = useChatSessionStore((s) => s.activeSessionId);
  const createSession = useChatSessionStore((s) => s.createSession);
  const setActiveSession = useChatSessionStore((s) => s.setActiveSession);
  const loadSessionMessages = useChatStore((s) => s.loadSessionMessages);
  const activeProjectPath = useProjectStore((s) => s.activeProjectPath);
  const loadProjects = useProjectStore((s) => s.loadProjects);
  const runtimeSessions = useRuntimeSessions();

  const [appVersion, setAppVersion] = useState("");
  const [isTaskListScrolling, setIsTaskListScrolling] = useState(false);
  const taskListScrollTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    invoke<string>("get_app_version").then((v) => setAppVersion(`v${v}`)).catch(() => {});
  }, []);

  useEffect(() => {
    loadProjects();
  }, [loadProjects]);

  const filteredSessions = sessions.filter((s) =>
    activeProjectPath === null ? s.projectPath === null : s.projectPath === activeProjectPath
  );
  const localSessionIds = new Set(filteredSessions.map((session) => session.backendSessionId ?? session.id));
  const foregroundRuntimeSessions = runtimeSessions.sessions.filter(
    (session) =>
      session.capability_id === "assistant.recall" &&
      !session.title.toLowerCase().startsWith("memory.curator") &&
      !localSessionIds.has(session.session_id),
  );
  const backgroundRuntimeCount =
    runtimeSessions.sessions.length - foregroundRuntimeSessions.length;
  const mergedSessions = [
    ...filteredSessions.map((session) => ({
      id: session.id,
      title: session.title,
      detail: `${session.messageCount} 条消息`,
      source: "local" as const,
    })),
    ...(activeProjectPath ? [] : foregroundRuntimeSessions)
      .map((session) => ({
        id: session.session_id,
        title: session.title,
        detail: `${session.event_count} 事件 · ${session.artifact_count} 产物`,
        source: "runtime" as const,
      })),
  ];

  function startNewTask(): void {
    const sessionId = createSession();
    loadSessionMessages(sessionId);
    setActivePanel("recall");
  }

  function handleTaskListScroll(): void {
    setIsTaskListScrolling(true);
    if (taskListScrollTimer.current !== null) {
      clearTimeout(taskListScrollTimer.current);
    }
    taskListScrollTimer.current = setTimeout(() => {
      setIsTaskListScrolling(false);
    }, 720);
  }

  useEffect(() => {
    return () => {
      if (taskListScrollTimer.current !== null) {
        clearTimeout(taskListScrollTimer.current);
      }
    };
  }, []);

  return (
    <nav className="flex h-full w-[260px] shrink-0 flex-col border-r border-border bg-warm-100">
      <div className="flex items-center gap-2.5 px-4 py-3 text-[15px] font-semibold text-brand">
        <BrandMark size={32} />
        <span>Cozmio</span>
        <span className="ml-1 text-[11px] text-fg-muted">{appVersion}</span>
      </div>

      <ProjectSwitcher />

      <div className="border-b border-border px-3 pb-1.5 pt-2.5">
        <button
          type="button"
          className="flex w-full items-center gap-2 rounded-radius-sm border border-warm-400 bg-surface px-4 py-2.5 text-sm font-medium text-fg transition-colors hover:bg-warm-200 hover:border-warm-400"
          onClick={startNewTask}
        >
          <Plus className="h-4 w-4 text-warm-600" />
          <span>新建任务</span>
        </button>
      </div>

      <ul className="space-y-0.5 px-2 py-2">
        {NAV_ITEMS.map((item) => {
          const Icon = item.icon;
          const isActive = activePanel === item.id;
          return (
            <li key={item.id}>
              <button
                type="button"
                className={`flex w-full items-center gap-2.5 rounded-radius-sm px-3 py-2 text-left text-sm transition-colors ${
                  isActive
                    ? "bg-warm-300 font-medium text-fg"
                    : "text-fg-secondary hover:bg-warm-200 hover:text-fg"
                }`}
                onClick={() => setActivePanel(item.id)}
              >
                <Icon className="h-4 w-4 shrink-0" />
                <div className="min-w-0">
                  <div>{item.label}</div>
                  {item.subLabel && (
                    <div className="text-xs text-fg-tertiary">
                      {item.subLabel}
                    </div>
                  )}
                </div>
              </button>
            </li>
          );
        })}
      </ul>

      <div className="mx-3 flex items-center gap-2 rounded-radius-sm bg-surface px-3 py-2">
        <div
          className={`h-3.5 w-3.5 shrink-0 rounded-full transition-all ${agentStateColor(agentState)} ${agentStateRing(agentState)}`}
        />
        <span className="text-xs font-medium text-fg-secondary">
          {agentStateLabel(agentState)}
        </span>
      </div>

      <div
        className={`scrollbar-transient flex-1 overflow-y-auto px-3 py-2 ${
          isTaskListScrolling ? "is-scrolling" : ""
        }`}
        onScroll={handleTaskListScroll}
      >
        <button
          type="button"
          className="flex items-center gap-1 px-2 py-1 text-xs font-medium text-fg-tertiary hover:text-fg"
        >
          <ChevronDown className="h-3.5 w-3.5" />
          <span>{activeProjectPath ? "项目任务" : "任务"} ({mergedSessions.length})</span>
        </button>
        <div className="mt-1 space-y-1">
          {mergedSessions.map((session) => {
            const isActive = session.id === activeSessionId;
            return (
              <button
                key={session.id}
                type="button"
                className={`w-full rounded-radius-sm px-2 py-2 text-left transition-colors ${
                  isActive
                    ? "bg-warm-300 text-fg"
                    : "text-fg-secondary hover:bg-warm-200 hover:text-fg"
                }`}
                onClick={() => {
                  if (session.source === "local") {
                    setActiveSession(session.id);
                    loadSessionMessages(session.id);
                  }
                  setActivePanel("recall");
                }}
              >
                <div className="truncate text-xs font-medium">{session.title}</div>
                <div className="mt-0.5 truncate text-[11px] text-fg-tertiary">
                  {session.detail}
                </div>
              </button>
            );
          })}
          {mergedSessions.length === 0 && (
            <div className="px-2 py-2 text-[11px] text-fg-muted">
              {activeProjectPath ? "当前项目还没有任务记录" : "还没有任务记录"}
            </div>
          )}
          {backgroundRuntimeCount > 0 && (
            <div className="px-2 py-1 text-[11px] text-fg-tertiary">
              后台运行 {backgroundRuntimeCount} 个
            </div>
          )}
          {runtimeSessions.error && (
            <div className="px-2 py-1 text-[11px] text-danger">
              {runtimeSessions.error}
            </div>
          )}
        </div>
      </div>

      <div className="border-t border-border px-3 py-2">
        <button
          type="button"
          className={`flex w-full items-center gap-2 rounded-radius-sm px-3 py-2 text-sm transition-colors ${
            activePanel === "settings"
              ? "bg-warm-300 font-medium text-fg"
              : "text-fg-secondary hover:bg-warm-200 hover:text-fg"
          }`}
          onClick={() => setActivePanel("settings")}
        >
          <Settings className="h-4 w-4" />
          <span>设置</span>
        </button>
      </div>
    </nav>
  );
}

function PanelContent(): ReactElement {
  const activePanel = useNavigationStore((s) => s.activePanel);

  switch (activePanel) {
    case "home":
      return <HomePanel />;
    case "recall":
      return <ChatPanel />;
    case "office":
      return <OfficePanel />;
    case "market":
      return <MarketPanel />;
    case "device":
      return <DevicePanel />;
    case "wake":
      return <WakeMonitorPanel />;
    case "runtime":
      return <RuntimeWorkbench />;
    case "settings":
      return <SettingsPanel />;
    default: {
      const _exhaustive: never = activePanel;
      return _exhaustive;
    }
  }
}

function App(): ReactElement {
  const setActivePanel = useNavigationStore((s) => s.setActivePanel);

  useEffect(() => {
    const panel = new URLSearchParams(window.location.search).get("panel");
    if (
      panel === "home" ||
      panel === "recall" ||
      panel === "office" ||
      panel === "market" ||
      panel === "device" ||
      panel === "wake" ||
      panel === "runtime" ||
      panel === "settings"
    ) {
      setActivePanel(panel);
    }
  }, [setActivePanel]);

  if (new URLSearchParams(window.location.search).get("cozmioWindow") === "pet") {
    return <PetWindow />;
  }

  return (
    <div className="flex h-screen overflow-hidden">
      <Sidebar />
      <main className="flex min-w-0 flex-1 flex-col overflow-hidden bg-bg">
        <PanelContent />
      </main>
      <InterventionToast />
    </div>
  );
}

export default App;
