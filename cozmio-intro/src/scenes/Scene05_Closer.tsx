import React from "react";
import { AbsoluteFill, interpolate, useVideoConfig } from "remotion";
import { COLORS, EASE, FONT_FAMILY, TYPE } from "../theme";
import { StatusDot } from "../components/StatusDot";
import { SceneProps } from "../Composition";

// 场景 05 — 收尾
// 品牌字 + 一句简短产品定位。
export const Scene05Closer: React.FC<SceneProps> = ({ localFrame }) => {
  const { fps } = useVideoConfig();
  const f = Math.max(0, localFrame);

  const wordmarkOpacity = interpolate(f, [10, 30], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: EASE,
  });
  const wordmarkLift = interpolate(f, [10, 36], [10, 0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: EASE,
  });

  const positionOpacity = interpolate(f, [0.8 * fps, 0.8 * fps + 22], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: EASE,
  });

  const tagOpacity = interpolate(f, [1.6 * fps, 1.6 * fps + 22], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: EASE,
  });

  const hairlineWidth = interpolate(
    f,
    [2.0 * fps, 3.2 * fps],
    [0, 360],
    {
      extrapolateLeft: "clamp",
      extrapolateRight: "clamp",
      easing: EASE,
    },
  );

  return (
    <AbsoluteFill
      style={{
        background: COLORS.bg,
        fontFamily: FONT_FAMILY,
        padding: "0 220px",
        alignItems: "flex-start",
        justifyContent: "center",
      }}
    >
      <div
        style={{
          opacity: wordmarkOpacity,
          transform: `translateY(${wordmarkLift}px)`,
          display: "flex",
          alignItems: "baseline",
          gap: 18,
        }}
      >
        <span
          style={{
            ...TYPE.hero,
            fontSize: 132,
            color: COLORS.ink,
          }}
        >
          cozmio
        </span>
        <span
          style={{
            display: "inline-flex",
            alignItems: "baseline",
            marginBottom: 22,
          }}
        >
          <StatusDot frame={f} size={12} />
        </span>
      </div>

      <div
        style={{
          marginTop: 28,
          opacity: positionOpacity,
          ...TYPE.bodyStrong,
          fontSize: 36,
          color: COLORS.ink,
        }}
      >
        连续状态层
      </div>

      <div
        style={{
          marginTop: 14,
          opacity: tagOpacity,
          ...TYPE.body,
          fontSize: 26,
          color: COLORS.inkSoft,
        }}
      >
        知道你在哪 · 知道刚发生了什么 · 知道下一步
      </div>

      <div
        style={{
          marginTop: 44,
          width: hairlineWidth,
          height: 1,
          background: COLORS.ink,
        }}
      />
    </AbsoluteFill>
  );
};
