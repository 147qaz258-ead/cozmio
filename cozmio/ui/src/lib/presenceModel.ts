/**
 * PresenceModel — 状态派生逻辑
 *
 * 从 PresenceModel.js 移植为类型化的 TypeScript。
 * 接收后端状态，产出 presence 数据结构，供 UI 渲染。
 */

// ── Relay 状态分类 ──────────────────────────────────────────

const ACTIVE_RELAY_STATUSES = new Set([
  "connecting",
  "dispatching",
  "running",
  "waiting",
  "interrupting",
]);
const ATTENTION_RELAY_STATUSES = new Set([
  "relay_unavailable",
  "subscription_error",
  "interrupt_error",
]);
const FAILED_RELAY_STATUSES = new Set([
  "failed",
  "error",
  "dispatch_error",
]);
const DONE_RELAY_STATUSES = new Set([
  "completed",
  "done",
  "interrupted",
]);

// ── 类型定义 ────────────────────────────────────────────────

export type PresenceStatus =
  | "online"
  | "working"
  | "attention"
  | "degraded"
  | "offline"
  | "unknown";

export type AgentVisualState =
  | "idle"
  | "monitoring"
  | "analyzing"
  | "confirm"
  | "executing"
  | "done"
  | "error"
  | "offline";

export interface ExecutionTarget {
  id: string;
  label: string;
  kind: string;
  status: PresenceStatus;
  detail: string;
  heartbeat_age_secs: number | null;
  session_id: string | null;
  task: string | null;
}

export interface ExecutionPresence {
  overall_status: PresenceStatus;
  summary: string;
  targets: ExecutionTarget[];
  updated_at: number;
}

/** 宽松输入状态：兼容 snake_case 后端和 camelCase 前端 */
export interface PresenceInputState {
  running_state?: string;
  agentState?: string;
  tray_state?: string;
  relay_execution?: RelayExecutionLike | null;
  relayExecution?: RelayExecutionLike | null;
  current_task?: { task_text?: string; taskText?: string } | null;
  currentTask?: { task_text?: string; taskText?: string } | null;
  pending_confirmation?: { task_text?: string; taskText?: string } | null;
  pendingConfirmation?: { task_text?: string; taskText?: string } | null;
  poll_interval_secs?: number;
  interval?: number;
  visual_state_override?: AgentVisualState;
}

interface RelayExecutionLike {
  relay_status?: string;
  updated_at?: number | null;
  session_id?: string | null;
  error_message?: string | null;
}

// ── 常量 ────────────────────────────────────────────────────

export const PRESENCE_LABELS: Record<PresenceStatus, string> = {
  online: "在线",
  working: "工作中",
  attention: "待处理",
  degraded: "异常",
  offline: "离线",
  unknown: "待机",
};

export const PRESENCE_COLORS: Record<PresenceStatus, string> = {
  online: "#34c759",
  working: "#0a84ff",
  attention: "#ff9f0a",
  degraded: "#ff3b30",
  offline: "#cc6a6a",
  unknown: "#8e8e93",
};

const STATUS_PRIORITY: Record<PresenceStatus, number> = {
  degraded: 5,
  offline: 4,
  attention: 3,
  working: 2,
  online: 1,
  unknown: 0,
};

// ── 主函数 ──────────────────────────────────────────────────

export function buildExecutionPresence(
  state: PresenceInputState = {}
): ExecutionPresence {
  const now = Math.floor(Date.now() / 1000);
  const runningState = state.running_state || state.agentState || "Stopped";
  const trayState = state.tray_state || "";
  const relayExecution =
    state.relay_execution || state.relayExecution || null;
  const currentTask = state.current_task || state.currentTask || null;
  const pendingConfirmation =
    state.pending_confirmation || state.pendingConfirmation || null;
  const relayStatus = relayExecution?.relay_status || "";
  const relayUpdatedAt = relayExecution?.updated_at || null;
  const sessionId = relayExecution?.session_id || null;
  const taskText = taskTextFrom(currentTask, pendingConfirmation);

  const targets: ExecutionTarget[] = [
    {
      id: "desktop-host",
      label: "桌面宿主",
      kind: "host",
      status: "online",
      detail: "主进程正在上报状态",
      heartbeat_age_secs: 0,
      session_id: null,
      task: null,
    },
    {
      id: "monitor-loop",
      label: "观察循环",
      kind: "monitor",
      status:
        trayState === "processing"
          ? "working"
          : runningState === "Running"
            ? "online"
            : "offline",
      detail:
        trayState === "processing"
          ? "正在分析前台窗口"
          : runningState === "Running"
            ? `以 ${state.poll_interval_secs || state.interval || 3}s 间隔观察`
            : "监控循环已停止",
      heartbeat_age_secs: null,
      session_id: null,
      task: null,
    },
    buildRelayTarget(relayExecution, relayStatus, relayUpdatedAt, now),
    buildClaudeTarget(
      relayExecution,
      relayStatus,
      sessionId,
      taskText,
      relayUpdatedAt,
      now
    ),
  ];

  const overallStatus = computeOverallStatus(targets, pendingConfirmation);
  return {
    overall_status: overallStatus,
    summary: summaryFor(
      overallStatus,
      targets,
      pendingConfirmation,
      relayExecution
    ),
    targets,
    updated_at: now,
  };
}

export function agentVisualState(
  state: PresenceInputState = {},
  presence: ExecutionPresence | null = null
): AgentVisualState {
  if (state.visual_state_override) return state.visual_state_override;
  const computedPresence = presence || buildExecutionPresence(state);
  const relayExecution =
    state.relay_execution || state.relayExecution || null;
  const relayStatus = relayExecution?.relay_status || "";
  const runningState = state.running_state || state.agentState || "Stopped";
  const trayState = state.tray_state || "";

  if (state.pending_confirmation || state.pendingConfirmation) return "confirm";
  if (
    FAILED_RELAY_STATUSES.has(relayStatus) ||
    ATTENTION_RELAY_STATUSES.has(relayStatus)
  )
    return "error";
  if (DONE_RELAY_STATUSES.has(relayStatus) && relayStatus !== "interrupted")
    return "done";
  if (ACTIVE_RELAY_STATUSES.has(relayStatus)) return "executing";
  if (trayState === "processing") return "analyzing";
  if (runningState === "Running") return "monitoring";
  if (computedPresence.overall_status === "offline") return "offline";
  return "idle";
}

export function agentImageForVisualState(
  visualState: AgentVisualState | string
): string {
  const normalized = visualState || "idle";
  return `./assets/agent-states/agent-${normalized}.png`;
}

// ── 辅助函数 ────────────────────────────────────────────────

function buildRelayTarget(
  relayExecution: RelayExecutionLike | null,
  relayStatus: string,
  updatedAt: number | null,
  now: number
): ExecutionTarget {
  if (!relayExecution) {
    return {
      id: "relay-engine",
      label: "Relay Engine",
      kind: "relay",
      status: "unknown",
      detail: "尚无接力会话，等待首次派发",
      heartbeat_age_secs: null,
      session_id: null,
      task: null,
    };
  }

  let status: PresenceStatus = "unknown";
  if (ACTIVE_RELAY_STATUSES.has(relayStatus)) status = "working";
  else if (ATTENTION_RELAY_STATUSES.has(relayStatus)) status = "attention";
  else if (FAILED_RELAY_STATUSES.has(relayStatus)) status = "degraded";
  else if (DONE_RELAY_STATUSES.has(relayStatus)) status = "online";

  return {
    id: "relay-engine",
    label: "Relay Engine",
    kind: "relay",
    status,
    detail: relayDetail(relayStatus, relayExecution),
    heartbeat_age_secs: ageFrom(updatedAt, now),
    session_id: relayExecution.session_id || null,
    task: null,
  };
}

function buildClaudeTarget(
  relayExecution: RelayExecutionLike | null,
  relayStatus: string,
  sessionId: string | null,
  taskText: string | null,
  updatedAt: number | null,
  now: number
): ExecutionTarget {
  if (!sessionId) {
    return {
      id: "claude-code",
      label: "Claude Code",
      kind: "executor",
      status: "unknown",
      detail: "没有活跃执行会话",
      heartbeat_age_secs: null,
      session_id: null,
      task: null,
    };
  }

  let status: PresenceStatus = "unknown";
  if (ACTIVE_RELAY_STATUSES.has(relayStatus)) status = "working";
  else if (DONE_RELAY_STATUSES.has(relayStatus)) status = "online";
  else if (
    FAILED_RELAY_STATUSES.has(relayStatus) ||
    ATTENTION_RELAY_STATUSES.has(relayStatus)
  )
    status = "degraded";

  return {
    id: "claude-code",
    label: "Claude Code",
    kind: "executor",
    status,
    detail: executorDetail(relayStatus, relayExecution),
    heartbeat_age_secs: ageFrom(updatedAt, now),
    session_id: sessionId,
    task: taskText,
  };
}

function computeOverallStatus(
  targets: ExecutionTarget[],
  pendingConfirmation: unknown
): PresenceStatus {
  if (pendingConfirmation) return "attention";
  return targets.reduce<PresenceStatus>(
    (highest, target) =>
      STATUS_PRIORITY[target.status] > STATUS_PRIORITY[highest]
        ? target.status
        : highest,
    "unknown"
  );
}

function summaryFor(
  overallStatus: PresenceStatus,
  targets: ExecutionTarget[],
  pendingConfirmation: unknown,
  relayExecution: RelayExecutionLike | null
): string {
  if (pendingConfirmation) return "有任务正在等待你确认。";
  if (overallStatus === "degraded")
    return "至少一个执行端出现异常，需要查看详情。";
  if (overallStatus === "offline")
    return "观察循环已停止，执行链路没有主动工作。";
  if (overallStatus === "attention")
    return "接力层需要处理，建议查看当前交接。";
  if (overallStatus === "working") {
    const active = targets.find((t) => t.status === "working");
    return active ? `${active.label} 正在工作。` : "执行链路正在工作。";
  }
  if (relayExecution?.session_id) return "最近的执行会话已收束。";
  return "工位待机，等待观察或派发。";
}

function relayDetail(
  relayStatus: string,
  relayExecution: RelayExecutionLike | null
): string {
  if (!relayStatus) return "接力层待机";
  if (relayStatus === "connecting") return "正在连接接力层";
  if (relayStatus === "dispatching") return "正在派发任务";
  if (relayStatus === "running") return "会话正在运行";
  if (relayStatus === "waiting") return "等待执行端响应";
  if (relayStatus === "interrupting") return "正在中断会话";
  if (relayStatus === "completed" || relayStatus === "done")
    return "最近会话已完成";
  if (relayStatus === "interrupted") return "最近会话已中断";
  if (relayStatus === "relay_unavailable") return "Relay 暂不可用";
  if (relayStatus === "subscription_error") return "进展订阅失败";
  if (relayStatus === "dispatch_error") return "派发失败";
  if (relayStatus === "failed" || relayStatus === "error")
    return relayExecution?.error_message || "Relay 报错";
  return relayStatus;
}

function executorDetail(
  relayStatus: string,
  relayExecution: RelayExecutionLike | null
): string {
  if (ACTIVE_RELAY_STATUSES.has(relayStatus)) return "执行会话活跃";
  if (DONE_RELAY_STATUSES.has(relayStatus)) return "最近任务已结束";
  if (
    FAILED_RELAY_STATUSES.has(relayStatus) ||
    ATTENTION_RELAY_STATUSES.has(relayStatus)
  ) {
    return relayExecution?.error_message || "执行链路异常";
  }
  return "执行端状态未知";
}

function taskTextFrom(
  currentTask: { task_text?: string; taskText?: string } | null,
  pendingConfirmation: { task_text?: string; taskText?: string } | null
): string | null {
  return (
    currentTask?.task_text ||
    currentTask?.taskText ||
    pendingConfirmation?.task_text ||
    pendingConfirmation?.taskText ||
    null
  );
}

function ageFrom(timestamp: number | null, now: number): number | null {
  if (!timestamp) return null;
  return Math.max(0, now - Number(timestamp));
}

// ── 导出的工具函数 ──────────────────────────────────────────

export function presenceStatusLabel(status: PresenceStatus | string): string {
  return (
    PRESENCE_LABELS[status as PresenceStatus] || PRESENCE_LABELS.unknown
  );
}

export function pickPrimaryTarget(
  presence: ExecutionPresence | null
): ExecutionTarget | null {
  const targets = presence?.targets || [];
  return (
    targets
      .slice()
      .sort(
        (a, b) => STATUS_PRIORITY[b.status] - STATUS_PRIORITY[a.status]
      )[0] || null
  );
}

export function primaryActionForPresence(
  state: PresenceInputState = {},
  _presence: ExecutionPresence | null = null
): { action: string; label: string; className: string } {
  if (state.pending_confirmation || state.pendingConfirmation) {
    return { action: "confirm", label: "确认", className: "btn-warning" };
  }

  const relayExecution =
    state.relay_execution || state.relayExecution || null;
  const relayStatus = relayExecution?.relay_status || "";
  if (ACTIVE_RELAY_STATUSES.has(relayStatus)) {
    return { action: "interrupt", label: "中断", className: "btn-danger" };
  }

  const runningState = state.running_state || state.agentState || "Stopped";
  if (runningState === "Running") {
    return { action: "toggle", label: "暂停", className: "btn-secondary" };
  }

  return { action: "toggle", label: "启动", className: "btn-primary" };
}

export function compactAgeLabel(age: number | null): string {
  if (age == null) return "无心跳";
  if (age < 3) return "刚刚";
  if (age < 60) return `${age}s 前`;
  return `${Math.floor(age / 60)}m 前`;
}

// ── Tailwind 辅助（替代 legacy CSS tone-* 类）──────────────

export function presenceDotClass(status: PresenceStatus | string): string {
  const map: Record<string, string> = {
    online: "bg-[#34c759] shadow-[0_0_6px_rgba(52,199,89,0.45)]",
    working: "bg-[#0a84ff] shadow-[0_0_6px_rgba(10,132,255,0.45)]",
    attention: "bg-[#ff9f0a] shadow-[0_0_6px_rgba(255,159,10,0.45)]",
    degraded: "bg-[#ff3b30] shadow-[0_0_6px_rgba(255,59,48,0.45)]",
    offline: "bg-[#cc6a6a]",
    unknown: "bg-[#8e8e93]",
  };
  return map[status] || map.unknown;
}

export function presenceBorderClass(
  status: PresenceStatus | string
): string {
  const map: Record<string, string> = {
    online: "border-[#34c759]/30",
    working: "border-[#0a84ff]/30",
    attention: "border-[#ff9f0a]/30",
    degraded: "border-[#ff3b30]/30",
    offline: "border-[#cc6a6a]/30",
    unknown: "border-[#8e8e93]/30",
  };
  return map[status] || map.unknown;
}

export function presenceTextClass(
  status: PresenceStatus | string
): string {
  const map: Record<string, string> = {
    online: "text-[#34c759]",
    working: "text-[#0a84ff]",
    attention: "text-[#ff9f0a]",
    degraded: "text-[#ff3b30]",
    offline: "text-[#cc6a6a]",
    unknown: "text-[#8e8e93]",
  };
  return map[status] || map.unknown;
}

export function presenceBgClass(
  visualState: AgentVisualState | string
): string {
  const map: Record<string, string> = {
    idle: "bg-warm-400",
    monitoring: "bg-primary",
    analyzing: "bg-primary",
    confirm: "bg-warning",
    executing: "bg-[#0a84ff]",
    done: "bg-success",
    error: "bg-danger",
    offline: "bg-[#8e8e93]",
  };
  return map[visualState] || map.idle;
}

/** AgentState → 中文标签（用于侧边栏状态指示器） */
export function agentStateLabel(
  state: string
): string {
  const map: Record<string, string> = {
    idle: "待机",
    monitoring: "监控中",
    analyzing: "分析中",
    confirm: "待确认",
    executing: "执行中",
    done: "已完成",
    error: "异常",
    offline: "离线",
  };
  return map[state] || state;
}

/** 判断 relay 是否可中断 */
export function isRelayInterruptible(
  relayStatus?: string
): boolean {
  if (!relayStatus) return false;
  return ACTIVE_RELAY_STATUSES.has(relayStatus);
}
