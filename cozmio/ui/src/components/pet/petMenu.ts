import type { LucideIcon } from "lucide-react";

export interface PetMenuPoint {
  x: number;
  y: number;
}

export interface PetMenuAction {
  id: string;
  label: string;
  icon: LucideIcon;
  run: () => void | Promise<void>;
}

const MENU_WIDTH_PX = 156;
const MENU_HEIGHT_PX = 180;

export function clampPetMenuPoint(clientX: number, clientY: number): PetMenuPoint {
  return {
    x: Math.max(8, Math.min(clientX, window.innerWidth - MENU_WIDTH_PX - 8)),
    y: Math.max(8, Math.min(clientY, window.innerHeight - MENU_HEIGHT_PX - 8)),
  };
}
