import { Easing } from "remotion";

// 中文需要中文字体优先，再回退到 Inter（覆盖英文/数字/标点）。
// 系统中文字体走 fallback 链：苹果 → 微软雅黑 → 思源 → sans-serif。
export const FONT_FAMILY =
  "Inter, -apple-system, BlinkMacSystemFont, 'PingFang SC', 'Hiragino Sans GB', 'Microsoft YaHei', '微软雅黑', 'Source Han Sans SC', 'Noto Sans SC', sans-serif";

// 等宽字体（用于时间戳、命令、文件名）
export const MONO_FAMILY =
  "'JetBrains Mono', 'SF Mono', Menlo, Consolas, ui-monospace, monospace";

// 单一缓动曲线。Apple-style decelerate. 不要 spring/overshoot.
export const EASE = Easing.bezier(0.32, 0.72, 0, 1);

export const COLORS = {
  bg: "#FAFAF8",
  ink: "#0E0E10",
  inkSoft: "#3B3B3B",
  inkMute: "#9A9A98",
  inkFaint: "#C9C8C2",
  hairline: "#E5E4DF",
  surface: "#FFFFFF",
  accent: "#1B6FFF",
  accentSoft: "#1B6FFF14",
  ok: "#1F9D55",
};

export const TYPE = {
  hero: { fontSize: 96, fontWeight: 600, letterSpacing: -2, lineHeight: 1.15 },
  // 中文不要负字距太大，看着挤
  heroCN: { fontSize: 88, fontWeight: 600, letterSpacing: -0.5, lineHeight: 1.2 },
  heroLightCN: { fontSize: 72, fontWeight: 400, letterSpacing: 0, lineHeight: 1.25, color: "#3B3B3B" },
  caption: {
    fontSize: 22,
    fontWeight: 500,
    letterSpacing: 1.6,
    lineHeight: 1,
    textTransform: "uppercase" as const,
  },
  body: { fontSize: 26, fontWeight: 400, letterSpacing: 0, lineHeight: 1.5 },
  bodyStrong: { fontSize: 28, fontWeight: 500, letterSpacing: 0, lineHeight: 1.5 },
  small: { fontSize: 18, fontWeight: 400, letterSpacing: 0, lineHeight: 1.5 },
};

export const CARD_SHADOW =
  "0 1px 2px rgba(15, 15, 20, 0.04), 0 12px 32px rgba(15, 15, 20, 0.06)";
