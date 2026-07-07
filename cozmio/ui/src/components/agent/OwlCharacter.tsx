/**
 * OwlCharacter — Low-poly geometric owl SVG
 *
 * Each room has an owl agent. Color reflects agent type,
 * pose varies by room, wings flap when working.
 */

import type { ReactElement } from "react";

interface OwlProps {
  color: string;
  state?: "idle" | "working";
  pose?: "sitting" | "standing" | "leaning";
  size?: number;
}

/** Darken a hex color by a fraction (0-1) */
function darken(hex: string, amt: number): string {
  const n = parseInt(hex.replace("#", ""), 16);
  const r = Math.max(0, ((n >> 16) & 0xff) * (1 - amt)) | 0;
  const g = Math.max(0, ((n >> 8) & 0xff) * (1 - amt)) | 0;
  const b = Math.max(0, (n & 0xff) * (1 - amt)) | 0;
  return `rgb(${r},${g},${b})`;
}

export function OwlCharacter({
  color,
  state = "idle",
  pose = "sitting",
  size = 28,
}: OwlProps): ReactElement {
  const bodyDark = darken(color, 0.18);
  const belly = darken(color, -0.25); // lighter

  // Pose transform
  const poseShift =
    pose === "standing"
      ? "translate(0, -2)"
      : pose === "leaning"
        ? "translate(1, 0) rotate(6, 20, 32)"
        : "";

  const working = state === "working";

  return (
    <svg
      viewBox="0 0 40 50"
      width={size}
      height={size * 1.25}
      style={{ overflow: "visible" }}
    >
      <g transform={poseShift}>
        {/* Body — ellipse with triangle facets */}
        <ellipse cx="20" cy="33" rx="12" ry="15" fill={color} />
        {/* Belly patch */}
        <ellipse cx="20" cy="36" rx="7" ry="9" fill={belly} opacity="0.45" />
        {/* Low-poly facet lines on body */}
        <line x1="14" y1="28" x2="20" y2="38" stroke={bodyDark} strokeWidth="0.5" opacity="0.25" />
        <line x1="26" y1="28" x2="20" y2="38" stroke={bodyDark} strokeWidth="0.5" opacity="0.25" />
        <line x1="14" y1="28" x2="26" y2="28" stroke={bodyDark} strokeWidth="0.5" opacity="0.2" />

        {/* Head */}
        <circle cx="20" cy="15" r="10" fill={color} />
        {/* Head facet */}
        <polygon points="14,11 20,5 26,11" fill={bodyDark} opacity="0.12" />

        {/* Ear tufts — triangles */}
        <polygon points="12,7 16,15 8,15" fill={color} />
        <polygon points="28,7 24,15 32,15" fill={color} />
        <polygon points="12,7 14,12 9,13" fill={bodyDark} opacity="0.15" />
        <polygon points="28,7 26,12 31,13" fill={bodyDark} opacity="0.15" />

        {/* Eyes — large white circles */}
        <circle cx="15.5" cy="14" r="4.2" fill="#fff" />
        <circle cx="24.5" cy="14" r="4.2" fill="#fff" />
        {/* Iris */}
        <circle cx="16" cy="14" r="2.5" fill="#1a1a2e" />
        <circle cx="25" cy="14" r="2.5" fill="#1a1a2e" />
        {/* Eye highlight */}
        <circle cx="17" cy="13" r="0.8" fill="#fff" />
        <circle cx="26" cy="13" r="0.8" fill="#fff" />

        {/* Beak — small triangle */}
        <polygon points="20,18 18,21 22,21" fill="#f59e0b" />

        {/* Wings */}
        <path
          d="M8,28 Q3,35 7,43"
          stroke={bodyDark}
          fill="none"
          strokeWidth="3"
          strokeLinecap="round"
        >
          {working && (
            <animateTransform
              attributeName="transform"
              type="rotate"
              values="-4,8,28; 4,8,28; -4,8,28"
              dur="1.2s"
              repeatCount="indefinite"
            />
          )}
        </path>
        <path
          d="M32,28 Q37,35 33,43"
          stroke={bodyDark}
          fill="none"
          strokeWidth="3"
          strokeLinecap="round"
        >
          {working && (
            <animateTransform
              attributeName="transform"
              type="rotate"
              values="4,32,28; -4,32,28; 4,32,28"
              dur="1.2s"
              repeatCount="indefinite"
            />
          )}
        </path>

        {/* Feet */}
        <line x1="16" y1="47" x2="14" y2="50" stroke={bodyDark} strokeWidth="1.5" strokeLinecap="round" />
        <line x1="24" y1="47" x2="26" y2="50" stroke={bodyDark} strokeWidth="1.5" strokeLinecap="round" />
      </g>
    </svg>
  );
}
