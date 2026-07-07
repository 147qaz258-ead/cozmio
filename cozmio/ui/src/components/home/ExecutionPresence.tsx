/**
 * ExecutionPresence — 执行目标卡片网格
 *
 * 展示 4 个执行目标（桌面宿主、观察循环、Relay Engine、Claude Code）
 * 每个卡片包含状态灯、类型、名称、状态、详情、心跳时间和会话ID。
 */

import { useHomeStore } from "@/stores/homeStore";
import {
  buildExecutionPresence,
  presenceStatusLabel,
  presenceTextClass,
  presenceBorderClass,
  compactAgeLabel,
} from "@/lib/presenceModel";
import { StatusBeacon } from "@/components/shared";

function shortId(id: string | null): string {
  if (!id) return "";
  return id.length > 8 ? id.slice(0, 8) + "…" : id;
}

export function ExecutionPresence() {
  const state = useHomeStore();
  const presence = buildExecutionPresence({
    ...state,
    running_state: state.agentState,
    relay_execution: state.relayExecution,
    current_task: state.currentTask,
    pending_confirmation: state.pendingConfirmation,
    poll_interval_secs: state.interval,
  });

  if (!presence.targets.length) return null;

  return (
    <section>
      <div className="mb-3 text-[10px] font-bold uppercase tracking-widest text-fg-tertiary">
        执行目标
      </div>
      <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        {presence.targets.map((target) => (
          <article
            key={target.id}
            className={[
              "rounded-xl border p-3 transition-colors",
              presenceBorderClass(target.status),
            ].join(" ")}
          >
            {/* 顶部：状态灯 + 类型 */}
            <div className="flex items-center justify-between gap-2">
              <StatusBeacon status={target.status} size="sm" />
              <span className="text-[10px] uppercase tracking-wider text-fg-tertiary">
                {target.kind}
              </span>
            </div>

            {/* 名称 */}
            <div className="mt-2 text-sm font-semibold text-fg">
              {target.label}
            </div>

            {/* 状态 */}
            <div
              className={[
                "mt-0.5 text-xs font-medium",
                presenceTextClass(target.status),
              ].join(" ")}
            >
              {presenceStatusLabel(target.status)}
            </div>

            {/* 详情 */}
            <div className="mt-1 text-xs leading-relaxed text-fg-secondary">
              {target.detail}
            </div>

            {/* 底部：心跳 + 会话 */}
            <div className="mt-2 flex items-center gap-2 text-[10px] text-fg-muted">
              <span>{compactAgeLabel(target.heartbeat_age_secs)}</span>
              {target.session_id ? (
                <span className="rounded bg-warm-100 px-1 text-fg-tertiary">
                  {shortId(target.session_id)}
                </span>
              ) : (
                <span>待机</span>
              )}
            </div>

            {/* 任务文本（如果有） */}
            {target.task && (
              <div className="mt-1.5 rounded-md bg-warm-50 px-2 py-1 text-xs text-fg-secondary">
                {target.task}
              </div>
            )}
          </article>
        ))}
      </div>
    </section>
  );
}
