/**
 * HomeHeader — 主页头部
 *
 * "LIVE RUNTIME" eyebrow + "系统总览" 标题 + 启动/停止引擎按钮
 */

import { useHomeStore } from "@/stores/homeStore";
import { useTauriInvoke } from "@/hooks/useTauriEvents";

export function HomeHeader() {
  const agentState = useHomeStore((s) => s.agentState);
  const invoke = useTauriInvoke();

  const isStopped = agentState === "Stopped";
  const buttonText = isStopped ? "启动引擎" : "停止引擎";

  async function handleToggle() {
    try {
      if (isStopped) {
        await invoke("start_running", {});
      } else {
        await invoke("stop_running", {});
      }
    } catch {
      // Tauri invoke 失败在 DEV 模式下正常
    }
  }

  return (
    <div className="flex items-start justify-between gap-4 border-b border-border-soft px-6 py-5">
      <div>
        <div className="text-[10px] font-bold uppercase tracking-widest text-fg-tertiary">
          LIVE RUNTIME
        </div>
        <h1 className="mt-1 text-xl font-bold text-fg">系统总览</h1>
        <p className="mt-0.5 text-sm text-fg-secondary">
          桌面端运行状态和任务管理
        </p>
      </div>
      <button
        onClick={handleToggle}
        className={[
          "rounded-lg border px-4 py-2 text-sm font-medium transition-colors",
          isStopped
            ? "border-primary bg-primary text-white hover:bg-primary-hover"
            : "border-border bg-surface text-fg-secondary hover:bg-warm-200",
        ].join(" ")}
      >
        {buttonText}
      </button>
    </div>
  );
}
