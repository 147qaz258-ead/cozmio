/**
 * CurrentHandoff — 当前交接卡片
 *
 * 显示 pendingConfirmation / currentTask / relayExecution 的摘要。
 * 条件显示中断按钮。
 */

import { useHomeStore } from "@/stores/homeStore";
import { useTauriInvoke } from "@/hooks/useTauriEvents";
import {
  isRelayInterruptible,
  presenceBorderClass,
} from "@/lib/presenceModel";

type HandoffInfo = {
  title: string;
  body: string;
  tone: string;
};

function getHandoffInfo(state: ReturnType<typeof useHomeStore.getState>): HandoffInfo {
  const { pendingConfirmation, currentTask, relayExecution } = state;

  if (pendingConfirmation) {
    const text =
      pendingConfirmation.task_text ||
      pendingConfirmation.taskText ||
      "待确认任务";
    return {
      title: "等待确认",
      body: text,
      tone: "attention",
    };
  }

  if (currentTask) {
    const text =
      currentTask.task_text ||
      currentTask.taskText ||
      "执行中任务";
    return {
      title: "当前任务",
      body: text,
      tone: "working",
    };
  }

  if (relayExecution?.result_summary) {
    return {
      title: "最近结果",
      body: relayExecution.result_summary,
      tone: "online",
    };
  }

  if (relayExecution?.error_message) {
    return {
      title: "链路异常",
      body: relayExecution.error_message,
      tone: "degraded",
    };
  }

  return {
    title: "没有活跃交接",
    body: "执行端待机，当前没有需要确认或正在执行的任务。",
    tone: "unknown",
  };
}

export function CurrentHandoff() {
  const state = useHomeStore();
  const relayExecution = useHomeStore((s) => s.relayExecution);
  const invoke = useTauriInvoke();

  const info = getHandoffInfo(state);
  const canInterrupt = isRelayInterruptible(relayExecution?.relay_status);

  async function handleInterrupt() {
    try {
      await invoke("interrupt_current_task", {});
    } catch {
      // DEV 模式下正常
    }
  }

  return (
    <div
      className={[
        "flex items-start justify-between gap-4 rounded-xl border p-4 bg-surface",
        presenceBorderClass(info.tone),
      ].join(" ")}
    >
      <div className="min-w-0 flex-1">
        <div className="text-[10px] font-bold uppercase tracking-widest text-fg-tertiary">
          当前交接
        </div>
        <div className="mt-1 text-sm font-semibold text-fg">
          {info.title}
        </div>
        <p className="mt-0.5 text-sm text-fg-secondary">{info.body}</p>
      </div>
      {canInterrupt && (
        <button
          onClick={handleInterrupt}
          className="shrink-0 rounded-lg border border-danger/30 bg-danger/10 px-3 py-1.5 text-xs font-medium text-danger transition-colors hover:bg-danger/20"
        >
          中断
        </button>
      )}
    </div>
  );
}
