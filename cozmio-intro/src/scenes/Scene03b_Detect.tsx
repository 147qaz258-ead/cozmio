import React from "react";
import { AbsoluteFill, interpolate, useVideoConfig } from "remotion";
import { COLORS, EASE, FONT_FAMILY, MONO_FAMILY, TYPE } from "../theme";
import { Card } from "../components/Card";
import { StatusDot } from "../components/StatusDot";
import { SceneProps } from "../Composition";

// 场景 03b — 状态识别
// "Cozmio 不只是记录，它发现你卡住了。"
// 大字状态标签 "卡住" + 三组真实指标（停留时间 / 切换次数 / 重复修改）

const STATE_TAG = {
  label: "卡住",
  color: "#E94B3C",
  bg: "#E94B3C18",
};

const SIGNALS = [
  { label: "停留时间", value: "1 小时 24 分", note: "在 system_prompt_claude_code_style 改写上" },
  { label: "资料切换",  value: "5 次",        note: "spec / repo / docs / tests / log" },
  { label: "重复修改",  value: "3 次",        note: "RP-1 system.md 同一处反复回退" },
];

export const Scene03bDetect: React.FC<SceneProps> = ({ localFrame }) => {
  const { fps } = useVideoConfig();
  const f = Math.max(0, localFrame);

  const captionOpacity = interpolate(f, [10, 30], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: EASE,
  });

  // 状态标签 stamp 进入动画
  const stampScale = interpolate(f, [0.6 * fps, 0.8 * fps, 1.0 * fps], [0.6, 1.05, 1.0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: EASE,
  });
  const stampOpacity = interpolate(f, [0.6 * fps, 0.9 * fps], [0, 1], {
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
      {/* 顶部字幕 */}
      <div
        style={{
          position: "absolute",
          top: 70,
          left: 100,
          opacity: captionOpacity,
          display: "flex",
          alignItems: "center",
          gap: 14,
        }}
      >
        <StatusDot frame={f} size={6} color={STATE_TAG.color} />
        <span style={{ ...TYPE.bodyStrong, fontSize: 30, color: COLORS.ink }}>
          它发现你卡住了。
        </span>
      </div>

      {/* 主卡片 */}
      <div style={{ position: "absolute", left: 100, top: 200, width: 1720 }}>
        <Card frame={f} appearAt={0.3 * fps} width={1720} style={{ padding: "44px 56px" }}>
          {/* 顶部：状态标签 + 主标题 */}
          <div style={{ display: "flex", alignItems: "center", gap: 24, marginBottom: 22 }}>
            <span
              style={{
                ...TYPE.caption,
                color: COLORS.inkMute,
              }}
            >
              cozmio · 状态判断
            </span>
            <span style={{ flex: 1 }} />
            <span style={{ ...TYPE.small, color: COLORS.inkMute, fontFamily: MONO_FAMILY }}>
              5/28 · 00:35
            </span>
          </div>

          <div
            style={{
              display: "flex",
              alignItems: "baseline",
              gap: 28,
              marginBottom: 18,
            }}
          >
            <span
              style={{
                fontSize: 38,
                fontWeight: 600,
                color: COLORS.ink,
                letterSpacing: -0.5,
                lineHeight: 1.2,
              }}
            >
              你停在
            </span>
            <span
              style={{
                fontFamily: MONO_FAMILY,
                fontSize: 32,
                color: COLORS.accent,
                fontWeight: 600,
              }}
            >
              system_prompt_claude_code_style
            </span>
            <span style={{ fontSize: 38, fontWeight: 600, color: COLORS.ink, letterSpacing: -0.5 }}>
              改写上
            </span>
          </div>

          {/* 状态标签 stamp */}
          <div style={{ display: "flex", alignItems: "center", gap: 18, marginBottom: 32 }}>
            <span style={{ ...TYPE.body, fontSize: 24, color: COLORS.inkSoft }}>
              判断 ——
            </span>
            <div
              style={{
                display: "inline-flex",
                alignItems: "center",
                gap: 12,
                padding: "12px 28px",
                background: STATE_TAG.bg,
                border: `2px solid ${STATE_TAG.color}`,
                borderRadius: 8,
                opacity: stampOpacity,
                transform: `scale(${stampScale})`,
                transformOrigin: "left center",
              }}
            >
              <span
                style={{
                  width: 10,
                  height: 10,
                  borderRadius: 5,
                  background: STATE_TAG.color,
                }}
              />
              <span
                style={{
                  fontSize: 32,
                  fontWeight: 700,
                  color: STATE_TAG.color,
                  letterSpacing: 4,
                  fontFamily: FONT_FAMILY,
                }}
              >
                状态：{STATE_TAG.label}
              </span>
            </div>
          </div>

          <div style={{ height: 1, background: COLORS.hairline, margin: "0 0 30px" }} />

          {/* 三组指标 */}
          <div style={{ display: "flex", gap: 32 }}>
            {SIGNALS.map((s, i) => {
              const appear = 1.4 * fps + i * 0.25 * fps;
              const opacity = interpolate(f, [appear, appear + 18], [0, 1], {
                extrapolateLeft: "clamp",
                extrapolateRight: "clamp",
                easing: EASE,
              });
              const lift = interpolate(f, [appear, appear + 18], [10, 0], {
                extrapolateLeft: "clamp",
                extrapolateRight: "clamp",
                easing: EASE,
              });
              return (
                <div
                  key={s.label}
                  style={{
                    flex: 1,
                    opacity,
                    transform: `translateY(${lift}px)`,
                    paddingLeft: i === 0 ? 0 : 24,
                    borderLeft: i === 0 ? "none" : `1px solid ${COLORS.hairline}`,
                  }}
                >
                  <div style={{ ...TYPE.caption, color: COLORS.inkMute, marginBottom: 10 }}>
                    {s.label}
                  </div>
                  <div
                    style={{
                      fontSize: 56,
                      fontWeight: 600,
                      color: COLORS.ink,
                      letterSpacing: -1,
                      fontVariantNumeric: "tabular-nums",
                      lineHeight: 1.1,
                      marginBottom: 8,
                    }}
                  >
                    {s.value}
                  </div>
                  <div style={{ ...TYPE.body, fontSize: 17, color: COLORS.inkSoft, lineHeight: 1.5 }}>
                    {s.note}
                  </div>
                </div>
              );
            })}
          </div>
        </Card>
      </div>
    </AbsoluteFill>
  );
};
