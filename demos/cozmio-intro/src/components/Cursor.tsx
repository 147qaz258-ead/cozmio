import React from "react";
import { COLORS } from "../theme";

// A blinking text caret. Caller passes `frame` so timing stays local-aware.
export const Cursor: React.FC<{
  frame: number;
  height?: number;
  color?: string;
  visible?: boolean;
}> = ({ frame, height = 28, color = COLORS.ink, visible = true }) => {
  const phase = ((frame % 30) + 30) % 30;
  const on = phase < 22;
  return (
    <span
      style={{
        display: "inline-block",
        width: 2,
        height,
        background: color,
        verticalAlign: "text-bottom",
        marginLeft: 2,
        opacity: visible && on ? 1 : 0,
      }}
    />
  );
};
