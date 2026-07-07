import type { ReactElement } from "react";
import type { RoomSlot } from "./useSceneStore";
import { findWorkstationAnchor } from "./officeSceneManifest";
import { SpriteWorkstation } from "./SpriteWorkstation";
import "./workstation.css";

interface RoomProps {
  slot: RoomSlot;
  hovered: boolean;
  selected: boolean;
  onHover: (id: string | null) => void;
  onClick: (id: string) => void;
}

const FORM_LABELS: Record<string, string> = {
  browser: "浏览器形态",
  code: "代码形态",
  design: "设计形态",
  file: "文件形态",
  terminal: "终端形态",
  docs: "文档形态",
};

export function Room({ slot, hovered, selected, onHover, onClick }: RoomProps): ReactElement {
  const isEmpty = !slot.agentId;
  const anchor = findWorkstationAnchor(slot.id);
  const classes = [
    "room-box",
    `room-form-${slot.type}`,
    hovered ? "room-hovered" : "",
    selected ? "room-selected" : "",
    isEmpty ? "room-empty" : "",
  ].filter(Boolean).join(" ");
  const visualForm = slot.type;
  const hasAgent = Boolean(slot.agentId);
  const isActive = hasAgent && slot.status !== "idle";
  const formText = hasAgent ? FORM_LABELS[visualForm] : "待机工位";
  const roomZIndex = selected ? 30 : hovered ? 29 : anchor?.zIndex;

  return (
    <div
      className={classes}
      style={anchor ? { left: `${anchor.x}%`, top: `${anchor.y}%`, zIndex: roomZIndex } : undefined}
      onMouseEnter={() => onHover(slot.id)}
      onMouseLeave={() => onHover(null)}
      onClick={() => onClick(slot.id)}
    >
      <div className="room-stage">
        <SpriteWorkstation
          slotId={slot.id}
          form={visualForm}
          hasAgent={hasAgent}
          active={isActive}
          ambient={!hasAgent}
          agentColor={slot.agentColor}
        />
      </div>

      <div className="room-label">
        <span className="status-dot" style={{ background: slot.statusColor }} />
        <span className="room-label-name">{slot.label}</span>
        <span className="room-label-form">{formText}</span>
        {slot.agentName && (
          <span className="room-label-sub">{slot.agentName} · {slot.sublabel}</span>
        )}
      </div>
    </div>
  );
}
