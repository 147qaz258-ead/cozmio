/**
 * useSceneStore — 3D scene state management
 *
 * Maps executor adapters + events to room assignments.
 * Called from AgentPanel after Tauri invoke returns data.
 */
import { create } from "zustand";
import { OFFICE_SCENE } from "./officeSceneManifest";
import {
  activityFromAdapter,
  type AdapterSnapshot,
  type ExecutorEvent,
  type WorkstationForm,
} from "./workstationActivity";

// ── Types ────────────────────────────────────────────────

export type RoomType = WorkstationForm;

export interface RoomSlot {
  id: string;
  type: RoomType;
  agentId: string | null;
  agentName: string;
  agentColor: string;
  status: "idle" | "working" | "running";
  label: string;
  sublabel: string;
  statusColor: string;
  pose: "sitting" | "standing" | "leaning";
}

interface SceneAgent {
  id: string;
  name: string;
  kind: string;
  color: string;
  roomId: string;
}

interface SceneState {
  rooms: RoomSlot[];
  agents: SceneAgent[];
  selectedRoomId: string | null;
  hoveredRoomId: string | null;
  lastSyncedAt: number | null;
  refreshError: string | null;
  selectRoom: (id: string | null) => void;
  hoverRoom: (id: string | null) => void;
  markRefreshFailed: (message: string) => void;
  syncFromAdapters: (
    live: AdapterSnapshot[],
    eventsByAdapter: Record<string, ExecutorEvent[]>
  ) => void;
}

// ── Constants ────────────────────────────────────────────

const AGENT_COLORS: Record<string, string> = {
  "claude-code": "#8b5cf6",
  "codex": "#3b82f6",
  "claude-relay": "#10b981",
  "observer": "#f59e0b",
  "model": "#f43f5e",
  "browser": "#0ea5e9",
};

const ROOM_POSES: Record<RoomType, "sitting" | "standing" | "leaning"> = {
  browser: "sitting",
  code: "sitting",
  design: "leaning",
  file: "standing",
  terminal: "sitting",
  docs: "leaning",
};

// ── Store ────────────────────────────────────────────────

function makeEmptyRoom(anchor: (typeof OFFICE_SCENE.workstations)[number]): RoomSlot {
  return {
    id: anchor.id,
    type: "docs",
    agentId: null,
    agentName: "",
    agentColor: "#9ca3af",
    status: "idle",
    label: anchor.label,
    sublabel: "空闲",
    statusColor: "#d1d5db",
    pose: ROOM_POSES.docs,
  };
}

function makeRooms(): RoomSlot[] {
  return OFFICE_SCENE.workstations.map((anchor) => makeEmptyRoom(anchor));
}

export const useSceneStore = create<SceneState>()((set) => ({
  rooms: makeRooms(),
  agents: [],
  selectedRoomId: null,
  hoveredRoomId: null,
  lastSyncedAt: null,
  refreshError: null,

  selectRoom: (id) => set({ selectedRoomId: id }),
  hoverRoom: (id) => set({ hoveredRoomId: id }),
  markRefreshFailed: (message) => set({ refreshError: message }),

  syncFromAdapters: (live, eventsByAdapter) => {
    const rooms: RoomSlot[] = makeRooms();
    const agents: SceneAgent[] = [];

    live.slice(0, rooms.length).forEach((entity, roomIdx) => {
      const room = rooms[roomIdx];

      const events = eventsByAdapter[entity.id] || [];
      const activity = activityFromAdapter(entity, events);
      const color = AGENT_COLORS[entity.kind] || "#6b7280";

      rooms[roomIdx] = {
        ...room,
        type: activity.form,
        agentId: entity.id,
        agentName: entity.name,
        agentColor: color,
        status: activity.status,
        label: room.label,
        sublabel: activity.sublabel,
        statusColor: activity.statusColor,
        pose: ROOM_POSES[activity.form],
      };

      agents.push({
        id: entity.id,
        name: entity.name,
        kind: entity.kind,
        color,
        roomId: room.id,
      });
    });

    set({ rooms, agents, lastSyncedAt: Date.now(), refreshError: null });
  },
}));

export { AGENT_COLORS };
