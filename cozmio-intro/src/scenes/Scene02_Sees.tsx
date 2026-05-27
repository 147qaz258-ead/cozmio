import React from "react";
import { AbsoluteFill, interpolate, useVideoConfig } from "remotion";
import { CARD_SHADOW, COLORS, EASE, FONT_FAMILY, MONO_FAMILY, TYPE } from "../theme";
import { StatusDot } from "../components/StatusDot";
import { SmartImage } from "../components/SmartImage";
import { SceneProps } from "../Composition";

// 场景 02 — 在场
// 左半屏：用户的真实工作（3 个窗口，注意力点依次落到每个上）
// 右半屏：Cozmio 的事实流（带时间戳 + 来源标签 + 高亮变化）
//
// 真实图片支持：
//   public/images/scene02-window-editor.png   → 替换编辑器窗口
//   public/images/scene02-window-messages.png → 替换消息窗口
//   public/images/scene02-window-terminal.png → 替换终端窗口
//   public/images/scene02-cozmio-panel.png    → 替换右侧整张面板

const FACT_STREAM: { time: string; text: string; tag: string; tagColor: string; delay: number }[] = [
  { time: "10:14", text: "打开 prd.md",                       tag: "editor",   tagColor: "#1B6FFF", delay: 16 },
  { time: "10:16", text: "滚动到 3.2 节 验收标准",            tag: "editor",   tagColor: "#1B6FFF", delay: 30 },
  { time: "10:18", text: "切到 messages",                     tag: "system",   tagColor: "#9A9A98", delay: 50 },
  { time: "10:19", text: "1 条未读：『3.2 怎么验收？』",      tag: "messages", tagColor: "#7C5CFF", delay: 66 },
  { time: "10:20", text: "切到 browser",                      tag: "system",   tagColor: "#9A9A98", delay: 86 },
  { time: "10:20", text: "github.com/cozmio/recall_agent",   tag: "browser",  tagColor: "#1F9D55", delay: 102 },
  { time: "10:21", text: "切到 terminal",                     tag: "system",   tagColor: "#9A9A98", delay: 122 },
  { time: "10:22", text: "$ cargo test recall_agent",        tag: "shell",    tagColor: "#0E0E10", delay: 140 },
  { time: "10:22", text: "12 passed · 全过",                  tag: "shell",    tagColor: "#1F9D55", delay: 158 },
];

const Window: React.FC<{
  title: string;
  body: React.ReactNode;
  style?: React.CSSProperties;
  highlightOpacity?: number;
}> = ({ title, body, style, highlightOpacity = 0 }) => (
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
    {body}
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

// 真实代码风格的 mock body
const editorBody = (
  <div style={{ padding: "16px 18px" }}>
    <div style={{ fontSize: 13, fontWeight: 600, color: COLORS.ink, marginBottom: 14 }}>
      3.2 节 · 验收标准
    </div>
    <div style={{ fontSize: 12, color: COLORS.inkSoft, lineHeight: 1.65 }}>
      1. recall_agent 必须能从一句话出发，调用 4 个工具，
      <br />
      给出引用 [frame_id:.../segment_id:...] 的答案。
      <br />
      <br />
      2. memory_curator 必须因用户使用而触发飞轮：
      <br />
      trace tokens 累积 / thumbs_down / md 超大。
      <br />
      <br />
      3. consumption.jsonl 必须有 round-trip 证据：
    </div>
    <div
      style={{
        marginTop: 8,
        fontSize: 12,
        color: COLORS.ink,
        background: COLORS.accentSoft,
        padding: "6px 10px",
        borderRadius: 6,
        borderLeft: `3px solid ${COLORS.accent}`,
      }}
    >
      Curator 写的某条 md 后续被 Recall 命中…
    </div>
  </div>
);

const messagesBody = (
  <div style={{ padding: "14px 16px" }}>
    {/* 一条对话 */}
    <div style={{ display: "flex", gap: 10, marginBottom: 10 }}>
      <div style={{
        width: 28, height: 28, borderRadius: 14, background: "#FFE0B2",
        display: "flex", alignItems: "center", justifyContent: "center",
        fontSize: 12, fontWeight: 600, color: "#8C5A00",
      }}>李</div>
      <div style={{ flex: 1 }}>
        <div style={{ fontSize: 11, color: COLORS.inkMute, marginBottom: 2 }}>
          李响 · 10:19
        </div>
        <div style={{
          background: "#F2F2EE", padding: "6px 10px", borderRadius: 8,
          fontSize: 12, color: COLORS.ink, lineHeight: 1.5,
        }}>
          3.2 这块怎么验收？我下午要给客户演示
        </div>
      </div>
    </div>
    <div style={{ display: "flex", gap: 10 }}>
      <div style={{
        width: 28, height: 28, borderRadius: 14, background: "#D4E6FF",
        display: "flex", alignItems: "center", justifyContent: "center",
        fontSize: 12, fontWeight: 600, color: "#1B6FFF",
      }}>李</div>
      <div style={{ flex: 1 }}>
        <div style={{
          background: "#F2F2EE", padding: "6px 10px", borderRadius: 8,
          fontSize: 12, color: COLORS.ink, lineHeight: 1.5,
        }}>
          标准在哪？群里还是文档？
        </div>
        <div style={{ marginTop: 6, fontSize: 10, color: COLORS.accent }}>
          1 条未读
        </div>
      </div>
    </div>
  </div>
);

const terminalBody = (
  <div
    style={{
      padding: "14px 16px",
      fontFamily: MONO_FAMILY,
      fontSize: 12,
      lineHeight: 1.65,
    }}
  >
    <div style={{ color: COLORS.ink }}>
      $ cargo test recall_agent
    </div>
    <div style={{ color: COLORS.inkMute }}>
      Compiling cozmio v0.1.0
    </div>
    <div style={{ color: COLORS.inkMute }}>
      Finished test [unoptimized + debuginfo]
    </div>
    <div style={{ color: COLORS.inkMute }}>
      Running tests/recall_agent.rs
    </div>
    <div style={{ color: COLORS.inkMute, marginTop: 4 }}>
      running 12 tests
    </div>
    <div style={{ color: COLORS.ok }}>
      test result: <b>ok</b>. 12 passed; 0 failed
    </div>
    <div style={{ marginTop: 8, color: COLORS.ink }}>
      $ <span style={{ background: COLORS.ink, color: COLORS.bg, padding: "0 2px" }}>_</span>
    </div>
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

  // 右侧面板的 mock fallback
  const cozmioPanelFallback = (
    <div
      style={{
        height: "100%",
        background: COLORS.surface,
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
        <span style={{ fontSize: 11, color: COLORS.inkMute }}>今天 · 10:14 — 现在</span>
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
                gridTemplateColumns: "62px 80px 1fr",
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
              <span style={{ ...TYPE.body, fontSize: 17, color: COLORS.ink, lineHeight: 1.5 }}>
                {row.text}
              </span>
            </div>
          );
        })}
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
          一直在你这边——记下每一个动作。
        </span>
      </div>

      {/* 三个用户窗口（左半屏） */}
      <SmartImage
        filename="scene02-window-editor.png"
        containerStyle={{
          position: "absolute",
          left: 80,
          top: 170,
          width: 480,
          height: 360,
          borderRadius: 12,
          border: `1px solid ${COLORS.hairline}`,
          boxShadow: CARD_SHADOW,
        }}
        fallback={
          <Window
            title="editor — prd.md"
            highlightOpacity={h1}
            style={{ left: 0, top: 0, width: 480, height: 360, position: "relative" }}
            body={editorBody}
          />
        }
      />
      <SmartImage
        filename="scene02-window-messages.png"
        containerStyle={{
          position: "absolute",
          left: 80,
          top: 560,
          width: 360,
          height: 240,
          borderRadius: 12,
          border: `1px solid ${COLORS.hairline}`,
          boxShadow: CARD_SHADOW,
        }}
        fallback={
          <Window
            title="messages"
            highlightOpacity={h2}
            style={{ left: 0, top: 0, width: 360, height: 240, position: "relative" }}
            body={messagesBody}
          />
        }
      />
      <SmartImage
        filename="scene02-window-terminal.png"
        containerStyle={{
          position: "absolute",
          left: 470,
          top: 620,
          width: 460,
          height: 240,
          borderRadius: 12,
          border: `1px solid ${COLORS.hairline}`,
          boxShadow: CARD_SHADOW,
        }}
        fallback={
          <Window
            title="terminal"
            highlightOpacity={h3}
            style={{ left: 0, top: 0, width: 460, height: 240, position: "relative" }}
            body={terminalBody}
          />
        }
      />

      {/* 右侧 Cozmio 面板 */}
      <SmartImage
        filename="scene02-cozmio-panel.png"
        containerStyle={{
          position: "absolute",
          right: 80,
          top: 170,
          width: 800,
          height: 690,
          background: COLORS.surface,
          border: `1px solid ${COLORS.hairline}`,
          borderRadius: 14,
          boxShadow: CARD_SHADOW,
        }}
        fallback={cozmioPanelFallback}
      />
    </AbsoluteFill>
  );
};
