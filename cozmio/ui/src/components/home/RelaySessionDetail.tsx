/**
 * RelaySessionDetail — Relay 会话详情
 *
 * 从 StatusPanel.js renderRelaySession 翻译。
 * 显示传输类型、session ID、状态、更新时间，带中断按钮。
 */

import { useHomeStore } from "@/stores/homeStore";
import { useTauriInvoke } from "@/hooks/useTauriEvents";
import { isRelayInterruptible } from "@/lib/presenceModel";
import { SectionCard } from "@/components/shared";
import { MonitorGrid } from "@/components/shared";

function formatTimestamp(unixSeconds: number | undefined | null): string {
  if (!unixSeconds) return "-";
  const date = new Date(unixSeconds * 1000);
  if (Number.isNaN(date.getTime())) return "-";
  return date.toLocaleString();
}

export function RelaySessionDetail() {
  const relayExecution = useHomeStore((s) => s.relayExecution);
  const invoke = useTauriInvoke();

  const canInterrupt = isRelayInterruptible(relayExecution?.relay_status);

  async function handleInterrupt() {
    try {
      await invoke("interrupt_current_task", {});
    } catch {
      // DEV 模式下正常
    }
  }

  if (!relayExecution) {
    return (
      <SectionCard title="Relay 会话">
        <div className="text-sm text-fg-tertiary">暂无 Relay 会话</div>
      </SectionCard>
    );
  }

  return (
    <SectionCard title="Relay 会话" tag={relayExecution.relay_status || "空闲"}>
      <MonitorGrid
        cells={[
          { label: "传输", value: relayExecution.transport || "-" },
          {
            label: "Session ID",
            value: relayExecution.session_id || "-",
            breakMode: true,
          },
          { label: "状态", value: relayExecution.relay_status || "-" },
          {
            label: "更新时间",
            value: formatTimestamp(relayExecution.updated_at),
          },
        ]}
        columns={2}
      />
      {canInterrupt && (
        <div className="mt-3">
          <button
            onClick={handleInterrupt}
            className="rounded-lg border border-danger/30 bg-danger/10 px-3 py-1.5 text-xs font-medium text-danger transition-colors hover:bg-danger/20"
          >
            中断
          </button>
        </div>
      )}
    </SectionCard>
  );
}
