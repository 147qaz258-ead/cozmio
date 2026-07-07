/**
 * HomeStore — 主页面板状态
 *
 * 管理 StatusPanel 的所有状态：引擎状态、交接、任务提案、更新等。
 * 从 StatusPanel.js 的 mergedState 移植。
 */

import { create } from "zustand";

// ── 类型定义 ────────────────────────────────────────────────

export interface WindowInfo {
  title: string;
  processName: string;
  processId?: number;
  monitorIndex?: number;
  promptDebug?: unknown;
}

export interface RuntimeSignal {
  signal_id: string;
  source: string;
  observed_at: string;
  window_title: string;
  process_name: string;
  facts: string[];
  source_refs: string[];
  raw_excerpt?: string;
}

export interface PendingConfirmation {
  trace_id?: string;
  traceId?: string;
  task_text?: string;
  taskText?: string;
}

export interface CurrentTask {
  trace_id?: string;
  traceId?: string;
  task_text?: string;
  taskText?: string;
  source_window?: string;
  sourceWindow?: string;
  source_process?: string;
  sourceProcess?: string;
  created_at?: string;
  createdAt?: string;
  task_state?: string;
  taskState?: string;
}

export interface RelayExecution {
  transport?: string;
  session_id?: string;
  relay_status?: string;
  updated_at?: number;
  progress?: unknown[];
  result_summary?: string;
  result_output?: string;
  error_message?: string;
}

export interface LastJudgment {
  judgment?: string;
  status_label?: string;
  statusLabel?: string;
  model_text?: string;
  modelText?: string;
  system_action?: string;
  systemAction?: string;
  grounds?: string;
  recent_window_activity?: string;
}

export interface RunGuide {
  current_goal?: { body: string; source: string };
  interruption_preference?: { tolerance: string };
}

export interface MemoryDebug {
  hot_context?: string;
  recent_memories?: string;
  hot_context_proposals?: string;
  recall_memories?: string;
  recall_feedback_facts?: string;
  memory_retrieval_health?: Record<string, unknown>;
  recall_route?: string;
  recall_surface?: string;
  recall_window_title?: string;
  recall_process_name?: string;
  recall_hot_context_text?: string;
  [key: string]: unknown;
}

export interface TaskProposal {
  proposal_id: string;
  task_id: string;
  proposed_title: string;
  proposed_next_step: string;
  source_refs: string[];
  missing_questions: string[];
}

export interface ProposalFeedback {
  type: "success" | "info";
  message: string;
}

// ── Store 状态 ──────────────────────────────────────────────

export interface HomeState {
  // 引擎状态
  agentState: string;
  trayState: string;
  interval: number;
  ollamaUrl: string;
  modelName: string;

  // 运行时信息
  windowInfo: WindowInfo | null;
  lastJudgment: LastJudgment | null;
  runtimeSignal: RuntimeSignal | null;
  pendingConfirmation: PendingConfirmation | null;
  currentTask: CurrentTask | null;
  relayExecution: RelayExecution | null;
  inferenceSource: string | null;
  runGuide: RunGuide | null;
  memoryDebug: MemoryDebug | null;

  // 任务提案
  taskProposals: TaskProposal[];

  // 更新
  updatePendingVersion: string | null;

  // UI 状态
  hiddenRuntimeSignalId: string | null;
  proposalEditActive: string | null;
  proposalFeedback: Record<string, ProposalFeedback> | null;
}

// ── Store Actions ───────────────────────────────────────────

export interface HomeActions {
  setState: (payload: Partial<HomeState>) => void;
  setAgentState: (state: string) => void;
  setUpdatePendingVersion: (version: string | null) => void;
  dismissRuntimeSignal: (signalId: string) => void;
  setProposalEditActive: (proposalId: string | null) => void;
  setProposalFeedback: (
    proposalId: string,
    feedback: ProposalFeedback
  ) => void;
  removeProposal: (proposalId: string) => void;
  clearProposalFeedback: (proposalId: string) => void;
}

// ── 默认值 ──────────────────────────────────────────────────

const initialState: HomeState = {
  agentState: "Stopped",
  trayState: "",
  interval: 3,
  ollamaUrl: "",
  modelName: "",
  windowInfo: null,
  lastJudgment: null,
  runtimeSignal: null,
  pendingConfirmation: null,
  currentTask: null,
  relayExecution: null,
  inferenceSource: null,
  runGuide: null,
  memoryDebug: null,
  taskProposals: [],
  updatePendingVersion: null,
  hiddenRuntimeSignalId: null,
  proposalEditActive: null,
  proposalFeedback: null,
};

// ── Store 创建 ──────────────────────────────────────────────

export const useHomeStore = create<HomeState & HomeActions>()((set) => ({
  ...initialState,

  setState: (payload) => set((s) => ({ ...s, ...payload })),

  setAgentState: (agentState) => set({ agentState }),

  setUpdatePendingVersion: (updatePendingVersion) =>
    set({ updatePendingVersion }),

  dismissRuntimeSignal: (signalId) =>
    set({ hiddenRuntimeSignalId: signalId }),

  setProposalEditActive: (proposalId) =>
    set({ proposalEditActive: proposalId }),

  setProposalFeedback: (proposalId, feedback) =>
    set((s) => ({
      proposalFeedback: { ...s.proposalFeedback, [proposalId]: feedback },
    })),

  removeProposal: (proposalId) =>
    set((s) => ({
      taskProposals: s.taskProposals.filter(
        (p) => p.proposal_id !== proposalId
      ),
    })),

  clearProposalFeedback: (proposalId) =>
    set((s) => {
      const next = { ...s.proposalFeedback };
      delete next[proposalId];
      return { proposalFeedback: next };
    }),
}));

// ── 后端状态转换 ────────────────────────────────────────────

/** 将后端 state-update payload 转换为 HomeState 格式 */
export function transformBackendState(
  payload: Record<string, unknown>
): Partial<HomeState> {
  const p = payload as Record<string, unknown>;
  const agentState =
    p.tray_state === "processing"
      ? "Processing"
      : ((p.running_state as string) || "Stopped");
  const memoryDebug = (p.memory_debug as MemoryDebug | null) || null;
  const memoryRetrievalHealth =
    (p.memory_retrieval_health as Record<string, unknown> | null) ||
    (memoryDebug?.memory_retrieval_health as Record<string, unknown> | null) ||
    null;

  return {
    agentState,
    trayState: (p.tray_state as string) || "",
    interval: (p.poll_interval_secs as number) || 3,
    ollamaUrl: (p.ollama_url as string) || "",
    modelName: (p.model_name as string) || "",
    windowInfo: p.current_window
      ? {
          title: ((p.current_window as Record<string, unknown>).title as string) || "-",
          processName: ((p.current_window as Record<string, unknown>).process_name as string) || "-",
          processId: (p.current_window as Record<string, unknown>).process_id as number | undefined,
          monitorIndex: (p.current_window as Record<string, unknown>).monitor_index as number | undefined,
          promptDebug: p.prompt_debug,
        }
      : null,
    lastJudgment: (p.last_judgment as LastJudgment | null) || null,
    runtimeSignal: (p.runtime_signal as RuntimeSignal | null) || null,
    memoryDebug: memoryDebug || memoryRetrievalHealth
      ? { ...(memoryDebug || {}), memory_retrieval_health: memoryRetrievalHealth ?? undefined }
      : null,
    pendingConfirmation:
      (p.pending_confirmation as PendingConfirmation | null) || null,
    currentTask: (p.current_task as CurrentTask | null) || null,
    relayExecution: (p.relay_execution as RelayExecution | null) || null,
    inferenceSource: (p.inference_source as string | null) || null,
    taskProposals: Array.isArray(p.task_proposals)
      ? (p.task_proposals as TaskProposal[])
      : [],
  };
}
