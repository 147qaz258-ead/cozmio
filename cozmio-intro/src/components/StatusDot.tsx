import React from "react";
import { interpolate } from "remotion";
import { COLORS } from "../theme";

// Quiet pulsing dot. Reads as "the agent is alive". Caller passes frame.
export const StatusDot: React.FC<{
  frame: number;
  size?: number;
  color?: string;
  label?: string;
}> = ({ frame, size = 8, color = COLORS.accent, label }) => {
  const t = (((frame % 60) + 60) % 60) / 60;
  const ringOpacity = interpolate(t, [0, 1], [0.5, 0]);
  const ringScale = interpolate(t, [0, 1], [1, 2.4]);

  return (
    <span
      style={{
        display: "inline-flex",
        alignItems: "center",
        gap: 10,
      }}
    >
      <span style={{ position: "relative", width: size, height: size }}>
        <span
          style={{
            position: "absolute",
            inset: 0,
            borderRadius: "50%",
            background: color,
            opacity: ringOpacity,
            transform: `scale(${ringScale})`,
          }}
        />
        <span
          style={{
            position: "absolute",
            inset: 0,
            borderRadius: "50%",
            background: color,
          }}
        />
      </span>
      {label ? (
        <span
          style={{
            fontSize: 14,
            letterSpacing: 1.2,
            textTransform: "uppercase",
            color: COLORS.inkSoft,
            fontWeight: 500,
          }}
        >
          {label}
        </span>
      ) : null}
    </span>
  );
};
