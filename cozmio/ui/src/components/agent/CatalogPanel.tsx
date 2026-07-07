/**
 * CatalogPanel — Standby / summonable entity grid
 *
 * Extracted from AgentPanel.tsx:357-408.
 * Shows catalog entities as clickable cards.
 */

import type { ReactElement } from "react";
import type { OfficeEntity } from "./AgentPanel";

const STATUS_LABELS: Record<string, string> = {
  installed: "已连接", available: "可用", running: "运行中",
  standby: "待激活", installable: "可安装", installing: "安装中",
  failed: "失败", disabled: "已禁用", unsupported_platform: "平台不支持",
  unavailable: "不可用", not_found: "未发现",
};

interface CatalogPanelProps {
  catalog: OfficeEntity[];
  selectedId: string | null;
  onSelect: (id: string) => void;
}

export function CatalogPanel({
  catalog,
  selectedId,
  onSelect,
}: CatalogPanelProps): ReactElement | null {
  if (catalog.length === 0) return null;

  return (
    <section>
      <div className="mb-3">
        <div className="text-[10px] font-bold uppercase tracking-widest text-fg-tertiary">
          目录 / 召唤队列
        </div>
        <h3 className="mt-1 text-sm font-semibold text-fg">
          候补与可召唤区
        </h3>
      </div>
      <div className="grid grid-cols-2 gap-3">
        {catalog.map((entity) => {
          const isSelected = selectedId === entity.id;
          return (
            <button
              key={entity.id}
              onClick={() => onSelect(entity.id)}
              className={[
                "flex flex-col gap-1 rounded-xl border p-3 text-left transition-all",
                isSelected
                  ? "border-primary bg-primary-soft"
                  : "border-border bg-surface hover:bg-warm-100",
              ].join(" ")}
            >
              <div className="flex items-center justify-between">
                <span className="text-sm font-medium text-fg">
                  {entity.name}
                </span>
                <span className="text-[10px] text-fg-muted">
                  {entity.kind}
                </span>
              </div>
              <span className="rounded-full bg-warm-100 px-2 py-0.5 text-[10px] font-medium text-fg-tertiary">
                {STATUS_LABELS[entity.status] || entity.statusLabel}
              </span>
              {entity.detail && (
                <div className="text-xs text-fg-secondary">
                  {entity.detail}
                </div>
              )}
            </button>
          );
        })}
      </div>
    </section>
  );
}
