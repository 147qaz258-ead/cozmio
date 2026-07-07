import type { WorkstationForm } from "./workstationActivity";
import { SCENE_LAYOUT } from "./livingWorkspaceAssets";

export interface SceneAnchor {
  id: string;
  label: string;
  x: number;
  y: number;
}

export interface WorkstationAnchor extends SceneAnchor {
  zIndex: number;
}

export const OFFICE_SCENE = {
  sourceAsset: "generated-assets-v2 layered runtime asset pack",
  width: SCENE_LAYOUT.canvas.width,
  height: SCENE_LAYOUT.canvas.height,
  hub: {
    id: SCENE_LAYOUT.hub.id,
    label: SCENE_LAYOUT.hub.label,
    x: SCENE_LAYOUT.hub.x,
    y: SCENE_LAYOUT.hub.y,
  },
  workstations: SCENE_LAYOUT.workstations.map((station) => ({
    id: station.id,
    label: station.label,
    x: station.x,
    y: station.y,
    zIndex: station.zIndex,
  })) satisfies WorkstationAnchor[],
  forms: SCENE_LAYOUT.forms as WorkstationForm[],
  taskFlow: SCENE_LAYOUT.taskFlow satisfies SceneAnchor[],
} as const;

export function findWorkstationAnchor(id: string): WorkstationAnchor | undefined {
  return OFFICE_SCENE.workstations.find((station) => station.id === id);
}
