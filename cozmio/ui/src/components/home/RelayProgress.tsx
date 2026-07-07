/**
 * RelayProgress — Relay 进展列表
 *
 * 从 StatusPanel.js renderProgress 翻译。
 * 显示最近8条进展项目的级别、时间戳和消息。
 */

import { useHomeStore } from "@/stores/homeStore";
import { SectionCard } from "@/components/shared";

function formatTimestamp(unixSeconds: number | undefined | null): string {
  if (!unixSeconds) return "-";
  const date = new Date(unixSeconds * 1000);
  if (Number.isNaN(date.getTime())) return "-";
  return date.toLocaleString();
}

interface ProgressItem {
  status_label?: string;
  level?: string;
  timestamp?: number;
  message?: string;
}

const LEVEL_COLORS: Record<string, string> = {
  info: "bg-[#0a84ff] text-white",
  warn: "bg-warning text-white",
  warning: "bg-warning text-white",
  error: "bg-danger text-white",
  success: "bg-success text-white",
  debug: "bg-fg-muted text-white",
};

export function RelayProgress() {
  const relayExecution = useHomeStore((s) => s.relayExecution);

  const progressItems: ProgressItem[] = Array.isArray(
    relayExecution?.progress
  )
    ? (relayExecution!.progress as ProgressItem[]).slice(-8)
    : [];

  if (progressItems.length === 0) {
    return (
      <SectionCard title="Relay 进展">
        <div className="text-sm text-fg-tertiary">暂无 Relay 进展</div>
      </SectionCard>
    );
  }

  return (
    <SectionCard title="Relay 进展" tag={`${progressItems.length} 条`}>
      <div className="space-y-2">
        {progressItems.map((item, i) => {
          const status = item.status_label || item.level || "info";
          const colorClass =
            LEVEL_COLORS[status.toLowerCase()] || LEVEL_COLORS.info;
          return (
            <div key={i} className="flex items-start gap-2">
              <span
                className={`mt-0.5 shrink-0 rounded px-1.5 py-0.5 text-[10px] font-bold ${colorClass}`}
              >
                {status.toUpperCase()}
              </span>
              <div className="min-w-0 flex-1">
                <div className="text-[10px] text-fg-muted">
                  {formatTimestamp(item.timestamp)}
                </div>
                <div className="text-sm text-fg">
                  {item.message || "-"}
                </div>
              </div>
            </div>
          );
        })}
      </div>
    </SectionCard>
  );
}
