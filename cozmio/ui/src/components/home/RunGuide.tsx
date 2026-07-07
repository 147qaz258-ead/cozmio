/**
 * RunGuide — 运行指南卡片
 *
 * 从 StatusPanel.js renderRunGuide 翻译。
 * 显示当前目标和中断容忍度。
 */

import { useHomeStore } from "@/stores/homeStore";
import { SectionCard } from "@/components/shared";
import { MonitorGrid } from "@/components/shared";

export function RunGuide() {
  const runGuide = useHomeStore((s) => s.runGuide);

  if (!runGuide) return null;

  const goal = runGuide.current_goal;
  const pref = runGuide.interruption_preference;

  if (!goal && !pref) return null;

  const cells: { label: string; value: string }[] = [];

  if (goal) {
    cells.push({ label: "当前目标", value: goal.body || "-" });
    cells.push({ label: "来源", value: goal.source || "-" });
  }

  if (pref) {
    cells.push({ label: "中断容忍度", value: pref.tolerance || "-" });
  }

  if (cells.length === 0) return null;

  return (
    <SectionCard title="运行指南" tag="Run Guide">
      {goal ? (
        <MonitorGrid cells={cells} columns={2} />
      ) : (
        <div className="text-sm text-fg-tertiary">未设定目标</div>
      )}
    </SectionCard>
  );
}
