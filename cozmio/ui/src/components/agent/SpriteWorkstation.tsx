import type { CSSProperties, ReactElement } from "react";
import {
  AGENT_ASSETS,
  FORM_LAYER_ASSETS,
  FX_ASSETS,
  SLOT_SHELL_IMAGES,
  getSpriteState,
  spriteRowPercent,
  spriteStateDurationMs,
} from "./livingWorkspaceAssets";
import type { WorkstationForm } from "./workstationActivity";
import "./sprite-workstation.css";

interface SpriteWorkstationProps {
  slotId: string;
  form: WorkstationForm;
  hasAgent: boolean;
  active: boolean;
  ambient?: boolean;
  agentColor: string;
}

export function SpriteWorkstation({
  slotId,
  form,
  hasAgent,
  active,
  ambient = false,
  agentColor,
}: SpriteWorkstationProps): ReactElement {
  const workerAnim = AGENT_ASSETS.worker.anim;
  const workerState = getSpriteState(workerAnim, active ? "working" : "idle", "idle");
  const shellImage = SLOT_SHELL_IMAGES[slotId as keyof typeof SLOT_SHELL_IMAGES] ?? SLOT_SHELL_IMAGES["slot-a"];
  const formLayer = FORM_LAYER_ASSETS[form];

  const style = {
    "--agent-atlas": `url(${AGENT_ASSETS.worker.sprite})`,
    "--agent-color": agentColor,
    "--agent-y": spriteRowPercent(workerState.row, workerAnim.grid.rows),
    "--agent-duration": `${spriteStateDurationMs(workerState)}ms`,
    "--fx-anchor-pulse": `url(${FX_ASSETS.anchorPulse.sprite})`,
    "--fx-completed-glow": `url(${FX_ASSETS.completedGlow.sprite})`,
    "--fx-handoff-token": `url(${FX_ASSETS.handoffToken.sprite})`,
    "--fx-path-token": `url(${FX_ASSETS.pathToken.sprite})`,
    "--fx-screen-scanline": `url(${FX_ASSETS.screenScanline.sprite})`,
    "--fx-status-ring": `url(${FX_ASSETS.statusRing.sprite})`,
    "--fx-warning-error": `url(${FX_ASSETS.warningErrorPulse.sprite})`,
  } as CSSProperties;

  const classes = [
    "sprite-workstation",
    `sprite-workstation-${form}`,
    ambient ? "sprite-workstation-ambient" : "",
  ].filter(Boolean).join(" ");

  return (
    <div className={classes} style={style}>
      <img className="sprite-slot-shell" src={shellImage} alt="" aria-hidden="true" />
      {hasAgent && <img className="sprite-form-layer" src={formLayer.image} alt="" aria-hidden="true" />}
      {ambient && <div className="sprite-fx-ambient" aria-hidden="true" />}
      {active && <div className="sprite-fx-ring" aria-hidden="true" />}
      {active && <div className="sprite-fx-scanline" aria-hidden="true" />}
      {active && <div className="sprite-fx-token" aria-hidden="true" />}
      {hasAgent && (
        <div
          className={active ? "sprite-agent sprite-agent-active" : "sprite-agent"}
          aria-hidden="true"
        />
      )}
    </div>
  );
}
