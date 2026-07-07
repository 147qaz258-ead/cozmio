import React from "react";
import { AbsoluteFill, interpolate, useVideoConfig } from "remotion";
import { TypedLine } from "../components/TypedLine";
import { Card } from "../components/Card";
import { COLORS, EASE, FONT_FAMILY, MONO_FAMILY, TYPE } from "../theme";
import { StatusDot } from "../components/StatusDot";
import { SmartImage } from "../components/SmartImage";
import { SceneProps } from "../Composition";

// 场景 04 — 主动整理
// 左：md 文件（编辑器风格）逐字打出
// 右：side panel — 本周累计 / 引用来源 / 自动同步状态
//
// 真实图片支持：
//   public/images/scene04-markdown-view.png → 替换左侧 md 文件

const LINES: { text: string; startSec: number; cps?: number }[] = [
  { text: "# 下一步从这里继续",                                       startSec: 0.7, cps: 22 },
  { text: "",                                                          startSec: 1.5 },
  { text: "## 已沉淀 (3)",                                             startSec: 1.6, cps: 24 },
  { text: "- world-anchor v1 + critique 报告",                         startSec: 2.2, cps: 32 },
  { text: "- 一目录一工具重构 (Plan-C1 RP-0+RP-2)",                     startSec: 3.4, cps: 32 },
  { text: "- system.md 改写为 Claude Code 11 段框架",                   startSec: 4.6, cps: 32 },
  { text: "",                                                          startSec: 5.6 },
  { text: "## 推进点 (2)",                                             startSec: 5.7, cps: 24 },
  { text: "- 先生成 prompt 改写标准清单 (Skill 候选)",                  startSec: 6.2, cps: 32 },
  { text: "- 用清单扫 system.md 1846 字符 → 标缺口",                   startSec: 7.0, cps: 32 },
];

const STATS = [
  { label: "今晚 commit", value: "13", unit: "个" },
  { label: "改动文件", value: "47", unit: "个" },
  { label: "新增工具", value: "3", unit: "个" },
];

export const Scene04Next: React.FC<SceneProps> = ({ localFrame }) => {
  const { fps } = useVideoConfig();
  const f = Math.max(0, localFrame);

  const captionOpacity = interpolate(f, [10, 30], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: EASE,
  });

  const mdFallback = (
    <>
      <div
        style={{
          display: "flex",
          alignItems: "center",
          gap: 10,
          padding: "14px 22px",
          borderBottom: `1px solid ${COLORS.hairline}`,
          background: "#FCFCFA",
        }}
      >
        <span style={{ width: 8, height: 8, borderRadius: 4, background: COLORS.accent }} />
        <span
          style={{
            fontFamily: MONO_FAMILY,
            fontSize: 14,
            color: COLORS.inkSoft,
          }}
        >
          today-2026-05-27-cozmio-next.md
        </span>
        <span style={{ flex: 1 }} />
        <span
          style={{
            fontSize: 11,
            color: COLORS.inkMute,
            fontFamily: MONO_FAMILY,
            letterSpacing: 1,
          }}
        >
          cozmio · 自动生成
        </span>
      </div>

      <div
        style={{
          padding: "32px 44px",
          fontFamily: MONO_FAMILY,
          fontSize: 22,
          lineHeight: 1.7,
          color: COLORS.ink,
          minHeight: 540,
        }}
      >
        {LINES.map((line, i) => {
          const startFrame = Math.round(line.startSec * fps);
          if (line.text === "") {
            return <div key={i} style={{ height: "1.5em" }} />;
          }
          const isH1 = line.text.startsWith("# ");
          const isH2 = line.text.startsWith("## ");
          return (
            <div
              key={i}
              style={{
                color: isH1 || isH2 ? COLORS.ink : COLORS.inkSoft,
                fontWeight: isH1 || isH2 ? 600 : 400,
                fontSize: isH1 ? 30 : isH2 ? 24 : 20,
                marginBottom: isH1 ? 8 : 0,
              }}
            >
              <TypedLine
                frame={f}
                text={line.text}
                startFrame={startFrame}
                cps={line.cps ?? 26}
                cursorHeight={isH1 ? 28 : 20}
                color={isH1 || isH2 ? COLORS.ink : COLORS.inkSoft}
              />
            </div>
          );
        })}
      </div>
    </>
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
          它把今天的混乱，整理成下一步。
        </span>
      </div>

      {/* 左：markdown 文件 */}
      <div style={{ position: "absolute", left: 100, top: 170, width: 1100, height: 800 }}>
        <Card frame={f} appearAt={0.3 * fps} width={1100} style={{ height: 800, padding: 0, overflow: "hidden" }}>
          <SmartImage
            filename="scene04-markdown-view.png"
            containerStyle={{ width: "100%", height: "100%" }}
            fallback={mdFallback}
          />
        </Card>
      </div>

      {/* 右：side panel */}
      <div style={{ position: "absolute", left: 1240, top: 170, width: 580 }}>
        <Card frame={f} appearAt={0.6 * fps} width={580} style={{ padding: "26px 30px", marginBottom: 18 }}>
          <div style={{ ...TYPE.caption, color: COLORS.inkMute, marginBottom: 18 }}>
            本周走势
          </div>
          <div style={{ display: "flex", gap: 18 }}>
            {STATS.map((s) => (
              <div key={s.label} style={{ flex: 1 }}>
                <div
                  style={{
                    fontSize: 15,
                    color: COLORS.inkMute,
                    marginBottom: 6,
                  }}
                >
                  {s.label}
                </div>
                <div style={{ display: "flex", alignItems: "baseline", gap: 4 }}>
                  <span
                    style={{
                      fontSize: 38,
                      fontWeight: 600,
                      color: COLORS.ink,
                      letterSpacing: -1,
                      fontVariantNumeric: "tabular-nums",
                    }}
                  >
                    {s.value}
                  </span>
                  <span style={{ fontSize: 15, color: COLORS.inkSoft }}>{s.unit}</span>
                </div>
              </div>
            ))}
          </div>
        </Card>

        <Card frame={f} appearAt={1.0 * fps} width={580} style={{ padding: "26px 30px", marginBottom: 18 }}>
          <div style={{ ...TYPE.caption, color: COLORS.inkMute, marginBottom: 16 }}>
            引用来源
          </div>
          {[
            { name: "git · src-tauri/agent_query_api/", count: 8 },
            { name: "spec · world-anchor + critique", count: 4 },
            { name: "prompt · system.md (1846 字符)", count: 1 },
            { name: "shell · cargo test --no-run · PASS", count: 3 },
          ].map((src, i) => {
            const appear = 1.2 * fps + i * 8;
            const opacity = interpolate(f, [appear, appear + 14], [0, 1], {
              extrapolateLeft: "clamp",
              extrapolateRight: "clamp",
              easing: EASE,
            });
            return (
              <div
                key={src.name}
                style={{
                  opacity,
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "space-between",
                  padding: "10px 0",
                  borderBottom: i < 3 ? `1px solid ${COLORS.hairline}` : "none",
                }}
              >
                <span style={{ ...TYPE.body, fontSize: 18, color: COLORS.ink }}>
                  {src.name}
                </span>
                <span
                  style={{
                    fontSize: 15,
                    color: COLORS.accent,
                    fontFamily: MONO_FAMILY,
                    fontVariantNumeric: "tabular-nums",
                  }}
                >
                  ×{src.count}
                </span>
              </div>
            );
          })}
        </Card>

        {/* 第三张：Skill 候选（轻量，不抢主线） */}
        <Card
          frame={f}
          appearAt={1.6 * fps}
          width={580}
          style={{
            padding: "22px 26px",
            position: "relative",
          }}
        >
          <div style={{ display: "flex", alignItems: "center", gap: 10, marginBottom: 14 }}>
            <span
              style={{
                fontSize: 11,
                fontWeight: 700,
                color: "#7C5CFF",
                background: "#7C5CFF1A",
                padding: "3px 8px",
                borderRadius: 4,
                letterSpacing: 1,
              }}
            >
              SKILL 候选
            </span>
            <span style={{ ...TYPE.small, color: COLORS.inkMute }}>
              发现 1 条可沉淀
            </span>
          </div>

          <div
            style={{
              fontSize: 22,
              fontWeight: 600,
              color: COLORS.ink,
              letterSpacing: -0.3,
              marginBottom: 8,
            }}
          >
            Prompt 改写复盘
          </div>
          <div style={{ ...TYPE.small, color: COLORS.inkSoft, lineHeight: 1.6, marginBottom: 14 }}>
            来源 · 今晚 3 次重复回退同一处 + 5 次资料切换
          </div>

          <div style={{ display: "flex", gap: 10 }}>
            <div
              style={{
                flex: 1,
                padding: "10px 14px",
                background: COLORS.accent,
                color: "#FFFFFF",
                fontSize: 14,
                fontWeight: 600,
                textAlign: "center",
                borderRadius: 6,
                opacity: interpolate(f, [2.0 * fps, 2.0 * fps + 14], [0, 1], {
                  extrapolateLeft: "clamp",
                  extrapolateRight: "clamp",
                  easing: EASE,
                }),
              }}
            >
              保存为 Skill
            </div>
            <div
              style={{
                flex: 1,
                padding: "10px 14px",
                background: COLORS.surface,
                color: COLORS.inkSoft,
                fontSize: 14,
                fontWeight: 500,
                textAlign: "center",
                borderRadius: 6,
                border: `1px solid ${COLORS.hairline}`,
                opacity: interpolate(f, [2.1 * fps, 2.1 * fps + 14], [0, 1], {
                  extrapolateLeft: "clamp",
                  extrapolateRight: "clamp",
                  easing: EASE,
                }),
              }}
            >
              暂不保存
            </div>
          </div>
        </Card>
      </div>
    </AbsoluteFill>
  );
};
