import attentionUrl from "@/assets/pet/cozmio_pixel_bot/attention.png";
import errorUrl from "@/assets/pet/cozmio_pixel_bot/error.png";
import idleUrl from "@/assets/pet/cozmio_pixel_bot/idle.png";
import offlineUrl from "@/assets/pet/cozmio_pixel_bot/offline.png";
import runningUrl from "@/assets/pet/cozmio_pixel_bot/running.png";

export const PET_VISUAL_STATES = [
  "idle",
  "running",
  "attention",
  "error",
  "offline",
] as const;

export type PetVisualState = (typeof PET_VISUAL_STATES)[number];

export interface DesktopPetStateSnapshot {
  state: PetVisualState | string;
  label: string;
  detail?: string | null;
  bubble?: string | null;
  updated_at_ms?: number;
  config?: DesktopPetRuntimeConfig | null;
}

export interface DesktopPetRuntimeConfig {
  opacity: number;
  bubble_enabled: boolean;
  bubble_duration_ms: number;
  dock_enabled: boolean;
  dock_threshold_px: number;
}

export interface RuntimeStateUpdate {
  running_state?: string;
  tray_state?: string;
  pending_confirmation?: {
    task_text?: string;
  } | null;
  relay_execution?: {
    relay_status?: string;
    error_message?: string | null;
    result_summary?: string | null;
  } | null;
}

export interface PetAssetFrame {
  state: PetVisualState;
  src: string;
  label: string;
  accent: string;
  durationMs: number;
}

export interface PetAssetPack {
  id: string;
  name: string;
  canvas: {
    width: number;
    height: number;
  };
  hitArea: {
    x: number;
    y: number;
    width: number;
    height: number;
  };
  bubbleAnchor: {
    x: number;
    y: number;
  };
  states: Record<PetVisualState, PetAssetFrame>;
}

const states = {
  idle: {
    state: "idle",
    src: idleUrl,
    label: "待机",
    accent: "#5eead4",
    durationMs: 900,
  },
  running: {
    state: "running",
    src: runningUrl,
    label: "运行中",
    accent: "#60a5fa",
    durationMs: 120,
  },
  attention: {
    state: "attention",
    src: attentionUrl,
    label: "需要确认",
    accent: "#facc15",
    durationMs: 600,
  },
  error: {
    state: "error",
    src: errorUrl,
    label: "异常",
    accent: "#fb7185",
    durationMs: 500,
  },
  offline: {
    state: "offline",
    src: offlineUrl,
    label: "离线",
    accent: "#94a3b8",
    durationMs: 1000,
  },
} satisfies Record<PetVisualState, PetAssetFrame>;

export const cozmioPixelBotAssets: PetAssetPack = {
  id: "cozmio_pixel_bot",
  name: "Cozmio Pixel Bot",
  canvas: {
    width: 96,
    height: 96,
  },
  hitArea: {
    x: 20,
    y: 16,
    width: 56,
    height: 72,
  },
  bubbleAnchor: {
    x: 68,
    y: 18,
  },
  states,
};

export const offlinePetSnapshot: DesktopPetStateSnapshot = {
  state: "offline",
  label: "离线",
  detail: "desktop runtime unavailable",
  bubble: "桌面运行时未连接",
  config: {
    opacity: 0.9,
    bubble_enabled: true,
    bubble_duration_ms: 2600,
    dock_enabled: true,
    dock_threshold_px: 24,
  },
};

export function normalizePetState(value: unknown): PetVisualState {
  if (
    typeof value === "string" &&
    Object.prototype.hasOwnProperty.call(cozmioPixelBotAssets.states, value)
  ) {
    return value as PetVisualState;
  }

  return "idle";
}

export function getPetAssetFrame(state: PetVisualState): PetAssetFrame {
  return cozmioPixelBotAssets.states[state] ?? cozmioPixelBotAssets.states.idle;
}

export function normalizePetSnapshot(
  snapshot: DesktopPetStateSnapshot,
): DesktopPetStateSnapshot {
  return {
    ...snapshot,
    state: normalizePetState(snapshot.state),
  };
}

export function snapshotFromStateUpdate(
  payload: RuntimeStateUpdate,
): DesktopPetStateSnapshot {
  const relay = payload.relay_execution;
  const relayStatus = relay?.relay_status ?? "";

  if (relayStatus === "failed" || relayStatus === "error") {
    return {
      state: "error",
      label: "异常",
      detail: relay?.error_message ?? `relay: ${relayStatus}`,
      bubble: "运行遇到错误",
      updated_at_ms: Date.now(),
    };
  }

  if (relayStatus === "completed" || relayStatus === "done") {
    return {
      state: "idle",
      label: "已完成",
      detail: relay?.result_summary ?? `relay: ${relayStatus}`,
      bubble: "任务完成",
      updated_at_ms: Date.now(),
    };
  }

  if (["running", "waiting", "dispatching"].includes(relayStatus)) {
    return {
      state: "running",
      label: "运行中",
      detail: `relay: ${relayStatus}`,
      bubble: "Cozmio 正在工作",
      updated_at_ms: Date.now(),
    };
  }

  if (payload.pending_confirmation) {
    return {
      state: "attention",
      label: "需要确认",
      detail: payload.pending_confirmation.task_text ?? "pending confirmation",
      bubble: "需要你确认",
      updated_at_ms: Date.now(),
    };
  }

  if (payload.tray_state === "processing") {
    return {
      state: "running",
      label: "分析中",
      detail: "tray: processing",
      bubble: "正在观察当前窗口",
      updated_at_ms: Date.now(),
    };
  }

  if (payload.running_state === "Running") {
    return {
      state: "running",
      label: "监控中",
      detail: "runtime: Running",
      bubble: "Cozmio 正在观察",
      updated_at_ms: Date.now(),
    };
  }

  return {
    state: "idle",
    label: "待机",
    detail: `runtime: ${payload.running_state ?? "Stopped"}`,
    bubble: null,
    updated_at_ms: Date.now(),
  };
}
