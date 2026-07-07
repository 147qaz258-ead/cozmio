/**
 * MarvisHub — Central Marvis node with blue glow ring
 *
 * Sits at the scene center. Dark owl + circular desk +
 * pulsing blue radial glow + status label.
 */

import type { ReactElement } from "react";
import type { CSSProperties } from "react";
import { OFFICE_SCENE } from "./officeSceneManifest";
import { useSceneStore } from "./useSceneStore";
import {
  AGENT_ASSETS,
  getSpriteState,
  spriteRowPercent,
  spriteStateDurationMs,
} from "./livingWorkspaceAssets";

export function MarvisHub(): ReactElement {
  const agentCount = useSceneStore((s) => s.agents.length);
  const isLoafing = agentCount === 0;
  const marvisAnim = AGENT_ASSETS.marvis.anim;
  const marvisState = getSpriteState(marvisAnim, isLoafing ? "loafing" : "orchestrating", "idle");
  const spriteStyle = {
    "--marvis-atlas": `url(${AGENT_ASSETS.marvis.sprite})`,
    "--marvis-y": spriteRowPercent(marvisState.row, marvisAnim.grid.rows),
    "--marvis-duration": `${spriteStateDurationMs(marvisState)}ms`,
  } as CSSProperties;

  return (
    <div
      className={isLoafing ? "marvis-hub marvis-hub-loafing" : "marvis-hub"}
      style={{ left: `${OFFICE_SCENE.hub.x}%`, top: `${OFFICE_SCENE.hub.y}%` }}
    >
      <div className="marvis-loafing-sprite" style={spriteStyle} aria-hidden="true" />

      <div className="marvis-label">
        <span className="marvis-name">Marvis</span>
        <span className="marvis-status">
          <span className="status-dot" /> {isLoafing ? "摸鱼中..." : "调度中..."}
        </span>
      </div>
    </div>
  );
}
