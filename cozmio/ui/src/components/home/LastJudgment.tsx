/**
 * LastJudgment — 模型观察卡片
 *
 * 从 StatusPanel.js renderLastJudgment 翻译。
 * 显示模型观察、状态、系统动作、Prompt 调试等。
 */

import { useState } from "react";
import { useHomeStore } from "@/stores/homeStore";
import { SectionCard } from "@/components/shared";
import { MonitorGrid, MonitorStack } from "@/components/shared";
import type { MonitorCell } from "@/components/shared/MonitorGrid";
import { ChevronDown, ChevronRight } from "lucide-react";

/** 可折叠详情段 */
function CollapsibleDetail({
  title,
  children,
  defaultOpen = false,
}: {
  title: string;
  children: React.ReactNode;
  defaultOpen?: boolean;
}) {
  const [open, setOpen] = useState(defaultOpen);
  return (
    <div className="mt-2">
      <button
        onClick={() => setOpen(!open)}
        className="flex items-center gap-1 text-xs font-medium text-fg-tertiary hover:text-fg-secondary"
      >
        {open ? (
          <ChevronDown className="h-3 w-3" />
        ) : (
          <ChevronRight className="h-3 w-3" />
        )}
        {title}
      </button>
      {open && <div className="mt-2">{children}</div>}
    </div>
  );
}

export function LastJudgment() {
  const lastJudgment = useHomeStore((s) => s.lastJudgment);
  const windowInfo = useHomeStore((s) => s.windowInfo);

  const modelText = lastJudgment?.model_text || lastJudgment?.modelText || null;
  const statusLabel =
    lastJudgment?.status_label || lastJudgment?.statusLabel || null;
  const systemAction =
    lastJudgment?.system_action || lastJudgment?.systemAction || null;
  const recentWindowActivity = lastJudgment?.recent_window_activity || null;
  const promptDebug = windowInfo?.promptDebug || null;
  const promptChannels = Array.isArray((promptDebug as Record<string, unknown>)?.channels)
    ? ((promptDebug as Record<string, unknown>).channels as { channel?: string; content?: string }[])
    : [];

  // 模型观察主体
  const observationCells: MonitorCell[] = [
    {
      label: "模型观察",
      value: modelText || "-",
      breakMode: true,
    },
  ];

  // 状态网格
  const statusCells: MonitorCell[] = [];

  if (!lastJudgment) {
    // 没有模型输出时显示窗口信息
    statusCells.push({
      label: "前台窗口",
      value: windowInfo?.title || "-",
    });
    statusCells.push({
      label: "进程",
      value: windowInfo?.processName || "-",
    });
    return (
      <SectionCard title="模型观察" tag="未就绪">
        <div className="text-sm text-fg-tertiary">暂无模型输出</div>
        <div className="mt-2">
          <MonitorGrid cells={statusCells} columns={2} />
        </div>
      </SectionCard>
    );
  }

  statusCells.push({
    label: "当前状态",
    value: statusLabel || "-",
  });
  statusCells.push({
    label: "系统动作",
    value: systemAction || "-",
  });
  if (recentWindowActivity) {
    statusCells.push({
      label: "最近窗口活动",
      value: recentWindowActivity,
      breakMode: true,
    });
  }

  return (
    <SectionCard
      title="模型观察"
      tag={statusLabel || "已记录观察"}
    >
      <MonitorStack cells={observationCells} />
      <div className="mt-3">
        <MonitorGrid cells={statusCells} columns={2} />
      </div>

      {/* Prompt 调试 */}
      <CollapsibleDetail title="Prompt 调试">
        <MonitorGrid
          cells={[
            {
              label: "请求来源",
              value: (promptDebug as Record<string, unknown>)?.request_source as string || "-",
            },
            {
              label: "实际模型",
              value: (promptDebug as Record<string, unknown>)?.model_name as string || "-",
            },
            {
              label: "上下文原文",
              value: (promptDebug as Record<string, unknown>)?.popup_context as string || "-",
              breakMode: true,
            },
            {
              label: "最终 Prompt",
              value: (promptDebug as Record<string, unknown>)?.prompt_text as string || "-",
              breakMode: true,
            },
          ]}
          columns={2}
        />
      </CollapsibleDetail>

      {/* Prompt 来源分块 */}
      <CollapsibleDetail title="Prompt 来源分块">
        {promptChannels.length > 0 ? (
          <MonitorGrid
            cells={promptChannels.map((item) => ({
              label: item.channel || "-",
              value: item.content || "-",
              breakMode: true,
            }))}
            columns={2}
          />
        ) : (
          <div className="text-sm text-fg-tertiary">-</div>
        )}
      </CollapsibleDetail>

      {/* 事实与调试标记 */}
      <CollapsibleDetail title="事实与调试标记">
        <MonitorGrid
          cells={[
            {
              label: "原始工具标记",
              value: lastJudgment.judgment || "-",
            },
            {
              label: "原始模型输出",
              value: lastJudgment.grounds || "-",
              breakMode: true,
            },
          ]}
          columns={2}
        />
      </CollapsibleDetail>
    </SectionCard>
  );
}
