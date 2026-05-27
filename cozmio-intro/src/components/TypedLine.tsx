import React from "react";
import { useVideoConfig } from "remotion";
import { Cursor } from "./Cursor";
import { COLORS } from "../theme";

// String-slicing typewriter (per skill rule: never per-character opacity).
// `frame` is the caller's local frame; `startFrame` is local-frame relative.
export const TypedLine: React.FC<{
  frame: number;
  text: string;
  startFrame?: number;
  cps?: number;
  showCursorAfter?: boolean;
  cursorHeight?: number;
  color?: string;
  style?: React.CSSProperties;
}> = ({
  frame,
  text,
  startFrame = 0,
  cps = 28,
  showCursorAfter = true,
  cursorHeight,
  color = COLORS.ink,
  style,
}) => {
  const { fps } = useVideoConfig();
  const local = Math.max(0, frame - startFrame);
  const charsPerFrame = cps / fps;
  const visibleChars = Math.min(
    text.length,
    Math.floor(local * charsPerFrame),
  );
  const sliced = text.slice(0, visibleChars);
  const finished = visibleChars >= text.length;
  const showCursor = !finished || showCursorAfter;

  return (
    <span style={{ color, ...style }}>
      {sliced}
      <Cursor
        frame={frame}
        height={cursorHeight}
        color={color}
        visible={showCursor}
      />
    </span>
  );
};
