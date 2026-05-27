import React from "react";
import { AbsoluteFill, interpolate, useVideoConfig } from "remotion";
import { CARD_SHADOW, COLORS, EASE, FONT_FAMILY, MONO_FAMILY, TYPE } from "../theme";
import { StatusDot } from "../components/StatusDot";
import { SceneProps } from "../Composition";

// 场景 01 — 痛点：散落的"今天我都做了什么"
//
// 左边大字痛点。右边一片散落的桌面碎片：通知 / 截图 / IM 消息 / 终端片段，
// 让人感受到"信息四处都是、但拼不起来"。

const SnippetCard: React.FC<{
  appearAt: number;
  frame: number;
  fps: number;
  rotate?: number;
  width: number;
  style: React.CSSProperties;
  children: React.ReactNode;
}> = ({ appearAt, frame, fps, rotate = 0, width, style, children }) => {
  const opacity = interpolate(
    frame,
    [appearAt, appearAt + 18],
    [0, 1],
    { extrapolateLeft: "clamp", extrapolateRight: "clamp", easing: EASE },
  );
  const lift = interpolate(
    frame,
    [appearAt, appearAt + 18],
    [10, 0],
    { extrapolateLeft: "clamp", extrapolateRight: "clamp", easing: EASE },
  );
  return (
    <div
      style={{
        position: "absolute",
        opacity,
        transform: `translateY(${lift}px) rotate(${rotate}deg)`,
        background: COLORS.surface,
        border: `1px solid ${COLORS.hairline}`,
        borderRadius: 12,
        boxShadow: CARD_SHADOW,
        width,
        padding: "14px 18px",
        fontFamily: FONT_FAMILY,
        ...style,
      }}
    >
      {children}
    </div>
  );
};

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
          今天，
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
          切了几个窗口，跑了几次测试，
          <br />
          回了几条消息——
          <br />
          完成了什么、卡在哪、下一步呢？
        </div>
      </div>

      {/* 右侧散落的桌面碎片：让人感觉信息散得到处都是 */}
      <SnippetCard
        appearAt={0.6 * fps}
        frame={f}
        fps={fps}
        rotate={-2}
        width={340}
        style={{ left: 1080, top: 140 }}
      >
        <div style={{ ...TYPE.small, color: COLORS.inkMute, marginBottom: 6 }}>
          messages · 群聊「项目验收」
        </div>
        <div style={{ ...TYPE.body, fontSize: 18, color: COLORS.ink, lineHeight: 1.5 }}>
          @你 3.2 这块怎么验收？
          <br />
          下午要给客户演示
        </div>
        <div style={{ marginTop: 8, ...TYPE.small, color: COLORS.accent }}>
          1 条未读
        </div>
      </SnippetCard>

      <SnippetCard
        appearAt={0.9 * fps}
        frame={f}
        fps={fps}
        rotate={1.5}
        width={380}
        style={{ left: 1490, top: 200 }}
      >
        <div style={{ ...TYPE.small, color: COLORS.inkMute, marginBottom: 6 }}>
          terminal · cargo test
        </div>
        <div
          style={{
            fontFamily: MONO_FAMILY,
            fontSize: 14,
            color: COLORS.inkSoft,
            lineHeight: 1.6,
          }}
        >
          $ cargo test recall_agent
          <br />
          <span style={{ color: COLORS.inkMute }}>running 12 tests</span>
          <br />
          <span style={{ color: COLORS.ok }}>test result: ok. 12 passed</span>
        </div>
      </SnippetCard>

      <SnippetCard
        appearAt={1.2 * fps}
        frame={f}
        fps={fps}
        rotate={-1}
        width={360}
        style={{ left: 1100, top: 470 }}
      >
        <div style={{ ...TYPE.small, color: COLORS.inkMute, marginBottom: 6 }}>
          editor · prd.md
        </div>
        <div style={{ fontSize: 16, fontWeight: 600, color: COLORS.ink, marginBottom: 8 }}>
          3.2 验收标准
        </div>
        <div style={{ fontSize: 13, color: COLORS.inkSoft, lineHeight: 1.6 }}>
          一、recall_agent 必须能从一句话出发，
          <br />
          调用 4 个工具，给出带 [frame_id] 的引用…
        </div>
      </SnippetCard>

      <SnippetCard
        appearAt={1.5 * fps}
        frame={f}
        fps={fps}
        rotate={2}
        width={300}
        style={{ left: 1530, top: 540 }}
      >
        <div style={{ ...TYPE.small, color: COLORS.inkMute, marginBottom: 6 }}>
          calendar · 14:00
        </div>
        <div style={{ ...TYPE.body, fontSize: 17, color: COLORS.ink }}>
          客户演示
        </div>
        <div style={{ ...TYPE.small, color: COLORS.inkMute, marginTop: 6 }}>
          还有 3 小时
        </div>
      </SnippetCard>

      <SnippetCard
        appearAt={1.8 * fps}
        frame={f}
        fps={fps}
        rotate={-1.5}
        width={310}
        style={{ left: 1240, top: 760 }}
      >
        <div style={{ ...TYPE.small, color: COLORS.inkMute, marginBottom: 6 }}>
          browser · github
        </div>
        <div
          style={{
            fontFamily: MONO_FAMILY,
            fontSize: 13,
            color: COLORS.inkSoft,
            lineHeight: 1.5,
          }}
        >
          reactor.rs +18 -7
          <br />
          <span style={{ color: COLORS.accent }}>commit a1f9c2d</span>
        </div>
      </SnippetCard>

      <SnippetCard
        appearAt={2.0 * fps}
        frame={f}
        fps={fps}
        rotate={1}
        width={240}
        style={{ left: 1600, top: 820 }}
      >
        <div style={{ ...TYPE.small, color: COLORS.inkMute, marginBottom: 4 }}>
          notes
        </div>
        <div style={{ fontSize: 15, color: COLORS.ink, lineHeight: 1.5 }}>
          记得改 3.2 节 的口径
        </div>
      </SnippetCard>
    </AbsoluteFill>
  );
};
