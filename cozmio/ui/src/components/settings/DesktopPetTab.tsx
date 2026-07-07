import { Bot, MessageCircle, Pin, RotateCcw } from "lucide-react";
import type { ReactNode } from "react";
import type { DesktopPetSettings } from "./desktopPetSettings";

interface DesktopPetTabProps {
  readonly value: DesktopPetSettings;
  readonly onChange: (value: DesktopPetSettings) => void;
  readonly onResetPosition: () => void;
  readonly resetDisabled: boolean;
}

export function DesktopPetTab({
  value,
  onChange,
  onResetPosition,
  resetDisabled,
}: DesktopPetTabProps) {
  function update(patch: Partial<DesktopPetSettings>): void {
    onChange({ ...value, ...patch });
  }

  return (
    <div className="mx-auto max-w-5xl space-y-5">
      <section className="grid gap-3 lg:grid-cols-[1fr_1fr]">
        <ToggleRow
          icon={<Bot className="h-4 w-4" />}
          title="启用桌宠"
          detail="Cozmio 像素伙伴"
          checked={value.enabled}
          onChange={(checked) => update({ enabled: checked })}
        />
        <ToggleRow
          icon={<Pin className="h-4 w-4" />}
          title="启动时显示"
          detail="随主程序打开"
          checked={value.launch_on_startup}
          onChange={(checked) => update({ launch_on_startup: checked })}
        />
        <ToggleRow
          icon={<Pin className="h-4 w-4" />}
          title="窗口置顶"
          detail="保持在桌面前方"
          checked={value.always_on_top}
          onChange={(checked) => update({ always_on_top: checked })}
        />
        <ToggleRow
          icon={<MessageCircle className="h-4 w-4" />}
          title="状态气泡"
          detail="事件发生时短暂显示"
          checked={value.bubble_enabled}
          onChange={(checked) => update({ bubble_enabled: checked })}
        />
      </section>

      <section className="rounded-lg border border-border bg-surface p-4">
        <div className="grid gap-4 md:grid-cols-2">
          <label className="block">
            <span className="mb-1 block text-xs font-medium text-fg">样式</span>
            <select
              value={value.preset}
              onChange={(event) => update({ preset: event.target.value })}
              className="w-full rounded-lg border border-border bg-surface px-3 py-1.5 text-sm text-fg outline-none focus:border-primary"
            >
              <option value="cozmio_pixel_bot">Cozmio Pixel Bot</option>
            </select>
          </label>

          <label className="block">
            <span className="mb-1 block text-xs font-medium text-fg">气泡时长</span>
            <div className="flex items-center gap-3">
              <input
                type="range"
                min={1200}
                max={8000}
                step={200}
                value={value.bubble_duration_ms}
                onChange={(event) =>
                  update({ bubble_duration_ms: Number(event.target.value) })
                }
                className="min-w-0 flex-1 accent-primary"
              />
              <span className="w-14 text-right text-xs text-fg-tertiary">
                {(value.bubble_duration_ms / 1000).toFixed(1)}s
              </span>
            </div>
          </label>

          <label className="block">
            <span className="mb-1 block text-xs font-medium text-fg">大小</span>
            <div className="flex items-center gap-3">
              <input
                type="range"
                min={0.72}
                max={1.4}
                step={0.02}
                value={value.scale}
                onChange={(event) => update({ scale: Number(event.target.value) })}
                className="min-w-0 flex-1 accent-primary"
              />
              <span className="w-14 text-right text-xs text-fg-tertiary">
                {Math.round(value.scale * 100)}%
              </span>
            </div>
          </label>

          <label className="block">
            <span className="mb-1 block text-xs font-medium text-fg">透明度</span>
            <div className="flex items-center gap-3">
              <input
                type="range"
                min={0.6}
                max={1}
                step={0.02}
                value={value.opacity}
                onChange={(event) => update({ opacity: Number(event.target.value) })}
                className="min-w-0 flex-1 accent-primary"
              />
              <span className="w-14 text-right text-xs text-fg-tertiary">
                {Math.round(value.opacity * 100)}%
              </span>
            </div>
          </label>
        </div>
      </section>

      <section className="rounded-lg border border-border bg-surface p-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <label className="flex items-center gap-2 text-sm text-fg">
            <input
              type="checkbox"
              checked={value.dock_enabled}
              onChange={(event) => update({ dock_enabled: event.target.checked })}
              className="h-4 w-4 rounded border-border text-primary focus:ring-primary"
            />
            边缘停靠
          </label>
          <button
            type="button"
            onClick={onResetPosition}
            disabled={resetDisabled}
            className="flex items-center gap-1.5 rounded-lg border border-border bg-surface px-3 py-1.5 text-xs font-medium text-fg-secondary hover:bg-warm-200 disabled:opacity-50"
          >
            <RotateCcw className="h-3.5 w-3.5" />
            重置位置
          </button>
        </div>

        <label className="mt-4 block">
          <span className="mb-1 block text-xs font-medium text-fg">停靠距离</span>
          <div className="flex items-center gap-3">
            <input
              type="range"
              min={8}
              max={64}
              step={1}
              value={value.dock_threshold_px}
              onChange={(event) => update({ dock_threshold_px: Number(event.target.value) })}
              className="min-w-0 flex-1 accent-primary"
            />
            <span className="w-14 text-right text-xs text-fg-tertiary">
              {value.dock_threshold_px}px
            </span>
          </div>
        </label>
      </section>
    </div>
  );
}

function ToggleRow({
  icon,
  title,
  detail,
  checked,
  onChange,
}: {
  readonly icon: ReactNode;
  readonly title: string;
  readonly detail: string;
  readonly checked: boolean;
  readonly onChange: (checked: boolean) => void;
}) {
  return (
    <label className="flex items-center justify-between gap-3 rounded-lg border border-border bg-surface px-4 py-3">
      <span className="flex min-w-0 items-center gap-3">
        <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-warm-100 text-fg-secondary">
          {icon}
        </span>
        <span className="min-w-0">
          <span className="block text-sm font-medium text-fg">{title}</span>
          <span className="block truncate text-xs text-fg-tertiary">{detail}</span>
        </span>
      </span>
      <input
        type="checkbox"
        checked={checked}
        onChange={(event) => onChange(event.target.checked)}
        className="h-4 w-4 shrink-0 rounded border-border text-primary focus:ring-primary"
      />
    </label>
  );
}
