import { clsx, type ClassValue } from "clsx";
import { twMerge } from "tailwind-merge";

/**
 * Utility: cn - Merge class names with Tailwind conflict resolution.
 *
 * Uses clsx for conditional class joining and tailwind-merge
 * for deduplicating conflicting Tailwind classes.
 * This is the standard shadcn/ui utility.
 */
export function cn(...inputs: ClassValue[]): string {
  return twMerge(clsx(inputs));
}
