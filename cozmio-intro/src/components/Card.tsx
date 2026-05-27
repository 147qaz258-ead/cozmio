import React from "react";
import { interpolate } from "remotion";
import { CARD_SHADOW, COLORS, EASE } from "../theme";

// Surface with hairline border + unified shadow.
// Animates in with 8px lift + opacity over 16 frames after `appearAt`.
// Caller passes the local frame.
export const Card: React.FC<{
  frame: number;
  appearAt?: number;
  children: React.ReactNode;
  style?: React.CSSProperties;
  width?: number | string;
}> = ({ frame, appearAt = 0, children, style, width }) => {
  const opacity = interpolate(frame, [appearAt, appearAt + 16], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: EASE,
  });
  const lift = interpolate(frame, [appearAt, appearAt + 16], [8, 0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: EASE,
  });
  return (
    <div
      style={{
        opacity,
        transform: `translateY(${lift}px)`,
        background: COLORS.surface,
        border: `1px solid ${COLORS.hairline}`,
        borderRadius: 14,
        boxShadow: CARD_SHADOW,
        width,
        ...style,
      }}
    >
      {children}
    </div>
  );
};
