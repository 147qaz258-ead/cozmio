import type { ReactElement } from "react";
import type { OfficeEntity } from "./AgentPanel";
import type { RuntimeSessionSummary } from "@/contracts/runtime";
import type { LucideIcon } from "lucide-react";
import { Activity, CheckCircle2, Clock3, Database, Loader2, Radio } from "lucide-react";

interface OfficeTaskRailProps {
  live: OfficeEntity[];
  catalog: OfficeEntity[];
  catalogCount: number;
  runtimeSessions: RuntimeSessionSummary[];
  runtimeLoading: boolean;
  runtimeError: string | null;
  onSelect: (id: string) => void;
}

const STATUS_META: Record<string, { label: string; tone: string; icon: LucideIcon }> = {
  running: { label: "进行中", tone: "text-[#6c5ce7]", icon: Loader2 },
  installed: { label: "待命中", tone: "text-[#2D8A4E]", icon: Clock3 },
  available: { label: "可用", tone: "text-[#2D8A4E]", icon: CheckCircle2 },
};

export function OfficeTaskRail({
  live,
  catalog,
  catalogCount,
  runtimeSessions,
  runtimeLoading,
  runtimeError,
  onSelect,
}: OfficeTaskRailProps): ReactElement {
  const activeLive = live.filter((item) => item.status === "running");
  const standbyLive = live.filter((item) => item.status !== "running");
  const visibleSessions = [...runtimeSessions]
    .sort((a, b) => timestampValue(b.updated_at || b.created_at) - timestampValue(a.updated_at || a.created_at))
    .slice(0, 5);

  return (
    <aside className="office-side-overlay min-h-0 overflow-y-auto px-5 py-5">
      <div className="mb-4 flex items-center justify-between">
        <div>
          <div className="text-[10px] font-bold uppercase tracking-widest text-fg-tertiary">任务流</div>
          <h3 className="mt-1 text-base font-bold text-fg">真实活动</h3>
        </div>
        <span className="rounded-full border border-border bg-surface px-2 py-1 text-[10px] font-medium text-fg-secondary">
          {runtimeLoading ? "刷新中" : "全部"}
        </span>
      </div>

      <section className="rounded-2xl border border-border-soft bg-surface/90 p-4 shadow-[0_16px_40px_rgba(66,76,104,0.08)]">
        <div className="mb-3 flex items-center justify-between">
          <span className="flex items-center gap-2 text-xs font-bold text-fg">
            <Radio className="h-3.5 w-3.5 text-success" />
            执行体
          </span>
          <small className="text-[10px] text-fg-muted">{live.length} 个真实注册</small>
        </div>
        <div className="space-y-2">
          {live.length === 0 && (
            <EmptyLine label="暂无后端执行体数据" />
          )}
          {[...activeLive, ...standbyLive].slice(0, 4).map((item) => {
            const meta = STATUS_META[item.status] || STATUS_META.installed;
            const Icon = meta.icon;
            return (
              <button
                key={item.id}
                onClick={() => onSelect(item.id)}
                className="flex w-full items-center gap-3 rounded-xl border border-border-soft bg-bg px-3 py-2 text-left transition-colors hover:bg-white"
              >
                <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-warm-100">
                  <Icon className={`h-4 w-4 ${meta.tone} ${item.status === "running" ? "animate-spin" : ""}`} />
                </span>
                <span className="min-w-0 flex-1">
                  <span className="flex items-center justify-between gap-2">
                    <strong className="truncate text-xs font-bold text-fg">{item.name}</strong>
                    <small className={`shrink-0 text-[10px] font-medium ${meta.tone}`}>{meta.label}</small>
                  </span>
                  <span className="mt-0.5 block truncate text-[10px] text-fg-secondary">
                    {item.detail || item.station || item.kind}
                  </span>
                </span>
              </button>
            );
          })}
        </div>
      </section>

      <section className="mt-4 rounded-2xl border border-border-soft bg-surface/90 p-4 shadow-[0_16px_40px_rgba(66,76,104,0.08)]">
        <div className="mb-3 flex items-center justify-between">
          <span className="flex items-center gap-2 text-xs font-bold text-fg">
            <Activity className="h-3.5 w-3.5 text-primary" />
            运行会话
          </span>
          <small className="text-[10px] text-fg-muted">{runtimeSessions.length} 个 session</small>
        </div>
        <div className="relative space-y-2">
          {visibleSessions.length > 0 && <div className="absolute bottom-6 left-[15px] top-6 w-px bg-border-soft" />}
          {runtimeError && <EmptyLine label="运行会话读取失败" detail={runtimeError} />}
          {!runtimeError && visibleSessions.length === 0 && (
            <EmptyLine label={runtimeLoading ? "正在读取运行会话" : "暂无运行会话事件"} />
          )}
          {visibleSessions.map((session) => (
            <div
              key={session.session_id}
              className="relative flex gap-3 rounded-xl border border-border-soft bg-bg px-3 py-2.5"
            >
              <span className="relative z-10 mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-full bg-white">
                <Database className="h-4 w-4 text-primary" />
              </span>
              <span className="min-w-0 flex-1">
                <span className="flex items-center justify-between gap-2">
                  <strong className="truncate text-xs font-bold text-fg">{session.title || session.capability_id}</strong>
                  <small className="shrink-0 text-[10px] text-fg-muted">{formatSessionTime(session.updated_at || session.created_at)}</small>
                </span>
                <span className="mt-1 block text-[11px] leading-snug text-fg-secondary">
                  {session.capability_id} · {session.event_count} 事件 · {session.artifact_count} 产物
                </span>
                <span className="mt-1 block truncate text-[10px] text-fg-muted">{session.session_id}</span>
              </span>
            </div>
          ))}
        </div>
      </section>

      <section className="mt-4 rounded-2xl border border-border-soft bg-surface/90 p-4 shadow-[0_16px_40px_rgba(66,76,104,0.08)]">
        <div className="text-[10px] font-bold uppercase tracking-widest text-fg-tertiary">召唤队列</div>
        <div className="mt-2 flex items-end justify-between">
          <span className="text-2xl font-bold text-fg">{catalogCount}</span>
          <span className="text-xs text-fg-secondary">候补模块</span>
        </div>
        <div className="mt-3 space-y-2">
          {catalog.length === 0 && <EmptyLine label="暂无候补模块" />}
          {catalog.slice(0, 3).map((item) => (
            <button
              key={item.id}
              onClick={() => onSelect(item.id)}
              className="flex w-full items-center justify-between rounded-lg border border-border-soft bg-bg px-3 py-2 text-left hover:bg-white"
            >
              <span className="min-w-0">
                <strong className="block truncate text-xs text-fg">{item.name}</strong>
                <small className="block truncate text-[10px] text-fg-muted">{item.detail || item.station}</small>
              </span>
              <span className="ml-3 shrink-0 text-[10px] font-medium text-primary">{item.statusLabel || item.status}</span>
            </button>
          ))}
        </div>
      </section>
    </aside>
  );
}

function EmptyLine({ label, detail }: { label: string; detail?: string }): ReactElement {
  return (
    <div className="rounded-xl border border-dashed border-border-soft bg-bg/70 px-3 py-3 text-sm text-fg-secondary">
      <span className="block">{label}</span>
      {detail && <small className="mt-1 block truncate text-[10px] text-fg-muted">{detail}</small>}
    </div>
  );
}

function timestampValue(value?: string | null): number {
  if (!value) return 0;
  const parsed = Date.parse(value);
  return Number.isFinite(parsed) ? parsed : 0;
}

function formatSessionTime(value?: string | null): string {
  const parsed = timestampValue(value);
  if (!parsed) return "--:--";
  const d = new Date(parsed);
  return `${d.getHours().toString().padStart(2, "0")}:${d.getMinutes().toString().padStart(2, "0")}`;
}
