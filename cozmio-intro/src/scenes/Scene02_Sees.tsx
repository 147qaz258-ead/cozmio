import React from "react";
import { AbsoluteFill, Img, interpolate, staticFile, useVideoConfig } from "remotion";
import { CARD_SHADOW, COLORS, EASE, FONT_FAMILY, MONO_FAMILY, TYPE } from "../theme";
import { StatusDot } from "../components/StatusDot";
import { SceneProps } from "../Composition";

// 场景 02 — 在场
// 左半屏：真实工作截图（Cozmio 桌面端 + 仓库代码 + spec 文档）
// 右半屏：Cozmio 的事实流（用真实 commit hash / 真实文件路径）

const FACT_STREAM: { time: string; text: string; tag: string; tagColor: string; delay: number }[] = [
  { time: "23:11", text: "world-anchor v1 + critique 报告写入",                      tag: "spec",     tagColor: "#1B6FFF", delay: 16 },
  { time: "23:16", text: "feat(world_projector): current.md 物化视图",              tag: "git",      tagColor: "#1F9D55", delay: 30 },
  { time: "23:16", text: "feat(tools): read / grep / glob 三件套",                 tag: "git",      tagColor: "#1F9D55", delay: 50 },
  { time: "23:17", text: "feat(memory_curator): evolution + bootstrap",             tag: "git",      tagColor: "#1F9D55", delay: 66 },
  { time: "23:20", text: "feat(cozmio-intro): 启动 Remotion 视频项目",                tag: "git",      tagColor: "#1F9D55", delay: 86 },
  { time: "00:14", text: "RP-3 archive 18 legacy 模块",                              tag: "refactor", tagColor: "#7C5CFF", delay: 102 },
  { time: "00:33", text: "refactor: 一目录一工具 (Plan-C1)",                          tag: "refactor", tagColor: "#7C5CFF", delay: 122 },
  { time: "00:35", text: "system.md 重写为 Claude Code 11 段框架",                   tag: "prompt",   tagColor: "#FFC04A", delay: 140 },
  { time: "00:35", text: "cargo test -p cozmio --lib --no-run · PASS",              tag: "shell",    tagColor: "#0E0E10", delay: 158 },
];

// 真实截图窗口：保留 macOS 风格标题栏 + 高亮覆盖层
const RealWindow: React.FC<{
  title: string;
  image: string;
  style: React.CSSProperties;
  highlightOpacity?: number;
}> = ({ title, image, style, highlightOpacity = 0 }) => (
  <div
    style={{
      background: COLORS.surface,
      border: `1px solid ${COLORS.hairline}`,
      borderRadius: 12,
      boxShadow: CARD_SHADOW,
      overflow: "hidden",
      position: "absolute",
      ...style,
    }}
  >
    <div
      style={{
        height: 30,
        borderBottom: `1px solid ${COLORS.hairline}`,
        display: "flex",
        alignItems: "center",
        padding: "0 12px",
        gap: 6,
      }}
    >
      <span style={{ width: 9, height: 9, borderRadius: 5, background: "#FF6259" }} />
      <span style={{ width: 9, height: 9, borderRadius: 5, background: "#FFC04A" }} />
      <span style={{ width: 9, height: 9, borderRadius: 5, background: "#28CA42" }} />
      <span
        style={{
          marginLeft: 14,
          fontSize: 12,
          color: COLORS.inkMute,
          fontWeight: 500,
        }}
      >
        {title}
      </span>
    </div>
    <Img
      src={staticFile(`images/${image}`)}
      style={{
        width: "100%",
        height: "calc(100% - 30px)",
        objectFit: "cover",
        objectPosition: "top left",
        display: "block",
      }}
    />
    <div
      style={{
        position: "absolute",
        inset: 0,
        boxShadow: `inset 0 0 0 2px ${COLORS.accent}`,
        opacity: highlightOpacity,
        borderRadius: 12,
        pointerEvents: "none",
      }}
    />
  </div>
);

export const Scene02Sees: React.FC<SceneProps> = ({ localFrame }) => {
  const { fps } = useVideoConfig();
  const f = Math.max(0, localFrame);

  const ramp = (start: number) =>
    interpolate(
      f,
      [start, start + 8, start + 28, start + 40],
      [0, 1, 1, 0],
      { extrapolateLeft: "clamp", extrapolateRight: "clamp", easing: EASE },
    );

  const h1 = ramp(0.3 * fps);
  const h2 = ramp(1.8 * fps);
  const h3 = ramp(3.6 * fps);

  const captionOpacity = interpolate(f, [16, 36], [0, 1], {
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
          left: 80,
          opacity: captionOpacity,
          display: "flex",
          alignItems: "center",
          gap: 12,
        }}
      >
        <StatusDot frame={f} size={6} />
        <span style={{ ...TYPE.bodyStrong, fontSize: 30, color: COLORS.ink }}>
          在你授权下，捕捉关键任务线索。
        </span>
      </div>

      {/* 三个真实工作窗口（左半屏）：Cozmio 桌面端 + 文档 + 代码 */}
      <RealWindow
        title="cozmio · desktop"
        image="asset-04.png"
        highlightOpacity={h1}
        style={{ left: 80, top: 170, width: 480, height: 360 }}
      />
      <RealWindow
        title="docs/superpowers/specs/world-anchor.md"
        image="asset-08.png"
        highlightOpacity={h2}
        style={{ left: 80, top: 560, width: 360, height: 240 }}
      />
      <RealWindow
        title="src-tauri · agent_query_api / tools"
        image="asset-12.png"
        highlightOpacity={h3}
        style={{ left: 470, top: 620, width: 460, height: 240 }}
      />

      {/* 右侧 Cozmio 面板：真实 commit + 文件路径 */}
      <div
        style={{
          position: "absolute",
          right: 80,
          top: 170,
          width: 800,
          height: 690,
          background: COLORS.surface,
          border: `1px solid ${COLORS.hairline}`,
          borderRadius: 14,
          boxShadow: CARD_SHADOW,
          padding: "26px 30px",
          display: "flex",
          flexDirection: "column",
        }}
      >
        <div
          style={{
            display: "flex",
            alignItems: "center",
            gap: 10,
            marginBottom: 18,
            paddingBottom: 14,
            borderBottom: `1px solid ${COLORS.hairline}`,
          }}
        >
          <StatusDot frame={f} size={7} />
          <span
            style={{
              fontSize: 14,
              color: COLORS.ink,
              letterSpacing: 1.4,
              textTransform: "uppercase",
              fontWeight: 600,
            }}
          >
            cozmio · 正在记录
          </span>
          <span style={{ flex: 1 }} />
          <span style={{ fontSize: 11, color: COLORS.inkMute, fontFamily: MONO_FAMILY }}>
            5/27 23:11 → 5/28 00:35
          </span>
        </div>

        <div style={{ display: "flex", flexDirection: "column", gap: 11 }}>
          {FACT_STREAM.map((row) => {
            const opacity = interpolate(f, [row.delay, row.delay + 12], [0, 1], {
              extrapolateLeft: "clamp",
              extrapolateRight: "clamp",
              easing: EASE,
            });
            const lift = interpolate(f, [row.delay, row.delay + 12], [6, 0], {
              extrapolateLeft: "clamp",
              extrapolateRight: "clamp",
              easing: EASE,
            });
            return (
              <div
                key={row.delay}
                style={{
                  opacity,
                  transform: `translateY(${lift}px)`,
                  display: "grid",
                  gridTemplateColumns: "62px 90px 1fr",
                  alignItems: "baseline",
                  gap: 14,
                }}
              >
                <span
                  style={{
                    fontFamily: MONO_FAMILY,
                    fontSize: 14,
                    color: COLORS.inkMute,
                    fontVariantNumeric: "tabular-nums",
                  }}
                >
                  {row.time}
                </span>
                <span
                  style={{
                    fontSize: 11,
                    fontWeight: 600,
                    color: row.tagColor,
                    background: `${row.tagColor}1A`,
                    padding: "2px 8px",
                    borderRadius: 4,
                    textAlign: "center",
                    letterSpacing: 0.5,
                  }}
                >
                  {row.tag}
                </span>
                <span
                  style={{
                    ...TYPE.body,
                    fontSize: 16,
                    color: COLORS.ink,
                    lineHeight: 1.5,
                    fontFamily: MONO_FAMILY,
                  }}
                >
                  {row.text}
                </span>
              </div>
            );
          })}
        </div>
      </div>
    </AbsoluteFill>
  );
};
