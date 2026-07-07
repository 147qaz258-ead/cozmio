export interface DesktopPetSettings {
  enabled: boolean;
  launch_on_startup: boolean;
  always_on_top: boolean;
  preset: string;
  scale: number;
  opacity: number;
  dock_enabled: boolean;
  dock_threshold_px: number;
  bubble_enabled: boolean;
  bubble_duration_ms: number;
}

const DEFAULT_DESKTOP_PET: DesktopPetSettings = {
  enabled: true,
  launch_on_startup: true,
  always_on_top: true,
  preset: "cozmio_pixel_bot",
  scale: 1,
  opacity: 1,
  dock_enabled: true,
  dock_threshold_px: 24,
  bubble_enabled: true,
  bubble_duration_ms: 3600,
};

export function defaultDesktopPetSettings(): DesktopPetSettings {
  return { ...DEFAULT_DESKTOP_PET };
}

export function settingsFromDesktopPetConfig(
  rootConfig: Record<string, unknown> | null,
): DesktopPetSettings {
  const pet = asRecord(rootConfig?.desktop_pet);
  return {
    enabled: readBoolean(pet, "enabled", DEFAULT_DESKTOP_PET.enabled),
    launch_on_startup: readBoolean(
      pet,
      "launch_on_startup",
      DEFAULT_DESKTOP_PET.launch_on_startup,
    ),
    always_on_top: readBoolean(pet, "always_on_top", DEFAULT_DESKTOP_PET.always_on_top),
    preset: readString(pet, "preset", DEFAULT_DESKTOP_PET.preset),
    scale: readNumber(pet, "scale", DEFAULT_DESKTOP_PET.scale, 0.72, 1.4),
    opacity: readNumber(pet, "opacity", DEFAULT_DESKTOP_PET.opacity, 0.6, 1),
    dock_enabled: readBoolean(pet, "dock_enabled", DEFAULT_DESKTOP_PET.dock_enabled),
    dock_threshold_px: readNumber(
      pet,
      "dock_threshold_px",
      DEFAULT_DESKTOP_PET.dock_threshold_px,
      8,
      64,
    ),
    bubble_enabled: readBoolean(pet, "bubble_enabled", DEFAULT_DESKTOP_PET.bubble_enabled),
    bubble_duration_ms: readNumber(
      pet,
      "bubble_duration_ms",
      DEFAULT_DESKTOP_PET.bubble_duration_ms,
      1200,
      8000,
    ),
  };
}

export function applyDesktopPetToRuntimeConfig(
  rootConfig: Record<string, unknown>,
  desktopPet: DesktopPetSettings,
): Record<string, unknown> {
  const config = { ...rootConfig };
  const previous = asRecord(rootConfig.desktop_pet);
  config.desktop_pet = {
    ...previous,
    ...desktopPet,
    position: previous.position ?? null,
  };
  return config;
}

function asRecord(value: unknown): Record<string, unknown> {
  if (value && typeof value === "object" && !Array.isArray(value)) {
    return value as Record<string, unknown>;
  }
  return {};
}

function readBoolean(
  source: Record<string, unknown>,
  key: string,
  fallback: boolean,
): boolean {
  return typeof source[key] === "boolean" ? source[key] : fallback;
}

function readString(
  source: Record<string, unknown>,
  key: string,
  fallback: string,
): string {
  return typeof source[key] === "string" ? source[key] : fallback;
}

function readNumber(
  source: Record<string, unknown>,
  key: string,
  fallback: number,
  min: number,
  max: number,
): number {
  const value = source[key];
  if (typeof value !== "number" || !Number.isFinite(value)) {
    return fallback;
  }
  return Math.min(max, Math.max(min, value));
}
