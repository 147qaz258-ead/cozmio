import React from "react";
import { AbsoluteFill, Img, interpolate, staticFile, useVideoConfig } from "remotion";
import { EASE, FONT_FAMILY, TYPE } from "../theme";
import { StatusDot } from "../components/StatusDot";
import { SceneProps } from "../Composition";

// 场景 05 — 收尾
// 背景：Cozmio 桌面端真实截图（asset-13，深色，两个青色光球）
// 前景：品牌字 + 产品定位 + 一句话
//
// 关键处理：
//   - 背景图缩放 1.18x 并下移 110px，让顶部浏览器栏出画
//   - 整体加深色蒙版（80%→0% 横向渐变）保持文字可读
//   - 品牌字用青→白渐变（呼应屏幕里两颗青色眼睛）

export const Scene05Closer: React.FC<SceneProps> = ({ localFrame }) => {
  const { fps } = useVideoConfig();
  const f = Math.max(0, localFrame);

  // 缓慢推镜（背景图轻微 zoom-in）
  const zoom = interpolate(f, [0, 5 * fps], [1.18, 1.24], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: EASE,
  });

  const wordmarkOpacity = interpolate(f, [10, 36], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: EASE,
  });
  const wordmarkLift = interpolate(f, [10, 40], [12, 0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: EASE,
  });

  const positionOpacity = interpolate(f, [1.0 * fps, 1.0 * fps + 22], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: EASE,
  });

  const tagOpacity = interpolate(f, [1.8 * fps, 1.8 * fps + 22], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: EASE,
  });

  const hairlineWidth = interpolate(f, [2.4 * fps, 3.6 * fps], [0, 360], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: EASE,
  });

  return (
    <AbsoluteFill
      style={{
        background: "#06080F",
        fontFamily: FONT_FAMILY,
        overflow: "hidden",
      }}
    >
      {/* 背景：Cozmio 桌面端真截图，下移 + 放大让浏览器栏出画 */}
      <div
        style={{
          position: "absolute",
          inset: 0,
          overflow: "hidden",
        }}
      >
        <Img
          src={staticFile("images/asset-13.png")}
          style={{
            position: "absolute",
            // 下移 110px：把顶部浏览器栏推出画面
            top: -110,
            left: 0,
            width: "100%",
            height: "calc(100% + 110px)",
            objectFit: "cover",
            objectPosition: "center top",
            transform: `scale(${zoom})`,
            transformOrigin: "center center",
          }}
        />
      </div>

      {/* 顶部黑色渐变蒙版（兜底盖住可能漏出的浏览器栏） */}
      <div
        style={{
          position: "absolute",
          top: 0,
          left: 0,
          right: 0,
          height: 80,
          background:
            "linear-gradient(180deg, rgba(6,8,15,1) 0%, rgba(6,8,15,0) 100%)",
        }}
      />

      {/* 左侧深色蒙版，保证文字可读 */}
      <div
        style={{
          position: "absolute",
          inset: 0,
          background:
            "linear-gradient(90deg, rgba(6,8,15,0.94) 0%, rgba(6,8,15,0.78) 30%, rgba(6,8,15,0.0) 58%)",
        }}
      />

      {/* 文字主体 */}
      <div
        style={{
          position: "absolute",
          left: 120,
          top: "50%",
          transform: "translateY(-50%)",
        }}
      >
        {/* 品牌字：青→白渐变（呼应屏幕里两颗青色眼睛） */}
        <div
          style={{
            opacity: wordmarkOpacity,
            transform: `translateY(${wordmarkLift}px)`,
            display: "flex",
            alignItems: "baseline",
            gap: 18,
          }}
        >
          <span
            style={{
              ...TYPE.hero,
              fontSize: 132,
              letterSpacing: -3,
              backgroundImage:
                "linear-gradient(135deg, #C8FFF6 0%, #5CE0FF 35%, #FFFFFF 100%)",
              WebkitBackgroundClip: "text",
              WebkitTextFillColor: "transparent",
              backgroundClip: "text",
              filter: "drop-shadow(0 0 20px rgba(92, 224, 255, 0.18))",
            }}
          >
            cozmio
          </span>
          <span
            style={{
              display: "inline-flex",
              alignItems: "baseline",
              marginBottom: 22,
            }}
          >
            <StatusDot frame={f} size={12} color="#5CE0FF" />
          </span>
        </div>

        <div
          style={{
            marginTop: 32,
            opacity: positionOpacity,
            fontSize: 44,
            fontWeight: 600,
            color: "#FFFFFF",
            letterSpacing: -1,
            lineHeight: 1.2,
          }}
        >
          看见状态，给出下一步。
        </div>

        <div
          style={{
            marginTop: 16,
            opacity: tagOpacity,
            fontSize: 24,
            fontWeight: 400,
            color: "rgba(255, 255, 255, 0.72)",
            lineHeight: 1.5,
          }}
        >
          看见状态，给出下一步。
        </div>

        <div
          style={{
            marginTop: 44,
            width: hairlineWidth,
            height: 1,
            background: "rgba(200, 255, 246, 0.65)",
          }}
        />
      </div>
    </AbsoluteFill>
  );
};
