import assetManifest from "../../assets/living-workspace/generated-assets-v2/manifest.json";
import sceneLayout from "../../assets/living-workspace/generated-assets-v2/scene/scene.layout.json";
import floorBaseUrl from "../../assets/living-workspace/generated-assets-v2/scene/floor-base.png";
import pathRailsUrl from "../../assets/living-workspace/generated-assets-v2/scene/path-rails.png";
import marvisSpriteUrl from "../../assets/living-workspace/generated-assets-v2/agents/marvis.sprite.png";
import marvisAnim from "../../assets/living-workspace/generated-assets-v2/agents/marvis.anim.json";
import workerSpriteUrl from "../../assets/living-workspace/generated-assets-v2/agents/worker.sprite.png";
import workerAnim from "../../assets/living-workspace/generated-assets-v2/agents/worker.anim.json";
import anchorPulseSpriteUrl from "../../assets/living-workspace/generated-assets-v2/fx/anchor-pulse.sprite.png";
import anchorPulseAnim from "../../assets/living-workspace/generated-assets-v2/fx/anchor-pulse.anim.json";
import completedGlowSpriteUrl from "../../assets/living-workspace/generated-assets-v2/fx/completed-glow.sprite.png";
import completedGlowAnim from "../../assets/living-workspace/generated-assets-v2/fx/completed-glow.anim.json";
import handoffTokenSpriteUrl from "../../assets/living-workspace/generated-assets-v2/fx/handoff-token.sprite.png";
import handoffTokenAnim from "../../assets/living-workspace/generated-assets-v2/fx/handoff-token.anim.json";
import pathTokenSpriteUrl from "../../assets/living-workspace/generated-assets-v2/fx/path-token.sprite.png";
import pathTokenAnim from "../../assets/living-workspace/generated-assets-v2/fx/path-token.anim.json";
import screenScanlineSpriteUrl from "../../assets/living-workspace/generated-assets-v2/fx/screen-scanline.sprite.png";
import screenScanlineAnim from "../../assets/living-workspace/generated-assets-v2/fx/screen-scanline.anim.json";
import statusRingSpriteUrl from "../../assets/living-workspace/generated-assets-v2/fx/status-ring.sprite.png";
import statusRingAnim from "../../assets/living-workspace/generated-assets-v2/fx/status-ring.anim.json";
import warningErrorPulseSpriteUrl from "../../assets/living-workspace/generated-assets-v2/fx/warning-error-pulse.sprite.png";
import warningErrorPulseAnim from "../../assets/living-workspace/generated-assets-v2/fx/warning-error-pulse.anim.json";
import slotAShellUrl from "../../assets/living-workspace/generated-assets-v2/workstations/slots/slot-a.shell.png";
import slotBShellUrl from "../../assets/living-workspace/generated-assets-v2/workstations/slots/slot-b.shell.png";
import slotCShellUrl from "../../assets/living-workspace/generated-assets-v2/workstations/slots/slot-c.shell.png";
import slotDShellUrl from "../../assets/living-workspace/generated-assets-v2/workstations/slots/slot-d.shell.png";
import slotEShellUrl from "../../assets/living-workspace/generated-assets-v2/workstations/slots/slot-e.shell.png";
import slotFShellUrl from "../../assets/living-workspace/generated-assets-v2/workstations/slots/slot-f.shell.png";
import browserLayerUrl from "../../assets/living-workspace/generated-assets-v2/workstations/forms/browser.layers.png";
import browserAnim from "../../assets/living-workspace/generated-assets-v2/workstations/forms/browser.anim.json";
import codeLayerUrl from "../../assets/living-workspace/generated-assets-v2/workstations/forms/code.layers.png";
import codeAnim from "../../assets/living-workspace/generated-assets-v2/workstations/forms/code.anim.json";
import designLayerUrl from "../../assets/living-workspace/generated-assets-v2/workstations/forms/design.layers.png";
import designAnim from "../../assets/living-workspace/generated-assets-v2/workstations/forms/design.anim.json";
import docsLayerUrl from "../../assets/living-workspace/generated-assets-v2/workstations/forms/docs.layers.png";
import docsAnim from "../../assets/living-workspace/generated-assets-v2/workstations/forms/docs.anim.json";
import fileLayerUrl from "../../assets/living-workspace/generated-assets-v2/workstations/forms/file.layers.png";
import fileAnim from "../../assets/living-workspace/generated-assets-v2/workstations/forms/file.anim.json";
import terminalLayerUrl from "../../assets/living-workspace/generated-assets-v2/workstations/forms/terminal.layers.png";
import terminalAnim from "../../assets/living-workspace/generated-assets-v2/workstations/forms/terminal.anim.json";
import type { WorkstationForm } from "./workstationActivity";

export type WorkstationSlotId = "slot-a" | "slot-b" | "slot-c" | "slot-d" | "slot-e" | "slot-f";

interface SpriteState {
  row: number;
  frames: number[];
  durationMs: number;
  loop: boolean;
}

interface SpriteAnim {
  grid: {
    columns: number;
    rows: number;
  };
  states: Record<string, SpriteState>;
}

export const LIVING_WORKSPACE_MANIFEST = assetManifest;
export const SCENE_LAYOUT = sceneLayout;

export const SCENE_IMAGES = {
  floorBase: floorBaseUrl,
  pathRails: pathRailsUrl,
} as const;

export const SLOT_SHELL_IMAGES: Record<WorkstationSlotId, string> = {
  "slot-a": slotAShellUrl,
  "slot-b": slotBShellUrl,
  "slot-c": slotCShellUrl,
  "slot-d": slotDShellUrl,
  "slot-e": slotEShellUrl,
  "slot-f": slotFShellUrl,
};

export const FORM_LAYER_ASSETS: Record<WorkstationForm, { image: string; anim: unknown }> = {
  browser: { image: browserLayerUrl, anim: browserAnim },
  code: { image: codeLayerUrl, anim: codeAnim },
  design: { image: designLayerUrl, anim: designAnim },
  docs: { image: docsLayerUrl, anim: docsAnim },
  file: { image: fileLayerUrl, anim: fileAnim },
  terminal: { image: terminalLayerUrl, anim: terminalAnim },
};

export const AGENT_ASSETS = {
  marvis: { sprite: marvisSpriteUrl, anim: marvisAnim as SpriteAnim },
  worker: { sprite: workerSpriteUrl, anim: workerAnim as SpriteAnim },
} as const;

export const FX_ASSETS = {
  anchorPulse: { sprite: anchorPulseSpriteUrl, anim: anchorPulseAnim },
  completedGlow: { sprite: completedGlowSpriteUrl, anim: completedGlowAnim },
  handoffToken: { sprite: handoffTokenSpriteUrl, anim: handoffTokenAnim },
  pathToken: { sprite: pathTokenSpriteUrl, anim: pathTokenAnim },
  screenScanline: { sprite: screenScanlineSpriteUrl, anim: screenScanlineAnim },
  statusRing: { sprite: statusRingSpriteUrl, anim: statusRingAnim },
  warningErrorPulse: { sprite: warningErrorPulseSpriteUrl, anim: warningErrorPulseAnim },
} as const;

export function spriteRowPercent(row: number, rows: number): string {
  return `${(row / Math.max(1, rows - 1)) * 100}%`;
}

export function getSpriteState(
  anim: SpriteAnim,
  stateName: string,
  fallbackName: string
): SpriteState {
  return anim.states[stateName] ?? anim.states[fallbackName];
}

export function spriteStateDurationMs(state: SpriteState): number {
  return Math.max(1, state.frames.length) * state.durationMs;
}
