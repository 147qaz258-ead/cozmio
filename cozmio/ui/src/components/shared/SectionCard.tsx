/**
 * SectionCard — 带标题栏的区块卡片
 *
 * 将 legacy 中的 .module-card / .module-header 模式
 * 转换为可复用的 React 组件。
 */

import type { ReactNode } from "react";

interface SectionCardProps {
  title: string;
  tag?: string;
  headerRight?: ReactNode;
  children: ReactNode;
  className?: string;
}

export function SectionCard({
  title,
  tag,
  headerRight,
  children,
  className = "",
}: SectionCardProps) {
  return (
    <div
      className={[
        "rounded-[var(--radius-md)] border border-border bg-surface shadow-sm overflow-hidden",
        className,
      ].join(" ")}
    >
      <div className="flex items-center justify-between gap-3 border-b border-border px-4 py-3">
        <div className="flex items-center gap-2">
          <h3 className="text-[13px] font-semibold text-warm-700">{title}</h3>
          {tag && (
            <span className="rounded-[var(--radius-xs)] bg-warm-100 px-2 py-0.5 text-xs tracking-wide text-fg-tertiary">
              {tag}
            </span>
          )}
        </div>
        {headerRight}
      </div>
      <div className="px-4 py-3">{children}</div>
    </div>
  );
}
