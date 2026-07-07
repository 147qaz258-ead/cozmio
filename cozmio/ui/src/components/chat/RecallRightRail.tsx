import type { ReactElement } from "react";
import {
  Activity,
  Boxes,
  CheckCircle2,
  CircleDot,
  Clock3,
  FileText,
  Hammer,
  Layers3,
  Loader2,
  SearchCheck,
  Sparkles,
} from "lucide-react";
import type { AgentState, ChatMessage } from "@/stores";
import { agentStateLabel } from "@/lib/presenceModel";

interface RecallRightRailProps {
  readonly agentState: AgentState;
  readonly isStreaming: boolean;
  readonly messages: readonly ChatMessage[];
}

interface RailMetric {
  readonly label: string;
  readonly value: string;
}

interface ToolSummary {
  readonly id: string;
  readonly name: string;
  readonly status: "requested" | "complete" | "error";
}

interface EvidenceSummary {
  readonly id: string;
  readonly label: string;
  readonly detail: string;
}

function formatTime(timestamp: number): string {
  return new Intl.DateTimeFormat(undefined, {
    hour: "2-digit",
    minute: "2-digit",
  }).format(new Date(timestamp));
}

function agentStateTone(state: AgentState): string {
  switch (state) {
    case "done":
      return "text-success";
    case "error":
    case "offline":
      return "text-danger";
    case "analyzing":
    case "executing":
    case "monitoring":
      return "text-primary";
    case "confirm":
      return "text-warning";
    case "idle":
      return "text-fg-secondary";
  }
}

function getToolSummaries(messages: readonly ChatMessage[]): readonly ToolSummary[] {
  const results = new Map<string, "complete" | "error">();
  const tools: ToolSummary[] = [];

  for (const message of messages) {
    for (const block of message.content) {
      if (block.type === "tool_result") {
        results.set(block.toolUseId, block.isError ? "error" : "complete");
      }
    }
  }

  for (const message of messages) {
    for (const block of message.content) {
      if (block.type === "tool_use") {
        tools.push({
          id: block.id,
          name: block.name,
          status: results.get(block.id) ?? "requested",
        });
      }
    }
  }

  return tools.slice(-4);
}

function getEvidenceSummaries(messages: readonly ChatMessage[]): readonly EvidenceSummary[] {
  const summaries: EvidenceSummary[] = [];

  for (const message of messages) {
    for (const block of message.content) {
      if (block.type === "tool_result") {
        summaries.push({
          id: `${message.id}-${block.toolUseId}`,
          label: block.isError ? "操作异常" : "操作结果",
          detail: block.content.slice(0, 92),
        });
      }

      if (block.type === "thinking") {
        summaries.push({
          id: `${message.id}-thinking-${summaries.length}`,
          label: "推理过程",
          detail: block.text.slice(0, 92),
        });
      }
    }
  }

  return summaries.slice(-4);
}

function RecallRightRail({
  agentState,
  isStreaming,
  messages,
}: RecallRightRailProps): ReactElement {
  const toolSummaries = getToolSummaries(messages);
  const evidenceSummaries = getEvidenceSummaries(messages);
  const lastMessage = messages[messages.length - 1];
  const hasTerminalError = agentState === "error" || agentState === "offline";
  const responseLabel = hasTerminalError ? "异常" : isStreaming ? "接收中" : "就绪";
  const responseTone = hasTerminalError
    ? "text-danger"
    : isStreaming
      ? "text-primary"
      : "text-fg-secondary";
  const metrics: readonly RailMetric[] = [
    { label: "对话", value: String(messages.length) },
    { label: "操作", value: String(toolSummaries.length) },
    { label: "产出", value: String(evidenceSummaries.length) },
  ];

  return (
    <aside className="hidden w-[21rem] shrink-0 border-l border-border bg-surface xl:flex xl:flex-col">
      <div className="border-b border-border px-4 py-4">
        <div className="flex items-center justify-between">
          <div>
            <h3 className="text-sm font-semibold text-fg">任务进展</h3>
          </div>
          <div className={`flex h-9 w-9 items-center justify-center rounded-lg bg-bg ${agentStateTone(agentState)}`}>
            {isStreaming && !hasTerminalError ? <Loader2 className="h-4 w-4 animate-spin" /> : <Activity className="h-4 w-4" />}
          </div>
        </div>

        <div className="mt-4 grid grid-cols-3 gap-2">
          {metrics.map((metric) => (
            <div key={metric.label} className="rounded-[var(--radius-sm)] border border-border bg-bg px-2.5 py-2">
              <div className="text-[11px] text-fg-tertiary">{metric.label}</div>
              <div className="mt-1 text-sm font-semibold text-fg">{metric.value}</div>
            </div>
          ))}
        </div>
      </div>

      <div className="flex-1 space-y-4 overflow-y-auto p-4">
        <RailSection icon={<Activity className="h-4 w-4" />} title={hasTerminalError ? "异常" : "进行中"}>
          <div className="space-y-2">
            <RouteStep icon={<CircleDot className="h-3.5 w-3.5" />} label="当前状态" value={agentStateLabel(agentState)} tone={agentStateTone(agentState)} />
            <RouteStep
              icon={isStreaming && !hasTerminalError ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Clock3 className="h-3.5 w-3.5" />}
              label="响应"
              value={responseLabel}
              tone={responseTone}
            />
          </div>
        </RailSection>

        <RailSection icon={<SearchCheck className="h-4 w-4" />} title="产出">
          {evidenceSummaries.length === 0 ? (
            <EmptyRailState icon={<Layers3 className="h-4 w-4" />} text="助理执行操作后，产出将在此展示。" />
          ) : (
            <div className="space-y-2">
              {evidenceSummaries.map((item) => (
                <div key={item.id} className="rounded-[var(--radius-sm)] border border-border bg-bg px-3 py-2">
                  <div className="text-xs font-medium text-fg">{item.label}</div>
                  <div className="mt-1 line-clamp-2 text-xs leading-5 text-fg-tertiary">{item.detail}</div>
                </div>
              ))}
            </div>
          )}
        </RailSection>

        <RailSection icon={<Hammer className="h-4 w-4" />} title="已使用工具">
          {toolSummaries.length === 0 ? (
            <EmptyRailState icon={<Boxes className="h-4 w-4" />} text="本次会话尚未使用任何工具。" />
          ) : (
            <div className="space-y-2">
              {toolSummaries.map((tool) => (
                <div key={tool.id} className="flex items-center justify-between rounded-[var(--radius-sm)] border border-border bg-bg px-3 py-2">
                  <span className="min-w-0 truncate text-xs font-medium text-fg">{tool.name}</span>
                  <ToolStatus status={tool.status} />
                </div>
              ))}
            </div>
          )}
        </RailSection>

        <RailSection icon={<FileText className="h-4 w-4" />} title="会话信息">
          <div className="rounded-[var(--radius-sm)] border border-border bg-bg px-3 py-3">
            <div className="flex items-center gap-2 text-xs font-medium text-fg">
              <Sparkles className="h-3.5 w-3.5 text-primary" />
              当前会话
            </div>
            <div className="mt-2 text-xs leading-5 text-fg-tertiary">
              {lastMessage
                ? `最近更新 ${formatTime(lastMessage.timestamp)}`
                : "开始对话后，会话信息将在此展示。"}
            </div>
          </div>
        </RailSection>
      </div>
    </aside>
  );
}

function RailSection({
  icon,
  title,
  children,
}: {
  readonly icon: ReactElement;
  readonly title: string;
  readonly children: ReactElement;
}): ReactElement {
  return (
    <section>
      <div className="mb-2 flex items-center gap-2 text-xs font-semibold uppercase text-fg-tertiary">
        {icon}
        <span>{title}</span>
      </div>
      {children}
    </section>
  );
}

function RouteStep({
  icon,
  label,
  value,
  tone,
}: {
  readonly icon: ReactElement;
  readonly label: string;
  readonly value: string;
  readonly tone: string;
}): ReactElement {
  return (
    <div className="flex items-center justify-between rounded-[var(--radius-sm)] border border-border bg-bg px-3 py-2">
      <div className="flex min-w-0 items-center gap-2 text-xs text-fg-tertiary">
        <span className={tone}>{icon}</span>
        <span>{label}</span>
      </div>
      <span className={`ml-2 truncate text-xs font-semibold ${tone}`}>{value}</span>
    </div>
  );
}

function EmptyRailState({
  icon,
  text,
}: {
  readonly icon: ReactElement;
  readonly text: string;
}): ReactElement {
  return (
    <div className="flex items-start gap-2 rounded-[var(--radius-sm)] border border-border bg-bg px-3 py-3 text-xs leading-5 text-fg-tertiary">
      <span className="mt-0.5 text-fg-tertiary">{icon}</span>      <span>{text}</span>
    </div>
  );
}

function ToolStatus({ status }: { readonly status: ToolSummary["status"] }): ReactElement {
  if (status === "complete") {
    return (
      <span className="flex items-center gap-1 text-xs font-medium text-success">
        <CheckCircle2 className="h-3 w-3" />
        完成
      </span>
    );
  }

  if (status === "error") {
    return <span className="text-xs font-medium text-danger">异常</span>;
  }

  return <span className="text-xs font-medium text-primary">等待中</span>;
}

export { RecallRightRail };
