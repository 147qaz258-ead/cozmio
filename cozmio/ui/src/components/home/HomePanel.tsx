/**
 * HomePanel — 主页主编排组件
 *
 * 连接 Tauri 事件、初始化状态、渲染所有子组件。
 */

import { useEffect } from "react";
import { useHomeStore, transformBackendState } from "@/stores/homeStore";
import { useTauriEvent, useTauriInvoke } from "@/hooks/useTauriEvents";
import { HomeHeader } from "./HomeHeader";
import { EmptyState } from "./EmptyState";
import { WorkstationHero } from "./WorkstationHero";
import { ExecutionPresence } from "./ExecutionPresence";
import { CurrentHandoff } from "./CurrentHandoff";
import { UpdateBanner } from "./UpdateBanner";
import { TaskProposalCard } from "./TaskProposalCard";
import { RuntimeSignal } from "./RuntimeSignal";
import { RunGuide } from "./RunGuide";
import { LastJudgment } from "./LastJudgment";
import { CurrentTaskDetail } from "./CurrentTaskDetail";
import { RelaySessionDetail } from "./RelaySessionDetail";
import { RelayProgress } from "./RelayProgress";
import { RelayResult } from "./RelayResult";
import { MemoryDebug } from "./MemoryDebug";

export function HomePanel() {
  const agentState = useHomeStore((s) => s.agentState);
  const taskProposals = useHomeStore((s) => s.taskProposals);
  const invoke = useTauriInvoke();

  // ── Tauri 事件监听 ────────────────────────────────────────

  useTauriEvent<Record<string, unknown>>("state-update", (payload) => {
    const transformed = transformBackendState(payload);
    useHomeStore.getState().setState(transformed);
  });

  useTauriEvent<string>("running-state-changed", (newState) => {
    useHomeStore.getState().setAgentState(newState);
  });

  useTauriEvent<string | { version: string }>("update-ready", (payload) => {
    const version =
      typeof payload === "string" ? payload : payload?.version || "";
    useHomeStore.getState().setUpdatePendingVersion(version);
  });

  // ── 初始化 ────────────────────────────────────────────────

  useEffect(() => {
    async function init() {
      try {
        const result = await invoke<Record<string, unknown>, Record<string, unknown>>(
          "get_ui_state",
          {}
        );
        const transformed = transformBackendState(result);
        useHomeStore.getState().setState(transformed);
      } catch {
        try {
          const runningState = await invoke<string, Record<string, unknown>>("get_running_state", {});
          useHomeStore.getState().setAgentState(runningState);
        } catch {
          // DEV 模式下没有 Tauri runtime
        }
      }

      try {
        const guide = await invoke<unknown, Record<string, unknown>>("get_run_guide", {});
        if (guide) {
          useHomeStore.getState().setState({ runGuide: guide as never });
        }
      } catch {
        // 忽略
      }
    }
    init();
  }, [invoke]);

  // ── 判断是否空闲 ──────────────────────────────────────────

  const isIdle = !agentState || agentState === "Stopped";

  return (
    <div className="flex h-full flex-col overflow-hidden">
      <HomeHeader />
      <div className="min-h-0 flex-1 space-y-4 overflow-y-auto px-6 py-5">
        {isIdle ? <EmptyState /> : <WorkstationHero />}
        <RuntimeSignal />
        <RunGuide />
        <ExecutionPresence />
        <CurrentHandoff />
        <LastJudgment />
        <CurrentTaskDetail />
        <RelaySessionDetail />
        <RelayProgress />
        <RelayResult />
        <MemoryDebug />
        <UpdateBanner />
        {taskProposals.map((p) => (
          <TaskProposalCard key={p.proposal_id} proposal={p} />
        ))}
      </div>
    </div>
  );
}
