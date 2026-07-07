/**
 * WorkstationHero — 工作站状态区
 *
 * Agent 图像 + 执行端状态 + 可见数 + 摘要 + 元数据药丸
 */

import { useState } from "react";
import { useHomeStore } from "@/stores/homeStore";
import {
  buildExecutionPresence,
  agentVisualState,
  agentImageForVisualState,
  presenceStatusLabel,
  presenceBorderClass,
  presenceBgClass,
  presenceTextClass,
  pickPrimaryTarget,
} from "@/lib/presenceModel";

export function WorkstationHero() {
  const state = useHomeStore();
  const [imgError, setImgError] = useState(false);

  const presence = buildExecutionPresence(state);
  const visualState = agentVisualState(state, presence);
  const imageSrc = agentImageForVisualState(visualState);
  const primary = pickPrimaryTarget(presence);
  const activeCount = presence.targets.filter(
    (t) => t.status === "working" || t.status === "online"
  ).length;
  const totalCount = presence.targets.length;

  return (
    <div
      className={[
        "rounded-xl border p-5 shadow-sm bg-gradient-to-br from-[#fffaf0] to-[#f9f4eb]",
        presenceBorderClass(presence.overall_status),
      ].join(" ")}
    >
      <div className="flex gap-5">
        {/* Agent 图像 */}
        {imgError ? (
          <div
            className={[
              "flex h-24 w-24 shrink-0 items-center justify-center rounded-xl text-3xl font-bold text-white",
              presenceBgClass(visualState),
            ].join(" ")}
          >
            {visualState.charAt(0).toUpperCase()}
          </div>
        ) : (
          <img
            src={imageSrc}
            alt=""
            className="h-24 w-24 shrink-0 rounded-xl object-cover"
            onError={() => setImgError(true)}
          />
        )}

        {/* 状态文本 */}
        <div className="min-w-0 flex-1">
          <div className="text-[10px] font-bold uppercase tracking-widest text-fg-tertiary">
            执行端状态
          </div>
          <div
            className={[
              "mt-1 text-base font-semibold",
              presenceTextClass(presence.overall_status),
            ].join(" ")}
          >
            {presenceStatusLabel(presence.overall_status)} · {activeCount}/
            {totalCount} 可见
          </div>
          <p className="mt-1.5 text-sm leading-relaxed text-fg-secondary">
            {presence.summary}
          </p>

          {/* 主目标元数据 */}
          {primary && (
            <div className="mt-2 flex flex-wrap gap-2">
              <span className="rounded-md bg-warm-100 px-2 py-0.5 text-xs font-medium text-warm-700">
                {primary.label}
              </span>
              <span className="rounded-md bg-warm-100 px-2 py-0.5 text-xs text-fg-secondary">
                {primary.detail}
              </span>
              {state.inferenceSource && (
                <span className="rounded-md bg-warm-100 px-2 py-0.5 text-xs text-fg-tertiary">
                  {state.inferenceSource}
                </span>
              )}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
