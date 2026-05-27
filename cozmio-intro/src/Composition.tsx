import React from "react";
import {
  AbsoluteFill,
  Audio,
  interpolate,
  staticFile,
  useCurrentFrame,
} from "remotion";
import { Scene01Premise } from "./scenes/Scene01_Premise";
import { Scene02Sees } from "./scenes/Scene02_Sees";
import { Scene03Remembers } from "./scenes/Scene03_Remembers";
import { Scene04Next } from "./scenes/Scene04_Next";
import { Scene05Closer } from "./scenes/Scene05_Closer";
import { COLORS, EASE } from "./theme";

// 1920 x 1080 @ 30fps. 32.4 秒。
// 一条横向长画布。摄像机在场景之间慢慢横移。
// 每个场景拿到自己的 localFrame（global - dwellStart），所以内部动画
// 在镜头到达时才开始。

export const PANEL_W = 1920;
export const PANEL_H = 1080;

// 时间轴（帧 @ 30fps）。
//   S1 0    ─ 150     (5.0s)  痛点
//   pan 150 ─ 168
//   S2 168 ─ 348     (6.0s)  在场
//   pan 348 ─ 366
//   S3 366 ─ 546     (6.0s)  恢复现场
//   pan 546 ─ 564
//   S4 564 ─ 804     (8.0s)  主动整理
//   pan 804 ─ 822
//   S5 822 ─ 972     (5.0s)  收尾
const PAN = 18; // 0.6s pan
const DWELL_STARTS = [0, 168, 366, 564, 822];
const PAN_STARTS = [150, 348, 546, 804];
const PAN_ENDS = PAN_STARTS.map((s) => s + PAN);

export const TOTAL_DURATION = 972;

const buildCameraKeyframes = () => {
  const pairs: [number, number][] = [];
  for (let i = 0; i < 5; i++) {
    pairs.push([DWELL_STARTS[i], -i * PANEL_W]);
    if (i < 4) {
      pairs.push([PAN_STARTS[i], -i * PANEL_W]);
      pairs.push([PAN_ENDS[i], -(i + 1) * PANEL_W]);
    }
  }
  const seen = new Set<number>();
  const dedup = pairs.filter(([fr]) => {
    if (seen.has(fr)) return false;
    seen.add(fr);
    return true;
  });
  return {
    fs: dedup.map((p) => p[0]),
    xs: dedup.map((p) => p[1]),
  };
};

const { fs: CAM_FRAMES, xs: CAM_XS } = buildCameraKeyframes();

const SCENES = [
  Scene01Premise,
  Scene02Sees,
  Scene03Remembers,
  Scene04Next,
  Scene05Closer,
];

export type SceneProps = { localFrame: number };

export const CozmioIntro: React.FC = () => {
  const frame = useCurrentFrame();

  const cameraX = interpolate(frame, CAM_FRAMES, CAM_XS, {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: EASE,
  });

  return (
    <AbsoluteFill style={{ background: COLORS.bg, overflow: "hidden" }}>
      {/* Ambient pad，本地合成的（见 scripts/make-music.ps1）。
          音量降到 0.55；pad 本身已经做了 fade in/out。 */}
      <Audio src={staticFile("audio/pad.mp3")} volume={1} />

      <div
        style={{
          position: "absolute",
          left: 0,
          top: 0,
          width: PANEL_W * SCENES.length,
          height: PANEL_H,
          transform: `translateX(${cameraX}px)`,
          willChange: "transform",
        }}
      >
        {SCENES.map((Scene, i) => {
          const localFrame = frame - DWELL_STARTS[i];
          return (
            <div
              key={i}
              style={{
                position: "absolute",
                left: i * PANEL_W,
                top: 0,
                width: PANEL_W,
                height: PANEL_H,
              }}
            >
              <Scene localFrame={localFrame} />
            </div>
          );
        })}
      </div>

      {/* 视口固定的细线框 */}
      <div
        style={{
          position: "absolute",
          top: 0,
          left: 0,
          right: 0,
          height: 1,
          background: COLORS.hairline,
        }}
      />
      <div
        style={{
          position: "absolute",
          bottom: 0,
          left: 0,
          right: 0,
          height: 1,
          background: COLORS.hairline,
        }}
      />
    </AbsoluteFill>
  );
};
