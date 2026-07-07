/**
 * RelayResult — Relay 结果摘要
 *
 * 从 StatusPanel.js renderResult 翻译。
 * 显示摘要、错误和输出。
 */

import { useHomeStore } from "@/stores/homeStore";
import { SectionCard } from "@/components/shared";
import { MonitorGrid } from "@/components/shared";

export function RelayResult() {
  const relayExecution = useHomeStore((s) => s.relayExecution);

  if (!relayExecution) {
    return (
      <SectionCard title="执行结果">
        <div className="text-sm text-fg-tertiary">暂无结果</div>
      </SectionCard>
    );
  }

  return (
    <SectionCard title="执行结果">
      <MonitorGrid
        cells={[
          { label: "摘要", value: relayExecution.result_summary || "-" },
          {
            label: "错误",
            value: relayExecution.error_message || "-",
            error: !!relayExecution.error_message,
          },
        ]}
        columns={1}
      />
      {relayExecution.result_output && (
        <div className="mt-3">
          <div className="text-[10px] font-bold uppercase tracking-wider text-fg-tertiary">
            输出
          </div>
          <pre className="mt-1 max-h-48 overflow-auto rounded-md bg-warm-50 p-3 text-xs text-fg-secondary whitespace-pre-wrap">
            {relayExecution.result_output}
          </pre>
        </div>
      )}
    </SectionCard>
  );
}
