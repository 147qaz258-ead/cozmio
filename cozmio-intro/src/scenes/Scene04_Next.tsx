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
  { text: "# 今日小结",                          startSec: 0.7, cps: 22 },
  { text: "",                                     startSec: 1.5 },
  { text: "## 已完成 (2)",                        startSec: 1.6, cps: 24 },
  { text: "- 写完 prd.md 第 3.2 节 验收标准",    startSec: 2.2, cps: 32 },
  { text: "- recall_agent 12 个用例全过",         startSec: 3.4, cps: 32 },
  { text: "",                                     startSec: 4.4 },
  { text: "## 待办 (2)",                          startSec: 4.5, cps: 24 },
  { text: "- 回李响 3.2 节 的口径问题",           startSec: 5.0, cps: 32 },
  { text: "- 检查 reactor.rs:142 的改动",         startSec: 6.0, cps: 32 },
];

const STATS = [
  { label: "本周累计", value: "23", unit: "件事" },
  { label: "引用来源", value: "8", unit: "处" },
  { label: "节省回顾", value: "47", unit: "分钟" },
];

export const Scene04Next: React.FC<SceneProps> = ({ localFrame }) => {
  const { fps } = useVideoConfig();
  const f = Math.max(0, localFrame);

  const captionOpacity = interpolate(f, [10, 30], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: EASE,
  });

  // sync 状态
  const syncOpacity = interpolate(f, [6.6 * fps, 6.6 * fps + 18], [0, 1], {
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
          today-2026-05-27.md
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
          它替你整理今天发生了什么。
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
            { name: "messages · 群聊「项目验收」", count: 3 },
            { name: "editor · prd.md", count: 5 },
            { name: "git · reactor.rs", count: 2 },
            { name: "shell · cargo test", count: 1 },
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

        {/* 自动同步状态 */}
        <Card
          frame={f}
          appearAt={1.6 * fps}
          width={580}
          style={{
            padding: "20px 26px",
            display: "flex",
            alignItems: "center",
            gap: 14,
          }}
        >
          <div
            style={{
              width: 36,
              height: 36,
              borderRadius: 18,
              background: `${COLORS.ok}1F`,
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
              color: COLORS.ok,
              fontSize: 20,
              fontWeight: 700,
            }}
          >
            ✓
          </div>
          <div style={{ flex: 1 }}>
            <div style={{ ...TYPE.body, fontSize: 18, color: COLORS.ink, fontWeight: 500 }}>
              已同步到 Notion · daily / 2026-05-27
            </div>
            <div
              style={{
                opacity: syncOpacity,
                ...TYPE.small,
                fontSize: 14,
                color: COLORS.inkMute,
                marginTop: 4,
              }}
            >
              下次回到工位前自动重写一次
            </div>
          </div>
        </Card>
      </div>
    </AbsoluteFill>
  );
};
