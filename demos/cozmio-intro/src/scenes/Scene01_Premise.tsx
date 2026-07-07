import React from "react";
import { AbsoluteFill, Img, interpolate, staticFile, useVideoConfig } from "remotion";
import { CARD_SHADOW, COLORS, EASE, FONT_FAMILY, MONO_FAMILY, TYPE } from "../theme";
import { StatusDot } from "../components/StatusDot";
import { SceneProps } from "../Composition";

// 场景 01 — 痛点：散落的"今晚我都做了什么"
//
// 左：大字痛点（中文，留白）
// 右：散落的真实工作截图（用真 cozmio repo 截图） + 2 张真 commit/spec 的小卡片
//
// 用真实截图（asset-08 / 09 / 10 / 12）+ 小型 commit / spec 卡片混排

const IMG_TILES: { file: string; appear: number; rotate: number; left: number; top: number; width: number }[] = [
  { file: "asset-12.png", appear: 0.6, rotate: -2.5, left: 1080, top: 110, width: 360 },
  { file: "asset-09.png", appear: 0.9, rotate:  1.5, left: 1500, top: 150, width: 360 },
  { file: "asset-10.png", appear: 1.5, rotate: -1.0, left: 1140, top: 720, width: 320 },
  { file: "asset-08.png", appear: 1.8, rotate:  1.0, left: 1490, top: 700, width: 340 },
];

export const Scene01Premise: React.FC<SceneProps> = ({ localFrame }) => {
  const { fps } = useVideoConfig();
  const f = Math.max(0, localFrame);

  const titleOpacity = interpolate(f, [10, 36], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: EASE,
  });
  const titleLift = interpolate(f, [10, 40], [10, 0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: EASE,
  });
  const subOpacity = interpolate(f, [1.4 * fps, 1.4 * fps + 24], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: EASE,
  });

  // 两个真实 fact 卡片
  const factCardOpacity = (start: number) =>
    interpolate(f, [start, start + 18], [0, 1], {
      extrapolateLeft: "clamp",
      extrapolateRight: "clamp",
      easing: EASE,
    });
  const factCardLift = (start: number) =>
    interpolate(f, [start, start + 18], [12, 0], {
      extrapolateLeft: "clamp",
      extrapolateRight: "clamp",
      easing: EASE,
    });

  return (
    <AbsoluteFill
      style={{
        background: COLORS.bg,
        fontFamily: FONT_FAMILY,
      }}
    >
      {/* 左上角品牌标 */}
      <div
        style={{
          position: "absolute",
          top: 80,
          left: 100,
          display: "flex",
          alignItems: "center",
          gap: 14,
        }}
      >
        <StatusDot frame={f} size={6} />
        <span
          style={{
            fontSize: 16,
            letterSpacing: 3,
            color: COLORS.inkMute,
            textTransform: "uppercase",
            fontWeight: 500,
          }}
        >
          cozmio
        </span>
      </div>

      {/* 左侧主文案 */}
      <div
        style={{
          position: "absolute",
          top: 320,
          left: 100,
          width: 760,
        }}
      >
        <div
          style={{
            opacity: titleOpacity,
            transform: `translateY(${titleLift}px)`,
            ...TYPE.heroCN,
            color: COLORS.ink,
          }}
        >
          今晚，
          <br />
          你都做了什么？
        </div>
        <div
          style={{
            marginTop: 36,
            opacity: subOpacity,
            ...TYPE.body,
            fontSize: 26,
            color: COLORS.inkSoft,
            lineHeight: 1.7,
          }}
        >
          重构了几个工具，写了几份 spec，
          <br />
          翻了 N 次仓库——
          <br />
          完成了什么、卡在哪、下一步呢？
        </div>
      </div>

      {/* 右侧：4 张真实工作截图（散落） */}
      {IMG_TILES.map((s) => {
        const appearF = s.appear * fps;
        const opacity = interpolate(f, [appearF, appearF + 18], [0, 1], {
          extrapolateLeft: "clamp",
          extrapolateRight: "clamp",
          easing: EASE,
        });
        const lift = interpolate(f, [appearF, appearF + 18], [12, 0], {
          extrapolateLeft: "clamp",
          extrapolateRight: "clamp",
          easing: EASE,
        });
        return (
          <div
            key={s.file}
            style={{
              position: "absolute",
              left: s.left,
              top: s.top,
              width: s.width,
              opacity,
              transform: `translateY(${lift}px) rotate(${s.rotate}deg)`,
              background: COLORS.surface,
              borderRadius: 10,
              border: `1px solid ${COLORS.hairline}`,
              boxShadow: CARD_SHADOW,
              overflow: "hidden",
            }}
          >
            <Img
              src={staticFile(`images/${s.file}`)}
              style={{
                width: "100%",
                display: "block",
                aspectRatio: "16 / 10",
                objectFit: "cover",
                objectPosition: "top",
              }}
            />
          </div>
        );
      })}

      {/* 真 git 卡片 */}
      <div
        style={{
          position: "absolute",
          left: 1100,
          top: 430,
          width: 380,
          opacity: factCardOpacity(1.2 * fps),
          transform: `translateY(${factCardLift(1.2 * fps)}px) rotate(0.5deg)`,
          background: COLORS.surface,
          borderRadius: 10,
          border: `1px solid ${COLORS.hairline}`,
          boxShadow: CARD_SHADOW,
          padding: "14px 18px",
        }}
      >
        <div style={{ ...TYPE.small, color: COLORS.inkMute, marginBottom: 6, fontFamily: MONO_FAMILY }}>
          git · cozmio
        </div>
        <div
          style={{
            fontFamily: MONO_FAMILY,
            fontSize: 13,
            color: COLORS.inkSoft,
            lineHeight: 1.5,
          }}
        >
          <span style={{ color: COLORS.accent }}>f6078f88</span> refactor(agent_query_api)
          <br />
          <span style={{ color: COLORS.accent }}>272d22c8</span> prompt(recall_agent)
          <br />
          <span style={{ color: COLORS.accent }}>10b2b6fb</span> chore(flywheel) RP-3
        </div>
      </div>

      {/* 真 spec 卡片 */}
      <div
        style={{
          position: "absolute",
          left: 1500,
          top: 460,
          width: 340,
          opacity: factCardOpacity(1.5 * fps),
          transform: `translateY(${factCardLift(1.5 * fps)}px) rotate(-1.5deg)`,
          background: COLORS.surface,
          borderRadius: 10,
          border: `1px solid ${COLORS.hairline}`,
          boxShadow: CARD_SHADOW,
          padding: "14px 18px",
        }}
      >
        <div style={{ ...TYPE.small, color: COLORS.inkMute, marginBottom: 6 }}>
          docs/superpowers/specs/
        </div>
        <div style={{ fontSize: 14, color: COLORS.ink, lineHeight: 1.6, fontFamily: MONO_FAMILY }}>
          world-anchor.md
          <br />
          <span style={{ color: COLORS.inkMute }}>event-projection-and-curated-notes-spec.md</span>
        </div>
      </div>
    </AbsoluteFill>
  );
};
