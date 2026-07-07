import type { ReactElement } from "react";
import type { WorkstationForm } from "./workstationActivity";
import "./pixel-agent.css";
import "./pixel-workstation.css";

interface PixelWorkstationRigProps {
  form: WorkstationForm;
  hasAgent: boolean;
  agentColor: string;
  active: boolean;
}

const FORM_LABELS: Record<WorkstationForm, string> = {
  browser: "browser",
  code: "code",
  design: "design",
  file: "file",
  terminal: "terminal",
  docs: "docs",
};

function PixelScreen({ form }: { form: WorkstationForm }): ReactElement {
  return (
    <div className={`pixel-screen pixel-screen-${form}`} aria-hidden="true">
      <span className="pixel-screen-bar pixel-screen-bar-a" />
      <span className="pixel-screen-bar pixel-screen-bar-b" />
      <span className="pixel-screen-bar pixel-screen-bar-c" />
      <span className="pixel-screen-cursor" />
      <span className="pixel-screen-token" />
    </div>
  );
}

function PixelProps({ form }: { form: WorkstationForm }): ReactElement {
  return (
    <div className={`pixel-props pixel-props-${form}`} aria-hidden="true">
      <span className="pixel-prop pixel-prop-a" />
      <span className="pixel-prop pixel-prop-b" />
      <span className="pixel-prop pixel-prop-c" />
    </div>
  );
}

function PixelAgent({
  color,
  active,
}: {
  color: string;
  active: boolean;
}): ReactElement {
  return (
    <div
      className={active ? "pixel-agent pixel-agent-active" : "pixel-agent"}
      style={{ "--agent-color": color } as React.CSSProperties}
      aria-hidden="true"
    >
      <span className="pixel-agent-shadow" />
      <span className="pixel-agent-foot pixel-agent-foot-left" />
      <span className="pixel-agent-foot pixel-agent-foot-right" />
      <span className="pixel-agent-body" />
      <span className="pixel-agent-belly" />
      <span className="pixel-agent-wing pixel-agent-wing-left" />
      <span className="pixel-agent-wing pixel-agent-wing-right" />
      <span className="pixel-agent-head" />
      <span className="pixel-agent-ear pixel-agent-ear-left" />
      <span className="pixel-agent-ear pixel-agent-ear-right" />
      <span className="pixel-agent-eye pixel-agent-eye-left" />
      <span className="pixel-agent-eye pixel-agent-eye-right" />
      <span className="pixel-agent-beak" />
    </div>
  );
}

export function PixelWorkstationRig({
  form,
  hasAgent,
  agentColor,
  active,
}: PixelWorkstationRigProps): ReactElement {
  return (
    <div
      className={`pixel-rig pixel-rig-${form} ${active ? "pixel-rig-active" : ""}`}
      role="img"
      aria-label={`${FORM_LABELS[form]} animated pixel workstation`}
    >
      <div className="pixel-platform" aria-hidden="true">
        <span className="pixel-platform-top" />
        <span className="pixel-platform-front" />
        <span className="pixel-platform-side" />
        <span className="pixel-path-pulse pixel-path-pulse-a" />
        <span className="pixel-path-pulse pixel-path-pulse-b" />
      </div>
      <div className="pixel-desk" aria-hidden="true">
        <span className="pixel-desk-top" />
        <span className="pixel-desk-left" />
        <span className="pixel-desk-right" />
      </div>
      <div className="pixel-monitor" aria-hidden="true">
        <span className="pixel-monitor-stand" />
        <span className="pixel-monitor-frame">
          <PixelScreen form={form} />
        </span>
      </div>
      <PixelProps form={form} />
      {hasAgent && <PixelAgent color={agentColor} active={active} />}
    </div>
  );
}
