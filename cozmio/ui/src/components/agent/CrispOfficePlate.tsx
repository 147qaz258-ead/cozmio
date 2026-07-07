import type { ReactElement } from "react";
import { OFFICE_SCENE } from "./officeSceneManifest";

const VIEW_W = 1200;
const VIEW_H = 720;

function toPoint(x: number, y: number): [number, number] {
  return [(x / 100) * VIEW_W, (y / 100) * VIEW_H];
}

function RoomCell({
  x,
  y,
  side = "left",
}: {
  x: number;
  y: number;
  side?: "left" | "right";
}): ReactElement {
  const flip = side === "right" ? -1 : 1;
  const rail = side === "right" ? "M 72 -54 C 116 -38 132 2 104 38" : "M -72 -54 C -116 -38 -132 2 -104 38";

  return (
    <g className="plate-room" transform={`translate(${x} ${y})`}>
      <ellipse className="plate-shadow" cx="0" cy="42" rx="132" ry="42" />
      <path className="plate-floor" d="M -118 26 L -62 -56 L 104 -42 L 128 34 L 52 72 L -96 62 Z" />
      <path className="plate-wall" d="M -62 -56 L 104 -42 L 128 34 L 96 16 L 92 -22 L -48 -34 L -92 28 L -118 26 Z" />
      <path className="plate-rail" d={rail} />
      <g transform={`scale(${flip} 1)`}>
        <rect className="plate-room-pad" x="-52" y="-8" width="96" height="46" rx="8" />
        <path className="plate-back-panel" d="M -62 -48 L 62 -38 L 62 -10 L -62 -20 Z" />
        <circle className="plate-plant" cx="78" cy="-16" r="10" />
        <path className="plate-plant-leaf" d="M78 -17 c-17 -13 -18 -29 0 -13 c16 -16 17 0 0 13 c24 -4 24 12 0 0z" />
      </g>
    </g>
  );
}

export function CrispOfficePlate(): ReactElement {
  const rooms = OFFICE_SCENE.workstations.map((station) => {
    const [x, y] = toPoint(station.x, station.y);
    const side = x > VIEW_W / 2 ? "right" : "left";
    return { id: station.id, x, y, side: side as "left" | "right" };
  });
  const [hubX, hubY] = toPoint(OFFICE_SCENE.hub.x, OFFICE_SCENE.hub.y);

  return (
    <svg
      className="office-scene-plate office-scene-vector"
      viewBox={`0 0 ${VIEW_W} ${VIEW_H}`}
      role="img"
      aria-label="Marvis 2.5D dynamic workspace"
    >
      <defs>
        <linearGradient id="plateFloor" x1="0" x2="1" y1="0" y2="1">
          <stop offset="0%" stopColor="#ffffff" />
          <stop offset="100%" stopColor="#e9eef9" />
        </linearGradient>
        <linearGradient id="plateWall" x1="0" x2="1" y1="0" y2="1">
          <stop offset="0%" stopColor="#ffffff" />
          <stop offset="100%" stopColor="#dfe7f5" />
        </linearGradient>
        <linearGradient id="plateBridge" x1="0" x2="1">
          <stop offset="0%" stopColor="#dce8ff" stopOpacity="0.18" />
          <stop offset="50%" stopColor="#90b7ff" stopOpacity="0.72" />
          <stop offset="100%" stopColor="#dce8ff" stopOpacity="0.18" />
        </linearGradient>
      </defs>

      <rect className="plate-backdrop" x="0" y="0" width={VIEW_W} height={VIEW_H} rx="22" />
      <ellipse className="plate-ground" cx={hubX} cy={hubY + 70} rx="420" ry="260" />

      {rooms.map((room) => (
        <g key={`bridge-${room.id}`}>
          <path className="plate-bridge-shadow" d={`M ${hubX} ${hubY + 24} L ${room.x} ${room.y + 26}`} />
          <path className="plate-bridge" d={`M ${hubX} ${hubY + 14} L ${room.x} ${room.y + 16}`} />
        </g>
      ))}

      <g className="plate-hub" transform={`translate(${hubX} ${hubY})`}>
        <ellipse className="plate-hub-shadow" cx="0" cy="54" rx="140" ry="42" />
        <ellipse className="plate-hub-ring ring-outer" cx="0" cy="24" rx="126" ry="62" />
        <ellipse className="plate-hub-ring ring-inner" cx="0" cy="18" rx="86" ry="38" />
        <path className="plate-console" d="M -58 10 C -42 -20 42 -20 58 10 L 50 46 C 22 62 -22 62 -50 46 Z" />
      </g>

      {rooms.map((room) => (
        <RoomCell key={room.id} x={room.x} y={room.y} side={room.side} />
      ))}
    </svg>
  );
}
