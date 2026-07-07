/**
 * CurrentTaskDetail — 当前任务详情
 *
 * 从 StatusPanel.js renderCurrentTask 翻译。
 * 显示任务来源窗口、进程、创建时间、状态。
 */

import { useHomeStore } from "@/stores/homeStore";
import { SectionCard } from "@/components/shared";
import { MonitorGrid } from "@/components/shared";
import type { MonitorCell } from "@/components/shared/MonitorGrid";

function formatTimestamp(unixSeconds: number | string | undefined | null): string {
  if (!unixSeconds) return "-";
  const num = typeof unixSeconds === "string" ? Number(unixSeconds) : unixSeconds;
  const date = new Date(num * 1000);
  if (Number.isNaN(date.getTime())) return "-";
  return date.toLocaleString();
}

export function CurrentTaskDetail() {
  const currentTask = useHomeStore((s) => s.currentTask);
  const windowInfo = useHomeStore((s) => s.windowInfo);

  if (!currentTask) {
    const cells: MonitorCell[] = [
      { label: "前台窗口", value: windowInfo?.title || "-" },
      { label: "进程", value: windowInfo?.processName || "-" },
    ];
    return (
      <SectionCard title="当前任务" tag="空闲">
        <div className="mb-2 text-sm text-fg-tertiary">暂无活跃任务</div>
        <MonitorGrid cells={cells} columns={2} />
      </SectionCard>
    );
  }

  const taskText =
    currentTask.task_text || currentTask.taskText || "-";

  const cells: MonitorCell[] = [
    {
      label: "来源窗口",
      value: currentTask.source_window || currentTask.sourceWindow || "-",
    },
    {
      label: "来源进程",
      value: currentTask.source_process || currentTask.sourceProcess || "-",
    },
    {
      label: "创建时间",
      value: formatTimestamp(
        currentTask.created_at || currentTask.createdAt
      ),
    },
    {
      label: "任务状态",
      value: currentTask.task_state || currentTask.taskState || "-",
    },
  ];

  return (
    <SectionCard title="当前任务" tag="活跃">
      <div className="mb-2 text-sm font-medium text-fg">{taskText}</div>
      <MonitorGrid cells={cells} columns={2} />
    </SectionCard>
  );
}
