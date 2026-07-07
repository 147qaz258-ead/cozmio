/**
 * BrandMark — Cozmio 品牌 SVG Logo
 *
 * 从 BrandMark.js 移植为 React 组件。
 * 深色圆角矩形 + 青色弧线 + 金色圆点 + 白色/青色装饰点。
 */

interface BrandMarkProps {
  size?: number;
  className?: string;
}

export function BrandMark({ size = 64, className }: BrandMarkProps) {
  const dimension = Number.isFinite(size) && size > 0 ? size : 64;

  return (
    <svg
      width={dimension}
      height={dimension}
      viewBox="0 0 64 64"
      aria-hidden="true"
      focusable="false"
      className={className}
    >
      <rect x="4" y="4" width="56" height="56" rx="16" fill="#152033" />
      <path
        d="M44.5 18.5C40.7 16.2 36.4 15 31.8 15C22.4 15 15 22.4 15 31.8C15 41.2 22.4 48.6 31.8 48.6C36.5 48.6 40.9 47.1 44.5 44.5"
        fill="none"
        stroke="#63d9e8"
        strokeWidth="5"
        strokeLinecap="round"
      />
      <path
        d="M42.3 21.1C44.7 22.4 46.7 24.5 48.2 27"
        fill="none"
        stroke="#f2c86b"
        strokeWidth="3.2"
        strokeLinecap="round"
        opacity="0.9"
      />
      <circle cx="45" cy="20.5" r="4.2" fill="#f2b35d" />
      <circle cx="23" cy="42" r="2.8" fill="#f8fbff" opacity="0.96" />
      <circle cx="18.5" cy="23" r="1.6" fill="#8fdcf0" opacity="0.75" />
    </svg>
  );
}
