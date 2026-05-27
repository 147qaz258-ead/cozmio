import "./index.css";
import "./font";
import { Composition } from "remotion";
import { CozmioIntro, PANEL_W, PANEL_H, TOTAL_DURATION } from "./Composition";

export const RemotionRoot: React.FC = () => {
  return (
    <>
      <Composition
        id="CozmioIntro"
        component={CozmioIntro}
        durationInFrames={TOTAL_DURATION}
        fps={30}
        width={PANEL_W}
        height={PANEL_H}
      />
    </>
  );
};
