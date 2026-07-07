import type { ReactElement } from "react";
import { useAgentStateStore, type AgentState } from "@/stores";

/**
 * Map agent state to a human-readable label.
 */
function stateLabel(state: AgentState): string {
  const labels: Record<AgentState, string> = {
    idle: "待机",
    monitoring: "监控中",
    analyzing: "分析中",
    confirm: "待确认",
    executing: "执行中",
    done: "已完成",
    error: "异常",
    offline: "离线",
  };
  return labels[state];
}

/**
 * Map agent state to the dot color class.
 */
function stateDotClass(state: AgentState): string {
  const colorMap: Record<AgentState, string> = {
    idle: "bg-warm-500",
    monitoring: "bg-primary",
    analyzing: "bg-primary",
    confirm: "bg-warning",
    executing: "bg-warning",
    done: "bg-success",
    error: "bg-danger",
    offline: "bg-warm-400",
  };
  return colorMap[state];
}

/**
 * Map agent state to a glow effect class.
 */
function stateGlowClass(state: AgentState): string {
  const glowMap: Record<AgentState, string> = {
    idle: "",
    monitoring: "shadow-[0_0_6px_rgba(201,100,66,0.6)]",
    analyzing: "shadow-[0_0_6px_rgba(201,100,66,0.6)]",
    confirm: "shadow-[0_0_6px_rgba(212,168,67,0.6)]",
    executing: "shadow-[0_0_6px_rgba(212,168,67,0.6)]",
    done: "shadow-[0_0_6px_rgba(45,138,78,0.6)]",
    error: "shadow-[0_0_6px_rgba(181,51,51,0.6)]",
    offline: "",
  };
  return glowMap[state];
}

/**
 * Whether the state should show a pulsing animation.
 */
function isPulsing(state: AgentState): boolean {
  return state === "monitoring" || state === "analyzing" || state === "executing";
}

/**
 * AgentStatus renders the current agent state with an animated dot.
 *
 * Used both in the sidebar and potentially in the agent panel.
 * The dot pulses when the agent is actively working.
 */
function AgentStatus(): ReactElement {
  const agentState = useAgentStateStore((s) => s.agentState);
  const dotClass = stateDotClass(agentState);
  const glowClass = stateGlowClass(agentState);
  const pulsing = isPulsing(agentState);

  return (
    <div className="flex items-center gap-2">
      <div
        className={`h-3 w-3 shrink-0 rounded-full transition-all ${dotClass} ${glowClass} ${pulsing ? "animate-pulse" : ""}`}
      />
      <span className="text-xs font-medium text-fg-secondary">
        {stateLabel(agentState)}
      </span>
    </div>
  );
}

export { AgentStatus };
