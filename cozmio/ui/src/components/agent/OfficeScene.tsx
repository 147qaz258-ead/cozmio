/**
 * OfficeScene — Living Workspace scene orchestrator
 *
 * Assembles: floor-base + path-rails + MarvisHub + dynamic Rooms.
 * Reads state from useSceneStore; parent calls syncFromAdapters.
 */

import { useCallback } from "react";
import type { ReactElement } from "react";
import { useSceneStore } from "./useSceneStore";
import { Room } from "./Room";
import { MarvisHub } from "./MarvisHub";
import { SCENE_IMAGES } from "./livingWorkspaceAssets";
import "./office-scene.css";

export function OfficeScene(): ReactElement {
  const rooms = useSceneStore((s) => s.rooms);
  const hoveredRoomId = useSceneStore((s) => s.hoveredRoomId);
  const selectedRoomId = useSceneStore((s) => s.selectedRoomId);
  const hoverRoom = useSceneStore((s) => s.hoverRoom);
  const selectRoom = useSceneStore((s) => s.selectRoom);
  const refreshError = useSceneStore((s) => s.refreshError);
  const lastSyncedAt = useSceneStore((s) => s.lastSyncedAt);

  const hasHover = hoveredRoomId !== null;
  const hasSelected = selectedRoomId !== null;

  const innerClasses = [
    "office-scene-inner",
    hasHover ? "has-hover" : "",
    hasSelected ? "has-selected" : "",
  ].filter(Boolean).join(" ");

  const handleClickBg = useCallback(() => {
    selectRoom(null);
  }, [selectRoom]);

  return (
    <div className="office-scene-wrapper" onClick={handleClickBg}>
      <div className="office-scene">
        <div className={innerClasses}>
          <img className="scene-pixel-floor" src={SCENE_IMAGES.floorBase} alt="" aria-hidden="true" />
          <img className="scene-pixel-paths" src={SCENE_IMAGES.pathRails} alt="" aria-hidden="true" />

          <MarvisHub />

          {rooms.map((slot) => (
            <Room
              key={slot.id}
              slot={slot}
              hovered={hoveredRoomId === slot.id}
              selected={selectedRoomId === slot.id}
              onHover={hoverRoom}
              onClick={(id) => {
                selectRoom(id);
              }}
            />
          ))}

          {refreshError && (
            <div className="scene-refresh-warning">
              <span>状态更新失败</span>
              {lastSyncedAt && <small>{Math.max(1, Math.round((Date.now() - lastSyncedAt) / 1000))}s 前快照</small>}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
