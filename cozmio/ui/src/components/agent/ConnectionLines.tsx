/**
 * ConnectionLines - dashed workflow channels from rooms to Marvis center
 *
 * Each line has a traveling dot animation (SMIL animateMotion)
 * and an arrowhead at the Marvis end.
 */

import type { ReactElement } from "react";
import type { RoomType } from "./useSceneStore";

interface ConnectionLinesProps {
  occupiedRooms: RoomType[];
}

/** Room center positions in the 760x540 scene coordinate space. */
const ROOM_POS: Record<RoomType, { x: number; y: number }> = {
  browser:  { x: 187, y: 94  },
  code:     { x: 571, y: 94  },
  design:   { x: 127, y: 286 },
  file:     { x: 633, y: 286 },
  terminal: { x: 227, y: 442 },
  docs:     { x: 531, y: 442 },
};

const MARVIS = { x: 380, y: 270 };

const LINE_COLORS: Record<RoomType, string> = {
  browser:  "#0ea5e9",
  code:     "#8b5cf6",
  design:   "#ec4899",
  file:     "#f59e0b",
  terminal: "#10b981",
  docs:     "#f43f5e",
};

export function ConnectionLines({ occupiedRooms }: ConnectionLinesProps): ReactElement {
  return (
    <svg
      className="connection-lines"
      viewBox="0 0 760 540"
      fill="none"
    >
      {(Object.keys(ROOM_POS) as RoomType[]).map((type) => {
        const from = ROOM_POS[type];
        const to = MARVIS;
        const color = LINE_COLORS[type];
        const occupied = occupiedRooms.includes(type);
        const opacity = occupied ? 0.35 : 0.12;

        // Arrowhead near Marvis end
        const dx = to.x - from.x;
        const dy = to.y - from.y;
        const len = Math.sqrt(dx * dx + dy * dy);
        const ux = dx / len;
        const uy = dy / len;
        const ax = to.x - ux * 14;
        const ay = to.y - uy * 14;
        const px = -uy * 4;
        const py = ux * 4;

        return (
          <g key={type}>
            {/* Dashed line */}
            <line
              x1={from.x} y1={from.y}
              x2={to.x} y2={to.y}
              stroke={color}
              strokeWidth="1.5"
              strokeDasharray="6 4"
              strokeOpacity={opacity}
            />
            {/* Arrowhead */}
            <polygon
              points={`${ax + px},${ay + py} ${ax - px},${ay - py} ${to.x},${to.y}`}
              fill={color}
              opacity={opacity}
            />
            {/* Traveling dot (only when room is occupied) */}
            {occupied && (
              <circle r="3" fill={color} opacity="0.7">
                <animateMotion
                  path={`M${from.x},${from.y} L${to.x},${to.y}`}
                  dur="3s"
                  repeatCount="indefinite"
                />
              </circle>
            )}
          </g>
        );
      })}
    </svg>
  );
}
