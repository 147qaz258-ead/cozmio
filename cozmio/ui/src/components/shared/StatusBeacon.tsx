/**
 * StatusBeacon — 状态指示灯
 *
 * 通用化 legacy 中的 .presence-led 和 .home-online-dot 模式。
 * 根据状态显示不同颜色的发光圆点。
 */

import { type PresenceStatus, presenceDotClass } from "@/lib/presenceModel";

interface StatusBeaconProps {
  status: PresenceStatus | string;
  size?: "sm" | "md" | "lg";
  pulsing?: boolean;
  className?: string;
}

const sizeMap = {
  sm: "h-2.5 w-2.5",
  md: "h-3.5 w-3.5",
  lg: "h-5 w-5",
};

/** 默认需要脉冲的状态 */
const defaultPulsingStatuses = new Set(["working", "attention"]);

export function StatusBeacon({
  status,
  size = "md",
  pulsing,
  className = "",
}: StatusBeaconProps) {
  const shouldPulse =
    pulsing ?? defaultPulsingStatuses.has(status as PresenceStatus);

  return (
    <span
      className={[
        "inline-block rounded-full",
        sizeMap[size],
        presenceDotClass(status),
        shouldPulse ? "animate-pulse" : "",
        className,
      ]
        .filter(Boolean)
        .join(" ")}
      role="status"
      aria-label={status}
    />
  );
}
