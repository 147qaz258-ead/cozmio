/**
 * UpdateBanner — 更新提示横幅
 *
 * 有可用更新时显示版本号 + 立即重启 / 稍后 按钮
 */

import { useHomeStore } from "@/stores/homeStore";
import { useTauriInvoke } from "@/hooks/useTauriEvents";

export function UpdateBanner() {
  const updatePendingVersion = useHomeStore((s) => s.updatePendingVersion);
  const invoke = useTauriInvoke();

  if (!updatePendingVersion) return null;

  async function handleRestart() {
    try {
      await invoke("restart_application", {});
    } catch {
      // DEV 模式下正常
    }
  }

  async function handleDismiss() {
    try {
      await invoke("dismiss_update_reminder", {});
    } catch {
      // DEV 模式下正常
    }
    useHomeStore.getState().setUpdatePendingVersion(null);
  }

  return (
    <div className="flex items-center justify-between gap-4 rounded-xl border border-amber-200 bg-amber-50 px-4 py-3">
      <span className="text-sm text-amber-800">
        有可用更新：{updatePendingVersion}
      </span>
      <div className="flex gap-2">
        <button
          onClick={handleRestart}
          className="rounded-lg bg-primary px-3 py-1.5 text-xs font-medium text-white transition-colors hover:bg-primary-hover"
        >
          立即重启
        </button>
        <button
          onClick={handleDismiss}
          className="rounded-lg border border-amber-300 bg-white px-3 py-1.5 text-xs font-medium text-amber-700 transition-colors hover:bg-amber-50"
        >
          稍后
        </button>
      </div>
    </div>
  );
}
