import type { ReactElement } from "react";
import type { WorkstationForm } from "./workstationActivity";

interface WorkstationRigProps {
  form: WorkstationForm;
  hasAgent: boolean;
  agentColor: string;
  active: boolean;
}

function ScreenContent({ form }: { form: WorkstationForm }): ReactElement {
  if (form === "browser") {
    return (
      <g>
        <rect x="71" y="27" width="38" height="20" rx="1" fill="#f8fafc" />
        <rect x="73" y="30" width="34" height="3" rx="1.5" fill="#dbeafe" />
        <rect className="rig-flow-line" x="75" y="36" width="24" height="2" rx="1" fill="#60a5fa" />
        <rect x="75" y="41" width="30" height="2" rx="1" fill="#cbd5e1" />
      </g>
    );
  }

  if (form === "code") {
    return (
      <g>
        <rect x="71" y="27" width="38" height="20" rx="1" fill="#111827" />
        <rect x="74" y="30" width="10" height="1.6" fill="#c084fc" />
        <rect className="rig-flow-line" x="87" y="30" width="17" height="1.6" fill="#60a5fa" />
        <rect x="74" y="34" width="26" height="1.6" fill="#34d399" />
        <rect x="74" y="38" width="18" height="1.6" fill="#fbbf24" />
        <rect className="rig-cursor" x="97" y="37" width="1.4" height="6" fill="#93c5fd" />
      </g>
    );
  }

  if (form === "design") {
    return (
      <g>
        <rect x="71" y="27" width="38" height="20" rx="1" fill="#fafafa" />
        <rect x="73" y="29" width="8" height="16" fill="#e5e7eb" />
        <rect x="85" y="31" width="16" height="8" rx="2" fill="#c4b5fd" />
        <circle cx="88" cy="43" r="1.7" fill="#8b5cf6" />
        <circle cx="95" cy="43" r="1.7" fill="#06b6d4" />
        <circle cx="102" cy="43" r="1.7" fill="#10b981" />
      </g>
    );
  }

  if (form === "file") {
    return (
      <g>
        <rect x="71" y="27" width="38" height="20" rx="1" fill="#fefce8" />
        <path d="M75 36 h10 l2 -4 h11 v10 h-23z" fill="#fbbf24" />
        <path className="rig-flow-line" d="M80 31 h18 M80 44 h22" stroke="#64748b" strokeWidth="1.5" strokeLinecap="round" />
      </g>
    );
  }

  if (form === "terminal") {
    return (
      <g>
        <rect x="71" y="27" width="38" height="20" rx="1" fill="#0f172a" />
        <rect x="74" y="30" width="8" height="1.6" fill="#22c55e" />
        <rect className="rig-flow-line" x="85" y="30" width="19" height="1.6" fill="#e2e8f0" />
        <rect x="74" y="35" width="30" height="1.6" fill="#38bdf8" />
        <rect x="74" y="40" width="16" height="1.6" fill="#facc15" />
      </g>
    );
  }

  return (
    <g>
      <rect x="71" y="27" width="38" height="20" rx="1" fill="#ffffff" />
      <rect x="76" y="31" width="20" height="2" rx="1" fill="#334155" />
      <rect className="rig-flow-line" x="76" y="36" width="27" height="1.6" rx=".8" fill="#cbd5e1" />
      <rect x="76" y="40" width="22" height="1.6" rx=".8" fill="#cbd5e1" />
    </g>
  );
}

function AgentFigure({ color, active }: { color: string; active: boolean }): ReactElement {
  return (
    <g className={active ? "rig-agent rig-agent-active" : "rig-agent"} transform="translate(0 15)">
      <ellipse cx="90" cy="112" rx="18" ry="5" fill="rgba(15,23,42,0.14)" />
      <line x1="90" y1="102" x2="90" y2="110" stroke="#64748b" strokeWidth="3" />
      <ellipse cx="90" cy="98" rx="14" ry="5" fill="#f8fafc" stroke="#dce2e8" strokeWidth="1.5" />
      <path d="M82 96 Q80 82 90 82 Q100 82 98 96 Z" fill="#f8fafc" stroke="#dce2e8" />
      <ellipse cx="90" cy="80" rx="15" ry="11" fill="#111827" />
      <path d="M78 82 Q80 72 88 72" stroke="#111827" strokeWidth="5.5" strokeLinecap="round" fill="none" />
      <path d="M102 82 Q100 72 92 72" stroke="#111827" strokeWidth="5.5" strokeLinecap="round" fill="none" />
      <ellipse cx="90" cy="69" rx="11" ry="3.5" fill={color} />
      <rect x="85" y="56" width="10" height="12" fill="#111827" />
      <circle cx="90" cy="51" r="10" fill="#111827" />
      <circle cx="86" cy="49" r="2.4" fill="#ffffff" />
      <circle cx="94" cy="49" r="2.4" fill="#ffffff" />
      <polygon points="83,44 86,28 90,44" fill="#111827" />
      <polygon points="97,44 94,28 90,44" fill="#111827" />
    </g>
  );
}

export function WorkstationRig({ form, hasAgent, agentColor, active }: WorkstationRigProps): ReactElement {
  return (
    <svg className="workstation-rig" viewBox="0 0 180 150" role="img" aria-label={`${form} workstation`}>
      <ellipse cx="45" cy="115" rx="10" ry="3.5" fill="rgba(15,23,42,0.06)" />
      <ellipse cx="135" cy="115" rx="10" ry="3.5" fill="rgba(15,23,42,0.06)" />
      <ellipse cx="90" cy="110" rx="45" ry="12" fill={agentColor} opacity={active ? 0.13 : 0.05} />

      <g className="rig-cabinet">
        <polygon points="105,82 135,70 145,74 115,86" fill="#cbd5e1" />
        <polygon points="105,86 115,90 115,115 105,111" fill="#f1f5f9" />
        <polygon points="115,90 135,82 135,107 115,115" fill="#e2e8f0" stroke="#cbd5e1" strokeWidth="0.5" />
        <line x1="108" y1="96" x2="112" y2="98" stroke="#94a3b8" strokeWidth="1.4" strokeLinecap="round" />
        <line x1="108" y1="105" x2="112" y2="107" stroke="#94a3b8" strokeWidth="1.4" strokeLinecap="round" />
      </g>

      <line x1="55" y1="65" x2="55" y2="100" stroke="#94a3b8" strokeWidth="3" strokeLinecap="round" />
      <line x1="125" y1="65" x2="125" y2="100" stroke="#94a3b8" strokeWidth="3" strokeLinecap="round" />
      <line x1="45" y1="80" x2="45" y2="115" stroke="#cbd5e1" strokeWidth="3.5" strokeLinecap="round" />
      <line x1="135" y1="80" x2="135" y2="115" stroke="#cbd5e1" strokeWidth="3.5" strokeLinecap="round" />

      <polygon points="35,74 90,96 90,100 35,78" fill="#e2e8f0" />
      <polygon points="90,96 145,74 145,78 90,100" fill="#cbd5e1" />
      <polygon points="90,56 145,74 90,96 35,74" fill="#ffffff" stroke="#e2e8f0" strokeWidth="1.5" />

      <polygon points="112,48 122,44 128,46 118,50" fill="#94a3b8" />
      <polygon points="112,50 118,52 118,68 112,66" fill="#f8fafc" />
      <polygon points="118,52 128,48 128,64 118,68" fill="#cbd5e1" />
      <circle cx="115" cy="55" r="1.2" fill={active ? agentColor : "#94a3b8"} />

      <polygon points="85,68 95,64 98,65 88,69" fill="#94a3b8" />
      <line x1="90" y1="66" x2="90" y2="52" stroke="#64748b" strokeWidth="3.5" strokeLinecap="round" />
      <rect x="68" y="24" width="44" height="26" fill="#1e293b" rx="2" />
      <rect x="70" y="26" width="40" height="22" fill="#111827" rx="1" />
      <ScreenContent form={form} />

      {hasAgent && <AgentFigure color={agentColor} active={active} />}
    </svg>
  );
}
