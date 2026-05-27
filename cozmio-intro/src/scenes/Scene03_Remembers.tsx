import React from "react";
import { AbsoluteFill, interpolate, useVideoConfig } from "remotion";
import { COLORS, EASE, FONT_FAMILY, MONO_FAMILY, TYPE } from "../theme";
import { Card } from "../components/Card";
import { StatusDot } from "../components/StatusDot";
import { SmartImage } from "../components/SmartImage";
import { SceneProps } from "../Composition";

// 场景 03 — 恢复现场
// 用户回到桌前，Cozmio 直接展示一张大卡片：
//   - 上次停在哪
//   - 离开了多久
//   - 期间 4 件事按时间出现
//   - 底部一条今日时间线（mini timeline）
//
// 真实图片支持：
//   public/images/scene03-restoration-card.png → 整张卡片直接用真实截图

const CHANGES: { time: string; text: string; tag: string }[] = [
  { time: "10:31", text: "李响在群里追问 3.2 节 的验收口径",       tag: "messages" },
  { time: "11:02", text: "reactor.rs 第 142 行被你改过了",          tag: "git" },
  { time: "11:18", text: "cargo test 跑过 12 个用例，全过",          tag: "shell" },
  { time: "12:44", text: "你离开了一会儿（去吃饭）",                  tag: "system" },
];

// 一条简单的时间线（小时刻度），上面 6 个事件点
const TIMELINE_EVENTS: { hour: number; minute: number; color: string }[] = [
  { hour: 9,  minute: 14, color: "#1B6FFF" },
  { hour: 9,  minute: 31, color: "#7C5CFF" },
  { hour: 10, minute: 2,  color: "#1F9D55" },
  { hour: 10, minute: 18, color: "#FFC04A" },
  { hour: 10, minute: 31, color: "#7C5CFF" },
  { hour: 11, minute: 2,  color: "#1F9D55" },
  { hour: 11, minute: 18, color: "#1F9D55" },
  { hour: 12, minute: 44, color: "#9A9A98" },
];

export const Scene03Remembers: React.FC<SceneProps> = ({ localFrame }) => {
  const { fps } = useVideoConfig();
  const f = Math.max(0, localFrame);

  const captionOpacity = interpolate(f, [10, 30], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: EASE,
  });

  // 时间线"现在"指针进度
  const nowPointerProgress = interpolate(
    f,
    [3.0 * fps, 4.5 * fps],
    [0, 1],
    {
      extrapolateLeft: "clamp",
      extrapolateRight: "clamp",
      easing: EASE,
    },
  );

  const restorationFallback = (
    <div style={{ padding: "36px 44px", height: "100%", boxSizing: "border-box" }}>
      <div
        style={{
          display: "flex",
          alignItems: "center",
          gap: 10,
          marginBottom: 22,
        }}
      >
        <span
          style={{
            ...TYPE.caption,
            color: COLORS.accent,
          }}
        >
          上次离开后
        </span>
        <span style={{ flex: 1 }} />
        <span style={{ ...TYPE.small, color: COLORS.inkMute, fontFamily: MONO_FAMILY }}>
          2026-05-27 · 周三
        </span>
      </div>

      {/* 大标题 */}
      <div
        style={{
          fontSize: 42,
          fontWeight: 600,
          color: COLORS.ink,
          letterSpacing: -0.5,
          lineHeight: 1.25,
        }}
      >
        你停在 prd.md · 3.2 节 · 验收标准
      </div>
      <div
        style={{
          marginTop: 10,
          ...TYPE.body,
          fontSize: 22,
          color: COLORS.inkMute,
        }}
      >
        离开了 <b style={{ color: COLORS.inkSoft }}>1 小时 38 分钟</b> · 期间有 <b style={{ color: COLORS.inkSoft }}>4 件事</b> 变了
      </div>

      <div style={{ height: 1, background: COLORS.hairline, margin: "26px 0 22px" }} />

      {/* 4 条变化逐条出现 */}
      <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
        {CHANGES.map((c, i) => {
          const appear = 1.0 * fps + i * 16;
          const opacity = interpolate(f, [appear, appear + 18], [0, 1], {
            extrapolateLeft: "clamp",
            extrapolateRight: "clamp",
            easing: EASE,
          });
          const lift = interpolate(f, [appear, appear + 18], [6, 0], {
            extrapolateLeft: "clamp",
            extrapolateRight: "clamp",
            easing: EASE,
          });
          const tagColor =
            c.tag === "messages" ? "#7C5CFF" :
            c.tag === "git" ? "#1B6FFF" :
            c.tag === "shell" ? "#1F9D55" :
            "#9A9A98";
          return (
            <div
              key={c.time}
              style={{
                opacity,
                transform: `translateY(${lift}px)`,
                display: "grid",
                gridTemplateColumns: "92px 88px 1fr",
                alignItems: "baseline",
                gap: 16,
              }}
            >
              <span
                style={{
                  fontFamily: MONO_FAMILY,
                  fontSize: 17,
                  color: COLORS.inkMute,
                  fontVariantNumeric: "tabular-nums",
                }}
              >
                {c.time}
              </span>
              <span
                style={{
                  fontSize: 12,
                  fontWeight: 600,
                  color: tagColor,
                  background: `${tagColor}1A`,
                  padding: "3px 9px",
                  borderRadius: 4,
                  textAlign: "center",
                  letterSpacing: 0.5,
                }}
              >
                {c.tag}
              </span>
              <span style={{ ...TYPE.body, fontSize: 21, color: COLORS.ink }}>
                {c.text}
              </span>
            </div>
          );
        })}
      </div>

      <div style={{ height: 1, background: COLORS.hairline, margin: "26px 0 18px" }} />

      {/* 今日时间线 */}
      <div>
        <div style={{ ...TYPE.caption, color: COLORS.inkMute, marginBottom: 14 }}>
          今日 · 时间线
        </div>
        <div style={{ position: "relative", height: 50 }}>
          {/* 主轴 */}
          <div
            style={{
              position: "absolute",
              left: 0,
              right: 0,
              top: 24,
              height: 2,
              background: COLORS.hairline,
              borderRadius: 1,
            }}
          />
          {/* 小时刻度 */}
          {[9, 10, 11, 12, 13, 14].map((h, i) => {
            const x = (i / 5) * 100;
            return (
              <div
                key={h}
                style={{
                  position: "absolute",
                  left: `${x}%`,
                  top: 30,
                  fontSize: 11,
                  color: COLORS.inkMute,
                  fontFamily: MONO_FAMILY,
                  transform: "translateX(-50%)",
                }}
              >
                {String(h).padStart(2, "0")}:00
              </div>
            );
          })}
          {/* 事件点（按 9–14 时刻度做 x 比例） */}
          {TIMELINE_EVENTS.map((ev, i) => {
            const totalMin = (ev.hour - 9) * 60 + ev.minute;
            const x = (totalMin / (5 * 60)) * 100;
            const appear = 2.2 * fps + i * 4;
            const opacity = interpolate(f, [appear, appear + 12], [0, 1], {
              extrapolateLeft: "clamp",
              extrapolateRight: "clamp",
              easing: EASE,
            });
            return (
              <div
                key={i}
                style={{
                  position: "absolute",
                  left: `${x}%`,
                  top: 18,
                  width: 14,
                  height: 14,
                  borderRadius: 7,
                  background: ev.color,
                  border: `2px solid ${COLORS.surface}`,
                  transform: "translateX(-50%)",
                  opacity,
                }}
              />
            );
          })}
          {/* "现在"指针：扫到 12:44，对应 x = 75% */}
          <div
            style={{
              position: "absolute",
              left: `${nowPointerProgress * (((3 * 60 + 44) / (5 * 60)) * 100)}%`,
              top: 8,
              width: 2,
              height: 32,
              background: COLORS.ink,
              transform: "translateX(-50%)",
              opacity: nowPointerProgress > 0 ? 1 : 0,
            }}
          />
          <div
            style={{
              position: "absolute",
              left: `${nowPointerProgress * (((3 * 60 + 44) / (5 * 60)) * 100)}%`,
              top: -8,
              transform: "translateX(-50%)",
              fontSize: 10,
              color: COLORS.ink,
              fontWeight: 600,
              letterSpacing: 1,
              textTransform: "uppercase",
              opacity: nowPointerProgress > 0 ? 1 : 0,
            }}
          >
            离开
          </div>
        </div>
      </div>
    </div>
  );

  return (
    <AbsoluteFill
      style={{
        background: COLORS.bg,
        fontFamily: FONT_FAMILY,
      }}
    >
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
        <StatusDot frame={f} size={6} />
        <span style={{ ...TYPE.bodyStrong, fontSize: 30, color: COLORS.ink }}>
          回到桌前，它已经把现场摆好。
        </span>
      </div>

      <div style={{ position: "absolute", left: 100, top: 170, width: 1720, height: 820 }}>
        <Card
          frame={f}
          appearAt={0.4 * fps}
          width={1720}
          style={{ height: 820, padding: 0, overflow: "hidden" }}
        >
          <SmartImage
            filename="scene03-restoration-card.png"
            containerStyle={{ width: "100%", height: "100%" }}
            fallback={restorationFallback}
          />
        </Card>
      </div>
    </AbsoluteFill>
  );
};
