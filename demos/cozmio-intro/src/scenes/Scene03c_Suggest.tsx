import React from "react";
import { AbsoluteFill, interpolate, useVideoConfig } from "remotion";
import { COLORS, EASE, FONT_FAMILY, MONO_FAMILY, TYPE } from "../theme";
import { Card } from "../components/Card";
import { StatusDot } from "../components/StatusDot";
import { SceneProps } from "../Composition";

// 场景 03c — 主动建议
// "它不是只复盘，它在推动下一步。"
// 大字诊断："你不是缺代码，是缺改写标准。"
// 三步建议卡片，逐张出现，连成一个流程。

const STEPS: { num: string; title: string; detail: string }[] = [
  {
    num: "1",
    title: "先生成改写标准清单",
    detail: "把「什么是好的 system prompt」列成 8 条可勾选规则",
  },
  {
    num: "2",
    title: "对照现有 prompt 检查缺口",
    detail: "用清单逐条扫 system.md 1846 字符，标出未达标段落",
  },
  {
    num: "3",
    title: "沉淀为可复用 Skill",
    detail: "下次别人改 prompt，能直接套用同一份清单",
  },
];

export const Scene03cSuggest: React.FC<SceneProps> = ({ localFrame }) => {
  const { fps } = useVideoConfig();
  const f = Math.max(0, localFrame);

  const captionOpacity = interpolate(f, [10, 30], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: EASE,
  });

  // 大诊断的两行（"不是…是…"）
  const diagPart1Opacity = interpolate(f, [0.6 * fps, 0.6 * fps + 18], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: EASE,
  });
  const diagPart2Opacity = interpolate(f, [1.2 * fps, 1.2 * fps + 18], [0, 1], {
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
      {/* 字幕 */}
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
          它给出下一步——不是任务列表，是诊断。
        </span>
      </div>

      {/* 大诊断（两行，先后出） */}
      <div
        style={{
          position: "absolute",
          left: 100,
          top: 220,
          width: 1720,
        }}
      >
        <div
          style={{
            opacity: diagPart1Opacity,
            ...TYPE.heroCN,
            fontSize: 64,
            color: COLORS.inkSoft,
            marginBottom: 8,
          }}
        >
          你不是缺代码，
        </div>
        <div
          style={{
            opacity: diagPart2Opacity,
            ...TYPE.heroCN,
            fontSize: 72,
            color: COLORS.ink,
            fontWeight: 700,
          }}
        >
          是缺<span style={{ color: COLORS.accent }}>改写标准</span>。
        </div>
      </div>

      {/* 三步建议卡片 */}
      <div
        style={{
          position: "absolute",
          left: 100,
          top: 540,
          width: 1720,
          display: "flex",
          gap: 24,
        }}
      >
        {STEPS.map((step, i) => {
          const appear = 2.0 * fps + i * 0.4 * fps;
          const opacity = interpolate(f, [appear, appear + 22], [0, 1], {
            extrapolateLeft: "clamp",
            extrapolateRight: "clamp",
            easing: EASE,
          });
          const lift = interpolate(f, [appear, appear + 22], [16, 0], {
            extrapolateLeft: "clamp",
            extrapolateRight: "clamp",
            easing: EASE,
          });
          // 连接箭头
          const arrowAppear = appear + 18;
          const arrowOpacity = interpolate(f, [arrowAppear, arrowAppear + 14], [0, 1], {
            extrapolateLeft: "clamp",
            extrapolateRight: "clamp",
            easing: EASE,
          });
          return (
            <React.Fragment key={step.num}>
              <Card
                frame={f}
                appearAt={appear}
                width={540}
                style={{
                  flex: 1,
                  padding: "32px 32px",
                  opacity,
                  transform: `translateY(${lift}px)`,
                  minHeight: 280,
                }}
              >
                <div
                  style={{
                    display: "flex",
                    alignItems: "center",
                    gap: 14,
                    marginBottom: 22,
                  }}
                >
                  <div
                    style={{
                      width: 44,
                      height: 44,
                      borderRadius: 22,
                      background: COLORS.accent,
                      color: "#FFFFFF",
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "center",
                      fontSize: 22,
                      fontWeight: 700,
                      fontFamily: MONO_FAMILY,
                    }}
                  >
                    {step.num}
                  </div>
                  <span style={{ ...TYPE.caption, color: COLORS.inkMute }}>
                    建议 · 第 {step.num} 步
                  </span>
                </div>

                <div
                  style={{
                    fontSize: 28,
                    fontWeight: 600,
                    color: COLORS.ink,
                    letterSpacing: -0.5,
                    lineHeight: 1.3,
                    marginBottom: 14,
                  }}
                >
                  {step.title}
                </div>
                <div
                  style={{
                    ...TYPE.body,
                    fontSize: 18,
                    color: COLORS.inkSoft,
                    lineHeight: 1.55,
                  }}
                >
                  {step.detail}
                </div>
              </Card>
              {/* 卡片之间的箭头 */}
              {i < STEPS.length - 1 ? (
                <div
                  style={{
                    width: 0,
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "center",
                    opacity: arrowOpacity,
                  }}
                >
                  <div
                    style={{
                      position: "relative",
                      width: 24,
                      height: 2,
                      background: COLORS.accent,
                      marginLeft: -12,
                    }}
                  >
                    <div
                      style={{
                        position: "absolute",
                        right: -6,
                        top: -5,
                        width: 0,
                        height: 0,
                        borderLeft: `8px solid ${COLORS.accent}`,
                        borderTop: "6px solid transparent",
                        borderBottom: "6px solid transparent",
                      }}
                    />
                  </div>
                </div>
              ) : null}
            </React.Fragment>
          );
        })}
      </div>
    </AbsoluteFill>
  );
};
