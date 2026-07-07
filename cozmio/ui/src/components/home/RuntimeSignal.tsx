/**
 * RuntimeSignal — 事实信号卡片
 *
 * 从 StatusPanel.js renderRuntimeSignal 翻译。
 * 显示系统记录的事实、窗口、进程信息，带隐藏/稍后操作。
 */

import { useHomeStore } from "@/stores/homeStore";
import { SectionCard } from "@/components/shared";
import { MonitorGrid } from "@/components/shared";

function formatTimestamp(unixSeconds: number | undefined | null): string {
  if (!unixSeconds) return "-";
  const date = new Date(unixSeconds * 1000);
  if (Number.isNaN(date.getTime())) return "-";
  return date.toLocaleString();
}

export function RuntimeSignal() {
  const runtimeSignal = useHomeStore((s) => s.runtimeSignal);
  const hiddenRuntimeSignalId = useHomeStore((s) => s.hiddenRuntimeSignalId);
  const dismissRuntimeSignal = useHomeStore((s) => s.dismissRuntimeSignal);

  if (!runtimeSignal) return null;
  if (hiddenRuntimeSignalId === runtimeSignal.signal_id) return null;

  const facts = Array.isArray(runtimeSignal.facts)
    ? runtimeSignal.facts
    : [];
  const refs = Array.isArray(runtimeSignal.source_refs)
    ? runtimeSignal.source_refs
    : [];

  const cells: { label: string; value: string; breakMode?: boolean }[] = [
    {
      label: "时间",
      value: formatTimestamp(
        typeof runtimeSignal.observed_at === "number"
          ? runtimeSignal.observed_at
          : undefined
      ),
    },
  ];

  if (runtimeSignal.window_title) {
    cells.push({ label: "窗口", value: runtimeSignal.window_title });
  }
  if (runtimeSignal.process_name) {
    cells.push({ label: "进程", value: runtimeSignal.process_name });
  }

  cells.push({
    label: "事实",
    value: facts.length ? facts.join("\n") : "-",
    breakMode: true,
  });

  if (refs.length) {
    cells.push({
      label: "source_refs",
      value: refs.join(", "),
      breakMode: true,
    });
  }

  if (runtimeSignal.raw_excerpt) {
    cells.push({
      label: "raw_excerpt",
      value: runtimeSignal.raw_excerpt,
      breakMode: true,
    });
  }

  return (
    <SectionCard
      title="事实信号"
      tag={runtimeSignal.source || "runtime"}
      headerRight={
        <div className="flex gap-2">
          <button
            onClick={() => dismissRuntimeSignal(runtimeSignal.signal_id)}
            className="rounded-md bg-primary px-2.5 py-1 text-[11px] font-medium text-white hover:bg-primary-hover"
          >
            隐藏本轮
          </button>
          <button
            onClick={() => dismissRuntimeSignal(runtimeSignal.signal_id)}
            className="rounded-md border border-border bg-surface px-2.5 py-1 text-[11px] font-medium text-fg-secondary hover:bg-warm-200"
          >
            稍后
          </button>
        </div>
      }
    >
      <div className="mb-3 text-xs text-fg-secondary">
        系统记录到以下事实。它们还不是任务结论。
      </div>
      <MonitorGrid cells={cells} columns={2} />
    </SectionCard>
  );
}
