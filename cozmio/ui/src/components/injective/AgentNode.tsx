/**
 * AgentNode — Single agent circle in the World Territory map.
 *
 * Props:
 *  - name: Agent name (Recall, Curator, Observer)
 *  - role: Agent role label
 *  - active: whether Injective Space is active (changes appearance)
 *  - color: base color theme
 */

import type { ReactElement } from "react";

interface AgentNodeProps {
  readonly name: string;
  readonly role: string;
  readonly active: boolean;
  readonly color: "purple" | "teal" | "coral";
  readonly enrichedRole?: string;
}

const COLOR_MAP = {
  purple: {
    base: "border-lavender-400 bg-lavender-100 text-lavender-900",
    active: "border-lavender-600 bg-lavender-200 text-lavender-900 shadow-[0_0_8px_rgba(126,119,221,0.4)]",
  },
  teal: {
    base: "border-teal-400 bg-teal-100 text-teal-900",
    active: "border-teal-600 bg-teal-200 text-teal-900 shadow-[0_0_8px_rgba(29,158,117,0.4)]",
  },
  coral: {
    base: "border-coral-400 bg-coral-100 text-coral-900",
    active: "border-coral-600 bg-coral-200 text-coral-900 shadow-[0_0_8px_rgba(216,90,48,0.4)]",
  },
} as const;

export function AgentNode({
  name,
  role,
  active,
  color,
  enrichedRole,
}: AgentNodeProps): ReactElement {
  const sizeClass = active ? "h-16 w-16" : "h-12 w-12";
  const colorClass = active
    ? COLOR_MAP[color].active
    : COLOR_MAP[color].base;
  const displayRole = active && enrichedRole ? enrichedRole : role;

  return (
    <div className="flex flex-col items-center gap-1.5">
      <div
        className={`flex items-center justify-center rounded-full border-2 transition-all duration-300 ${sizeClass} ${colorClass}`}
      >
        <span className="text-[11px] font-semibold leading-none">
          {name}
        </span>
      </div>
      <span className="text-xs font-medium text-fg-secondary">
        {displayRole}
      </span>
    </div>
  );
}
