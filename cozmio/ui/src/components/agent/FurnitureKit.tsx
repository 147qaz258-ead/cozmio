import type { ReactElement } from "react";
import type { RoomType } from "./useSceneStore";

interface FurnitureProps {
  kind: RoomType;
  color: string;
  active: boolean;
}

export function RoomFurniture({ kind, color, active }: FurnitureProps): ReactElement {
  return (
    <svg className="room-furniture-svg" viewBox="0 0 220 158" aria-hidden="true">
      <defs>
        <linearGradient id={`desk-${kind}`} x1="60" y1="84" x2="158" y2="116" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#ffffff" />
          <stop offset="1" stopColor="#dde5f6" />
        </linearGradient>
        <filter id={`furniture-shadow-${kind}`} x="20" y="48" width="180" height="100" filterUnits="userSpaceOnUse">
          <feDropShadow dx="0" dy="6" stdDeviation="4" floodColor="#536079" floodOpacity="0.16" />
        </filter>
      </defs>
      <g filter={`url(#furniture-shadow-${kind})`}>
        <path d="M53 103 C73 89 121 83 160 93 L177 99 C184 102 183 109 175 113 L116 137 C104 141 85 140 74 134 L47 118 C40 114 43 108 53 103Z" fill={`url(#desk-${kind})`} stroke="#b9c5dc" />
        <path d="M78 116 L78 138 M151 107 L151 129" stroke="#aebbd3" strokeWidth="3" strokeLinecap="round" />
      </g>
      <Monitor color={color} active={active} />
      {kind === "file" ? <Cabinet color={color} /> : <Chair />}
      {kind === "code" || kind === "docs" ? <Lamp color={color} /> : <Plant color={color} />}
      {kind === "terminal" && <ConsoleGlow />}
      {kind === "design" && <Palette color={color} />}
    </svg>
  );
}

function Monitor({ color, active }: { color: string; active: boolean }): ReactElement {
  return (
    <g>
      <path d="M72 55 C92 44 135 47 163 59 L163 96 C135 85 94 83 72 94Z" fill="#253141" stroke="#111827" strokeWidth="1.5" />
      <path d="M80 59 C99 52 134 53 156 62 L156 88 C132 80 101 78 80 87Z" fill="#f8fbff" opacity={active ? "1" : "0.62"} />
      <path d="M116 94 L116 110" stroke="#6f7c93" strokeWidth="4" strokeLinecap="round" />
      <path d="M98 113 C111 108 130 108 143 113" stroke="#8f9db5" strokeWidth="5" strokeLinecap="round" />
      <circle cx="156" cy="61" r="2.7" fill={color} opacity={active ? "0.95" : "0.42"} />
    </g>
  );
}

function Chair(): ReactElement {
  return (
    <g opacity="0.9">
      <path d="M58 113 C66 108 80 110 85 117 L77 126 C70 122 61 121 54 124Z" fill="#cfd8ec" stroke="#b6c1d8" />
      <path d="M62 105 C70 101 82 103 87 110" fill="none" stroke="#aebad2" strokeWidth="4" strokeLinecap="round" />
    </g>
  );
}

function Plant({ color }: { color: string }): ReactElement {
  return (
    <g>
      <path d="M174 113 L187 110 L184 129 L172 132Z" fill="#d9c2a3" stroke="#c1a17d" />
      <path d="M181 110 C174 98 164 98 160 106 C169 106 175 109 181 116Z" fill="#47c18c" />
      <path d="M181 110 C183 96 194 93 199 102 C191 104 186 109 181 118Z" fill="#35a874" />
      <path d="M181 111 C174 104 172 94 179 88 C184 96 184 104 181 114Z" fill={color} opacity="0.75" />
    </g>
  );
}

function Lamp({ color }: { color: string }): ReactElement {
  return (
    <g>
      <path d="M173 55 L173 92" stroke="#b8c2d8" strokeWidth="2" />
      <path d="M160 96 C164 84 183 84 188 96Z" fill={color} opacity="0.72" />
      <ellipse cx="174" cy="98" rx="19" ry="7" fill={color} opacity="0.14" />
    </g>
  );
}

function Cabinet({ color }: { color: string }): ReactElement {
  return (
    <g>
      <path d="M158 83 L196 91 L196 126 L158 118Z" fill="#fff8df" stroke="#d6b56b" />
      {[0, 1, 2].map((i) => (
        <path key={i} d={`M163 ${91 + i * 10} L190 ${96 + i * 5}`} stroke={i === 1 ? color : "#d6b56b"} strokeWidth="3" strokeLinecap="round" />
      ))}
    </g>
  );
}

function Palette({ color }: { color: string }): ReactElement {
  return (
    <g>
      {[0, 1, 2].map((i) => <circle key={i} cx={154 + i * 9} cy={118 - i * 2} r="3.5" fill={i === 0 ? color : i === 1 ? "#35c69c" : "#f2a541"} />)}
    </g>
  );
}

function ConsoleGlow(): ReactElement {
  return <path d="M88 82 C105 76 130 78 145 86" stroke="#35c69c" strokeWidth="2" strokeDasharray="4 5" opacity="0.72" />;
}
