/**
 * MonitorGrid — 键值对网格
 *
 * 将 legacy 中的 .monitor-grid / .monitor-cell / .monitor-stack 模式
 * 转换为可复用的 React 组件。
 */

export interface MonitorCell {
  label: string;
  value: string;
  /** 是否允许换行和长文本折行 */
  breakMode?: boolean;
  /** 值是否为错误状态 */
  error?: boolean;
}

interface MonitorGridProps {
  cells: MonitorCell[];
  columns?: 1 | 2;
  className?: string;
}

export function MonitorGrid({
  cells,
  columns = 2,
  className = "",
}: MonitorGridProps) {
  return (
    <div
      className={[
        "grid gap-x-4 gap-y-4",
        columns === 1 ? "grid-cols-1" : "grid-cols-2",
        className,
      ].join(" ")}
    >
      {cells.map((cell, i) => (
        <div key={i}>
          <div className="text-[11px] font-semibold uppercase tracking-wider text-fg-tertiary">
            {cell.label}
          </div>
          <div
            className={[
              "text-sm text-fg",
              cell.breakMode ? "whitespace-pre-wrap break-words" : "",
              cell.error ? "text-danger" : "",
            ]
              .filter(Boolean)
              .join(" ")}
          >
            {cell.value || "-"}
          </div>
        </div>
      ))}
    </div>
  );
}

/** 紧凑型单列键值堆栈（替代 .monitor-stack） */
interface MonitorStackProps {
  cells: MonitorCell[];
  className?: string;
}

export function MonitorStack({ cells, className = "" }: MonitorStackProps) {
  return <MonitorGrid cells={cells} columns={1} className={className} />;
}
