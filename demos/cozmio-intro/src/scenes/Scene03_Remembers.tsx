import React from "react";
import { AbsoluteFill, Img, interpolate, staticFile, useVideoConfig } from "remotion";
import { COLORS, EASE, FONT_FAMILY, MONO_FAMILY, TYPE } from "../theme";
import { Card } from "../components/Card";
import { StatusDot } from "../components/StatusDot";
import { SceneProps } from "../Composition";

// 场景 03 — 恢复现场
// 左：Cozmio 桌面端真截图（小，左下角，作为产品参照）
// 中：大卡片"上次离开后"用真 spec 名 + 真 commit
// 底部时间线 mini chart

const CHANGES: { time: string; text: string; tag: string }[] = [
  { time: "23:18", text: "fdad748e · projection bootstrap 写入 feature_list.json", tag: "git" },
  { time: "23:19", text: "skills sync · recall-agent-bench 替代 project-agent-eval", tag: "skill" },
  { time: "23:20", text: "892ef244 · 启动 cozmio-intro 视频项目",                tag: "git" },
  { time: "00:33", text: "f6078f88 · 一目录一工具重构（Plan-C1 RP-0+RP-2）",      tag: "refactor" },
  { time: "00:35", text: "cargo test -p cozmio --lib --no-run · PASS",            tag: "shell" },
];

const TIMELINE_EVENTS: { hour: number; minute: number; color: string }[] = [
  { hour: 23, minute: 11, color: "#1B6FFF" },
  { hour: 23, minute: 12, color: "#1B6FFF" },
  { hour: 23, minute: 16, color: "#1F9D55" },
  { hour: 23, minute: 17, color: "#1F9D55" },
  { hour: 23, minute: 18, color: "#7C5CFF" },
  { hour: 23, minute: 20, color: "#1F9D55" },
  { hour: 0,  minute: 14, color: "#7C5CFF" },
  { hour: 0,  minute: 33, color: "#1F9D55" },
  { hour: 0,  minute: 35, color: "#1F9D55" },
];

// 时间轴：23:00 - 01:00 共 120 分钟
const TIMELINE_START_HOUR = 23;
const TIMELINE_TOTAL_MIN = 120;

const eventMinutes = (hour: number, minute: number) => {
  // hour < TIMELINE_START_HOUR means it crossed midnight; add 24
  const adjustedHour = hour < TIMELINE_START_HOUR ? hour + 24 : hour;
  return (adjustedHour - TIMELINE_START_HOUR) * 60 + minute;
};

export const Scene03Remembers: React.FC<SceneProps> = ({ localFrame }) => {
  const { fps } = useVideoConfig();
  const f = Math.max(0, localFrame);

  const captionOpacity = interpolate(f, [10, 30], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: EASE,
  });

  // "现在"指针（停在 00:35 == 95 分钟位置）
  const nowAt = eventMinutes(0, 35);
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
          回到桌前，它已经把任务现场整理好了。
        </span>
      </div>

      <div style={{ position: "absolute", left: 100, top: 170, width: 1720, height: 820 }}>
        <Card
          frame={f}
          appearAt={0.4 * fps}
          width={1720}
          style={{ height: 820, padding: 0, overflow: "hidden" }}
        >
          <div style={{ padding: "36px 44px", height: "100%", boxSizing: "border-box", display: "flex", flexDirection: "column" }}>
            {/* 顶部 metadata */}
            <div
              style={{
                display: "flex",
                alignItems: "center",
                gap: 10,
                marginBottom: 22,
              }}
            >
              <span style={{ ...TYPE.caption, color: COLORS.accent }}>
                上次离开后
              </span>
              <span style={{ flex: 1 }} />
              <span style={{ ...TYPE.small, color: COLORS.inkMute, fontFamily: MONO_FAMILY }}>
                2026-05-27 周三 · cozmio repo
              </span>
            </div>

            <div style={{ display: "flex", gap: 32, flex: 1, minHeight: 0 }}>
              {/* 左：主标题 + 改动列表 */}
              <div style={{ flex: 1.5, display: "flex", flexDirection: "column" }}>
                <div
                  style={{
                    fontSize: 40,
                    fontWeight: 600,
                    color: COLORS.ink,
                    letterSpacing: -0.5,
                    lineHeight: 1.25,
                  }}
                >
                  你停在 system_prompt_claude_code_style 改写
                </div>
                <div
                  style={{
                    marginTop: 10,
                    ...TYPE.body,
                    fontSize: 20,
                    color: COLORS.inkMute,
                  }}
                >
                  Plan-C1 RP-0..RP-3 · 离开了 <b style={{ color: COLORS.inkSoft }}>1 小时 24 分钟</b> · 期间有 <b style={{ color: COLORS.inkSoft }}>5 件事</b> 变了
                </div>

                <div style={{ height: 1, background: COLORS.hairline, margin: "22px 0 18px" }} />

                <div style={{ display: "flex", flexDirection: "column", gap: 13 }}>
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
                      c.tag === "skill" ? "#7C5CFF" :
                      c.tag === "git" ? "#1F9D55" :
                      c.tag === "refactor" ? "#1B6FFF" :
                      c.tag === "shell" ? "#0E0E10" :
                      "#9A9A98";
                    return (
                      <div
                        key={c.time}
                        style={{
                          opacity,
                          transform: `translateY(${lift}px)`,
                          display: "grid",
                          gridTemplateColumns: "82px 88px 1fr",
                          alignItems: "baseline",
                          gap: 14,
                        }}
                      >
                        <span
                          style={{
                            fontFamily: MONO_FAMILY,
                            fontSize: 16,
                            color: COLORS.inkMute,
                            fontVariantNumeric: "tabular-nums",
                          }}
                        >
                          {c.time}
                        </span>
                        <span
                          style={{
                            fontSize: 11,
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
                        <span style={{ ...TYPE.body, fontSize: 17, color: COLORS.ink, fontFamily: MONO_FAMILY }}>
                          {c.text}
                        </span>
                      </div>
                    );
                  })}
                </div>
              </div>

              {/* 右：Cozmio 桌面端真截图（[05]，作为产品载体的视觉证据） */}
              <div style={{ flex: 1, display: "flex", flexDirection: "column" }}>
                <div style={{ ...TYPE.caption, color: COLORS.inkMute, marginBottom: 12 }}>
                  cozmio 桌面端 · 正在记忆
                </div>
                <div
                  style={{
                    flex: 1,
                    border: `1px solid ${COLORS.hairline}`,
                    borderRadius: 10,
                    overflow: "hidden",
                    background: "#FCFCFA",
                    minHeight: 0,
                  }}
                >
                  <Img
                    src={staticFile("images/asset-05.png")}
                    style={{
                      width: "100%",
                      height: "100%",
                      objectFit: "cover",
                      objectPosition: "top left",
                      display: "block",
                    }}
                  />
                </div>
              </div>
            </div>

            <div style={{ height: 1, background: COLORS.hairline, margin: "20px 0 14px" }} />

            {/* 时间线 */}
            <div>
              <div style={{ ...TYPE.caption, color: COLORS.inkMute, marginBottom: 12 }}>
                今晚 · 时间线 (23:00 → 01:00)
              </div>
              <div style={{ position: "relative", height: 44 }}>
                <div
                  style={{
                    position: "absolute",
                    left: 0,
                    right: 0,
                    top: 22,
                    height: 2,
                    background: COLORS.hairline,
                    borderRadius: 1,
                  }}
                />
                {[23, 24, 25].map((h, i) => {
                  const x = (i / 2) * 100;
                  const label = h >= 24 ? `${String(h - 24).padStart(2, "0")}:00` : `${h}:00`;
                  return (
                    <div
                      key={h}
                      style={{
                        position: "absolute",
                        left: `${x}%`,
                        top: 28,
                        fontSize: 11,
                        color: COLORS.inkMute,
                        fontFamily: MONO_FAMILY,
                        transform: "translateX(-50%)",
                      }}
                    >
                      {label}
                    </div>
                  );
                })}
                {TIMELINE_EVENTS.map((ev, i) => {
                  const x = (eventMinutes(ev.hour, ev.minute) / TIMELINE_TOTAL_MIN) * 100;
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
                        top: 16,
                        width: 12,
                        height: 12,
                        borderRadius: 6,
                        background: ev.color,
                        border: `2px solid ${COLORS.surface}`,
                        transform: "translateX(-50%)",
                        opacity,
                      }}
                    />
                  );
                })}
                {/* "现在"指针 */}
                <div
                  style={{
                    position: "absolute",
                    left: `${nowPointerProgress * ((nowAt / TIMELINE_TOTAL_MIN) * 100)}%`,
                    top: 6,
                    width: 2,
                    height: 30,
                    background: COLORS.ink,
                    transform: "translateX(-50%)",
                    opacity: nowPointerProgress > 0 ? 1 : 0,
                  }}
                />
                <div
                  style={{
                    position: "absolute",
                    left: `${nowPointerProgress * ((nowAt / TIMELINE_TOTAL_MIN) * 100)}%`,
                    top: -10,
                    transform: "translateX(-50%)",
                    fontSize: 10,
                    color: COLORS.ink,
                    fontWeight: 600,
                    letterSpacing: 1,
                    textTransform: "uppercase",
                    opacity: nowPointerProgress > 0 ? 1 : 0,
                  }}
                >
                  现在
                </div>
              </div>
            </div>
          </div>
        </Card>
      </div>
    </AbsoluteFill>
  );
};
