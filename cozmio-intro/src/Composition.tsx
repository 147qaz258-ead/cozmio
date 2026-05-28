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
import { Scene03bDetect } from "./scenes/Scene03b_Detect";
import { Scene03cSuggest } from "./scenes/Scene03c_Suggest";
import { Scene04Next } from "./scenes/Scene04_Next";
import { Scene05Closer } from "./scenes/Scene05_Closer";
import { COLORS, EASE } from "./theme";

// 1920 x 1080 @ 30fps. 40 秒。
// 一条横向长画布。摄像机在场景之间慢慢横移。
// 每个场景拿到自己的 localFrame（global - dwellStart），所以内部动画
// 在镜头到达时才开始。

export const PANEL_W = 1920;
export const PANEL_H = 1080;

// 时间轴（帧 @ 30fps）。
//   S1   0    ─ 120     (4.0s)  痛点
//   pan  120 ─ 138
//   S2   138 ─ 318     (6.0s)  在场
//   pan  318 ─ 336
//   S3b  336 ─ 546     (7.0s)  状态识别
//   pan  546 ─ 564
//   S3c  564 ─ 774     (7.0s)  主动建议
//   pan  774 ─ 792
//   S4   792 ─ 1032    (8.0s)  下一步
//   pan  1032 ─ 1050
//   S5   1050 ─ 1200   (5.0s)  收尾
const PAN = 18; // 0.6s pan
const DWELL_STARTS = [0, 138, 336, 564, 792, 1050];
const PAN_STARTS = [120, 318, 546, 774, 1032];
const PAN_ENDS = PAN_STARTS.map((s) => s + PAN);

export const TOTAL_DURATION = 1200;

const buildCameraKeyframes = () => {
  const pairs: [number, number][] = [];
  for (let i = 0; i < 6; i++) {
    pairs.push([DWELL_STARTS[i], -i * PANEL_W]);
    if (i < 5) {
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
  Scene03bDetect,
  Scene03cSuggest,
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
      {/* Ambient pad，本地合成（见 scripts/make-music.ps1）。
          pad 自身已经 mean ~ -14 dB / max ~ -4 dB，不再过度衰减。 */}
      <Audio src={staticFile("audio/pad.mp3")} volume={1.0} />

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
