/**
 * MemoryDebug — 长期记忆调试面板
 *
 * 从 StatusPanel.js renderMemoryDebug 翻译。
 * 显示 hot_context、稳定记忆、指南提案、召回路由、召回记忆、反馈事实。
 */

import { useState } from "react";
import { useHomeStore } from "@/stores/homeStore";
import { SectionCard } from "@/components/shared";
import { MonitorGrid, MonitorStack } from "@/components/shared";
import type { MonitorCell } from "@/components/shared/MonitorGrid";
import { ChevronDown, ChevronRight } from "lucide-react";

function formatTimestamp(unixSeconds: number | string | undefined | null): string {
  if (!unixSeconds) return "-";
  const num = typeof unixSeconds === "string" ? Number(unixSeconds) : unixSeconds;
  if (!Number.isFinite(num)) return "-";
  const date = new Date(num * 1000);
  if (Number.isNaN(date.getTime())) return "-";
  return date.toLocaleString();
}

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

/** 记忆条目列表 */
function MemoryItemList({
  items,
}: {
  items: {
    id?: string | number;
    layer?: string;
    body?: string;
    updated_at?: number | string;
    source_refs?: string[];
    mechanical_reason?: string;
  }[];
}) {
  if (!items.length) {
    return <div className="text-sm text-fg-tertiary">(无)</div>;
  }
  return (
    <div className="space-y-2">
      {items.map((item, i) => {
        const cells: MonitorCell[] = [
          {
            label: `#${item.id || "-"} · ${item.layer || "-"} · ${formatTimestamp(item.updated_at)}`,
            value: item.body || "-",
            breakMode: true,
          },
        ];
        if (Array.isArray(item.source_refs) && item.source_refs.length) {
          cells.push({
            label: "source_refs",
            value: item.source_refs.join(", "),
          });
        }
        if (item.mechanical_reason) {
          cells.push({
            label: "mechanical_reason",
            value: item.mechanical_reason,
          });
        }
        return <MonitorStack key={i} cells={cells} />;
      })}
    </div>
  );
}

export function MemoryDebug() {
  const memoryDebug = useHomeStore((s) => s.memoryDebug);

  if (!memoryDebug) return null;

  const hotContext = memoryDebug.hot_context || "";
  const memories = Array.isArray(memoryDebug.recent_memories)
    ? memoryDebug.recent_memories
    : [];
  const proposals = Array.isArray(memoryDebug.hot_context_proposals)
    ? memoryDebug.hot_context_proposals
    : [];
  const recallMemories = Array.isArray(memoryDebug.recall_memories)
    ? memoryDebug.recall_memories
    : [];
  const feedbackFacts = Array.isArray(memoryDebug.recall_feedback_facts)
    ? memoryDebug.recall_feedback_facts
    : [];

  return (
    <SectionCard
      title="长期记忆"
      tag={`${memories.length} 稳定 / ${proposals.length} 提案`}
    >
      {/* 记忆检索状态 */}
      {memoryDebug.memory_retrieval_health && (
        <MemoryRetrievalHealthInline
          health={memoryDebug.memory_retrieval_health as Record<string, unknown>}
        />
      )}

      {/* human_context.md 当前内容 */}
      <CollapsibleDetail title="human_context.md 当前内容" defaultOpen={!!hotContext}>
        <MonitorStack
          cells={[
            {
              label: "文件内容",
              value: hotContext || "(空)",
              breakMode: true,
            },
          ]}
        />
      </CollapsibleDetail>

      {/* 稳定记忆 */}
      <CollapsibleDetail title={`稳定记忆 (${memories.length})`}>
        <MemoryItemList items={memories as never[]} />
      </CollapsibleDetail>

      {/* 稳定指南提案 */}
      <CollapsibleDetail title={`稳定指南提案 (${proposals.length})`}>
        <MemoryItemList items={proposals as never[]} />
      </CollapsibleDetail>

      {/* 最近召回路由 */}
      {memoryDebug.recall_route && (
        <CollapsibleDetail title="最近召回路由">
          <MonitorGrid
            cells={[
              { label: "route", value: memoryDebug.recall_route || "-" },
              { label: "surface", value: memoryDebug.recall_surface || "-" },
              {
                label: "窗口",
                value: memoryDebug.recall_window_title || "-",
              },
              {
                label: "进程",
                value: memoryDebug.recall_process_name || "-",
              },
            ]}
            columns={2}
          />
          {memoryDebug.recall_hot_context_text && (
            <div className="mt-2">
              <MonitorStack
                cells={[
                  {
                    label: "hot_context 召回信息",
                    value: memoryDebug.recall_hot_context_text,
                    breakMode: true,
                  },
                ]}
              />
            </div>
          )}
        </CollapsibleDetail>
      )}

      {/* 召回的记忆 */}
      {recallMemories.length > 0 && (
        <CollapsibleDetail title={`召回的记忆 (${recallMemories.length})`}>
          <MemoryItemList items={recallMemories as never[]} />
        </CollapsibleDetail>
      )}

      {/* 召回反馈事实 */}
      {feedbackFacts.length > 0 && (
        <CollapsibleDetail title={`召回反馈事实 (${feedbackFacts.length})`}>
          <MemoryItemList items={feedbackFacts as never[]} />
        </CollapsibleDetail>
      )}
    </SectionCard>
  );
}

/** 记忆检索健康状态内联组件 */
function MemoryRetrievalHealthInline({
  health,
}: {
  health: Record<string, unknown>;
}) {
  const issue = formatMemoryHealthIssue(health);

  function formatCoverage(
    embedded: unknown,
    total: unknown
  ): string {
    return `${formatFactValue(embedded)} / ${formatFactValue(total)}`;
  }

  function formatFactValue(value: unknown): string {
    if (value === null || value === undefined || value === "") return "-";
    return String(value);
  }

  function formatBooleanFact(value: unknown): string {
    if (value === true) return "available";
    if (value === false) return "unavailable";
    return "-";
  }

  function formatBackendTimestamp(value: unknown): string {
    if (value === null || value === undefined || value === "") return "-";
    if (typeof value === "number") return formatTimestamp(value);
    const asNumber = Number(value);
    if (Number.isFinite(asNumber) && String(value).trim() !== "") {
      return formatTimestamp(asNumber);
    }
    const parsed = new Date(String(value));
    if (!Number.isNaN(parsed.getTime())) return parsed.toLocaleString();
    return String(value);
  }

  return (
    <CollapsibleDetail title="记忆检索状态" defaultOpen>
      <MonitorGrid
        cells={[
          {
            label: "当前诊断",
            value: issue,
            breakMode: true,
          },
          {
            label: "provider",
            value: `${health.provider_requested || "-"} / compiled=${formatBooleanFact(health.provider_compiled)} / available=${formatBooleanFact(health.provider_available)}`,
          },
          {
            label: "model / dimension",
            value: `${health.provider_model || "-"} / ${formatFactValue(health.provider_dimension)}`,
          },
          {
            label: "provider error",
            value: (health.provider_error as string) || "-",
            breakMode: true,
          },
          {
            label: "agent memory coverage",
            value: formatCoverage(
              health.agent_memory_embedded,
              health.agent_memory_total
            ),
          },
          {
            label: "memory event coverage",
            value: formatCoverage(
              health.memory_event_embedded,
              health.memory_event_total
            ),
          },
          {
            label: "last recall mode",
            value: (health.last_recall_mode as string) || "-",
          },
          {
            label: "fallback reason",
            value: (health.last_recall_fallback_reason as string) || "-",
            breakMode: true,
          },
          {
            label: "result count",
            value: formatFactValue(health.last_recall_result_count),
          },
          {
            label: "trace ref",
            value: (health.last_recall_trace_ref as string) || "-",
            breakMode: true,
          },
          {
            label: "checked at",
            value: formatBackendTimestamp(health.checked_at),
          },
        ]}
        columns={2}
      />
    </CollapsibleDetail>
  );
}

function formatMemoryHealthIssue(health: Record<string, unknown>): string {
  const reason = (health.last_recall_fallback_reason as string) || "";
  const providerError = (health.provider_error as string) || "";
  const providerCompiled = health.provider_compiled === true;
  const providerAvailable = health.provider_available === true;
  const agentTotal = Number(health.agent_memory_total || 0);
  const agentEmbedded = Number(health.agent_memory_embedded || 0);
  const eventTotal = Number(health.memory_event_total || 0);
  const eventEmbedded = Number(health.memory_event_embedded || 0);
  const resultCount = Number(health.last_recall_result_count || 0);

  if (reason.includes("memory_db_unavailable")) {
    return "记忆库没有接上；当前召回只能用屏幕和临时事实。";
  }
  if (reason.includes("memory_events_search_error")) {
    return "事实事件检索报错；需要看 trace ref 对应的召回记录。";
  }
  if (
    !providerCompiled ||
    reason.includes("fastembed_feature_not_compiled") ||
    providerError.includes("fastembed_feature_not_compiled")
  ) {
    return "fastembed 没有编进当前桌面端；当前只能走关键词检索。";
  }
  if (
    !providerAvailable ||
    reason.includes("fastembed_initialization_failed") ||
    providerError.includes("fastembed_initialization_failed") ||
    reason.includes("embedding_provider_unavailable")
  ) {
    return "fastembed 已编译但初始化失败或模型不可用；当前主要靠关键词检索。";
  }
  if (reason.includes("embedding_provider_not_configured")) {
    return "召回调用没有拿到 embedding provider；当前主要靠关键词检索。";
  }
  if (
    (agentTotal > 0 && agentEmbedded === 0) ||
    (eventTotal > 0 && eventEmbedded === 0)
  ) {
    return "已有记忆还没完成向量化；召回质量还不能评估。";
  }
  if (
    reason.includes("no_vector_memory_event_hits") ||
    reason.includes("no_active_agent_memory_embeddings")
  ) {
    return "向量通道已尝试，但这次没有命中可用向量。";
  }
  if (resultCount === 0) {
    return "本次没有召回到候选材料。";
  }
  return "召回链路已返回候选；是否有用仍需要标注样本验证。";
}
