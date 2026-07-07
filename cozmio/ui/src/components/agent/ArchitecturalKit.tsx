import type { ReactElement } from "react";
import type { RoomType } from "./useSceneStore";

interface Point { x: number; y: number; }

interface BridgeSpec {
  id: RoomType;
  from: Point;
  to: Point;
  color: string;
  active: boolean;
}

interface RoomShellProps {
  tone: string;
  empty: boolean;
}

export function SceneFloor(): ReactElement {
  return (
    <svg className="scene-floor-svg" viewBox="0 0 900 620" aria-hidden="true">
      <defs>
        <linearGradient id="sceneFloorFill" x1="170" y1="72" x2="735" y2="542" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#f3f7ff" />
          <stop offset="0.5" stopColor="#dfe7f4" />
          <stop offset="1" stopColor="#cbd7e9" />
        </linearGradient>
        <radialGradient id="sceneFloorHalo" cx="50%" cy="48%" r="48%">
          <stop offset="0" stopColor="#dfe6ff" stopOpacity="0.95" />
          <stop offset="0.62" stopColor="#eef3ff" stopOpacity="0.54" />
          <stop offset="1" stopColor="#ffffff" stopOpacity="0" />
        </radialGradient>
        <filter id="sceneFloorShadow" x="92" y="20" width="716" height="570" filterUnits="userSpaceOnUse">
          <feDropShadow dx="0" dy="32" stdDeviation="22" floodColor="#2d374c" floodOpacity="0.32" />
        </filter>
      </defs>
      <path
        d="M453 45 C588 45 743 115 783 224 C817 316 747 474 617 539 C502 596 305 576 188 492 C74 409 82 231 190 137 C251 83 342 45 453 45Z"
        fill="url(#sceneFloorFill)"
        filter="url(#sceneFloorShadow)"
      />
      <path
        d="M453 72 C577 72 714 132 749 228 C778 311 715 453 601 508 C494 560 321 544 211 466 C109 393 117 240 212 157 C266 110 350 72 453 72Z"
        fill="none"
        stroke="#c5d3ee"
        strokeWidth="2"
        opacity="0.72"
      />
      <ellipse cx="450" cy="316" rx="318" ry="226" fill="url(#sceneFloorHalo)" opacity="0.28" />
      {Array.from({ length: 10 }).map((_, i) => (
        <path key={`h-${i}`} d={`M176 ${128 + i * 42} C340 ${92 + i * 17} 555 ${100 + i * 15} 735 ${158 + i * 32}`} fill="none" stroke="#d8e0f1" strokeWidth="1" opacity="0.3" />
      ))}
      {Array.from({ length: 9 }).map((_, i) => (
        <path key={`v-${i}`} d={`M${196 + i * 70} 118 C${158 + i * 62} 248 ${190 + i * 56} 386 ${296 + i * 38} 504`} fill="none" stroke="#d8e0f1" strokeWidth="1" opacity="0.22" />
      ))}
    </svg>
  );
}

export function WorkflowBridge({ id, from, to, color, active }: BridgeSpec): ReactElement {
  const mx = (from.x + to.x) / 2;
  const my = (from.y + to.y) / 2;
  const dx = to.x - from.x;
  const dy = to.y - from.y;
  const curve = `M${from.x} ${from.y} Q${mx - dy * 0.08} ${my + dx * 0.08} ${to.x} ${to.y}`;
  return (
    <g className={`workflow-bridge ${active ? "bridge-active" : ""}`} data-room={id}>
      <path d={curve} stroke="#8da7d8" strokeWidth="32" strokeLinecap="round" opacity={active ? "0.22" : "0.16"} />
      <path d={curve} stroke="#dce7ff" strokeWidth="25" strokeLinecap="round" opacity="0.58" />
      <path d={curve} stroke="#ffffff" strokeWidth="15" strokeLinecap="round" opacity="0.44" />
      <path d={curve} stroke={color} strokeWidth="3" strokeDasharray="8 10" strokeLinecap="round" opacity={active ? "0.82" : "0.36"} />
      {active && <circle r="4" fill={color}><animateMotion dur="3.2s" repeatCount="indefinite" path={curve} /></circle>}
    </g>
  );
}

export function CenterPlatform(): ReactElement {
  return (
    <svg className="center-platform-svg" viewBox="0 0 240 164" aria-hidden="true">
      <ellipse cx="120" cy="102" rx="108" ry="48" fill="#a7b1c8" opacity="0.18" />
      <ellipse cx="120" cy="86" rx="98" ry="54" fill="#dfe6f8" opacity="0.9" />
      <ellipse cx="120" cy="70" rx="96" ry="54" fill="#fdfdff" stroke="#c4d0e9" strokeWidth="1.4" />
      <ellipse cx="120" cy="70" rx="73" ry="39" fill="#edf3ff" stroke="#d8e2f7" />
      <ellipse cx="120" cy="70" rx="107" ry="62" fill="none" stroke="#8fa6ff" strokeWidth="2.4" opacity="0.5" />
      <ellipse cx="120" cy="70" rx="92" ry="52" fill="none" stroke="#cfdcff" strokeWidth="8" opacity="0.26" />
      <path d="M64 78 C84 61 156 61 176 78 L176 103 C151 118 89 118 64 103Z" fill="#30384a" opacity="0.94" />
      <path d="M72 80 C94 69 146 69 168 80 L168 96 C143 106 97 106 72 96Z" fill="#1d2432" />
      <path d="M120 103 L120 124" stroke="#6e7b93" strokeWidth="7" strokeLinecap="round" />
      <ellipse cx="120" cy="129" rx="34" ry="8" fill="#6e7b93" opacity="0.55" />
    </svg>
  );
}

export function RoomShell({ tone, empty }: RoomShellProps): ReactElement {
  const opacity = empty ? 1 : 1;
  const floorId = `room-floor-${tone.replace(/[^a-zA-Z0-9_-]/g, "")}`;
  const wallId = `room-wall-${tone.replace(/[^a-zA-Z0-9_-]/g, "")}`;
  const shadowId = `room-shadow-${tone.replace(/[^a-zA-Z0-9_-]/g, "")}`;
  return (
    <svg className="room-shell-svg" viewBox="0 0 220 158" aria-hidden="true" style={{ opacity }}>
      <defs>
        <linearGradient id={floorId} x1="35" y1="34" x2="186" y2="130" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#f5f8ff" />
          <stop offset="0.5" stopColor="#e4ebf6" />
          <stop offset="1" stopColor={tone} />
        </linearGradient>
        <linearGradient id={wallId} x1="74" y1="14" x2="188" y2="92" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#f9fbff" stopOpacity="0.98" />
          <stop offset="1" stopColor="#ccd8ea" stopOpacity="0.94" />
        </linearGradient>
        <filter id={shadowId} x="0" y="0" width="220" height="158" filterUnits="userSpaceOnUse">
          <feDropShadow dx="0" dy="10" stdDeviation="6" floodColor="#2f3b52" floodOpacity="0.28" />
        </filter>
      </defs>
      <ellipse cx="112" cy="130" rx="96" ry="23" fill="#64708d" opacity="0.16" />
      <g filter={`url(#${shadowId})`}>
        <path d="M19 67 C31 34 77 16 122 22 L190 42 C212 49 216 74 198 91 L121 143 C105 154 82 153 66 142 L28 114 C12 102 9 81 19 67Z" fill="#9facbf" opacity="0.42" />
        <path d="M25 61 C40 28 83 13 123 19 L188 38 C206 43 209 65 194 78 L119 128 C105 137 85 137 71 128 L34 102 C20 92 17 73 25 61Z" fill={`url(#${floorId})`} stroke="#9fadbf" strokeWidth="1.8" />
        <path d="M44 58 C58 42 87 35 119 40 L169 54 C181 57 184 72 173 81 L116 118 C104 126 89 126 77 118 L48 97 C35 88 34 71 44 58Z" fill="#dce5f1" opacity="0.86" />
        <path d="M70 23 C98 5 150 15 181 34 L181 72 C144 53 101 46 70 60Z" fill={`url(#${wallId})`} stroke="#aebacf" strokeWidth="1.9" />
        <path d="M181 34 C203 42 212 57 211 76 L181 102 L181 72Z" fill="#c8d4e5" stroke="#aebacf" strokeWidth="1.9" />
        <path d="M32 64 C46 36 85 22 123 27" fill="none" stroke="#ffffff" strokeWidth="4" opacity="0.86" />
        <path d="M187 41 C202 48 209 59 209 73" fill="none" stroke="#ffffff" strokeWidth="3" opacity="0.68" />
      </g>
    </svg>
  );
}

export function LightRing(): ReactElement {
  return <span className="architectural-light-ring" aria-hidden="true" />;
}
