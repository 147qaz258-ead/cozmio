/**
 * EmptyState — 空闲状态
 *
 * 绿色状态灯 + "系统引擎在线" + 描述文本
 */

import { StatusBeacon } from "@/components/shared";

export function EmptyState() {
  return (
    <div className="flex flex-col items-center py-16 text-center">
      <StatusBeacon status="online" size="lg" />
      <h2 className="mt-4 text-lg font-semibold text-fg">系统引擎在线</h2>
      <p className="mt-2 max-w-sm text-sm leading-relaxed text-fg-secondary">
        桌面端就绪，正在观察你的屏幕活动。切换到「助理」开始对话，或等待系统主动推送提醒。
      </p>
    </div>
  );
}
