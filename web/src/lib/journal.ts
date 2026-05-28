import fs from "node:fs";
import path from "node:path";
import matter from "gray-matter";

/* ──────────────────────────────────────────────────────────────
   Types
   ────────────────────────────────────────────────────────────── */

export interface JournalEntry {
  readonly day: number;
  readonly date: string;
  readonly title: string;
  readonly summary: string;
  readonly content: string;
  readonly screenshots?: readonly string[];
}

/* ──────────────────────────────────────────────────────────────
   Constants
   ────────────────────────────────────────────────────────────── */

const LAUNCH_DAY = "2026-05-27";
const JOURNAL_DIR = path.resolve(
  process.cwd(),
  "../../docs/promotion/journal",
);

/* ──────────────────────────────────────────────────────────────
   Helpers
   ────────────────────────────────────────────────────────────── */

function daysSinceLaunch(): number {
  const launch = new Date(LAUNCH_DAY);
  const now = new Date();
  const msPerDay = 86_400_000;
  const diff = Math.floor((now.getTime() - launch.getTime()) / msPerDay);
  return diff + 1; // Day 1 on launch day
}

/** Returns the current day number (1-based). Clamped to minimum 1. */
export function getCurrentDay(): number {
  return Math.max(1, daysSinceLaunch());
}

/** Returns the ISO yyyy-mm-dd string for a given day number. */
function dayToDate(day: number): string {
  const launch = new Date(LAUNCH_DAY);
  const target = new Date(launch.getTime() + (day - 1) * 86_400_000);
  return target.toISOString().slice(0, 10);
}

/* ──────────────────────────────────────────────────────────────
   Loaders (server-side only — uses fs.readFileSync)
   ────────────────────────────────────────────────────────────── */

/** Load a single journal entry by day number. Returns null if missing. */
export function loadEntry(day: number): JournalEntry | null {
  const filePath = path.join(JOURNAL_DIR, `Day-${day}.md`);
  if (!fs.existsSync(filePath)) {
    return null;
  }

  const raw = fs.readFileSync(filePath, "utf-8");
  const { data, content } = matter(raw);

  return {
    day: typeof data.day === "number" ? data.day : day,
    date: typeof data.date === "string" ? data.date : dayToDate(day),
    title: typeof data.title === "string" ? data.title : `Day ${day}`,
    summary: typeof data.summary === "string" ? data.summary : "",
    content: content.trim(),
    screenshots: Array.isArray(data.screenshots)
      ? (data.screenshots as string[])
      : undefined,
  };
}

/** Load all available journal entries, sorted by day ascending. */
export function loadAllEntries(): readonly JournalEntry[] {
  if (!fs.existsSync(JOURNAL_DIR)) {
    return [];
  }

  const files = fs.readdirSync(JOURNAL_DIR);
  const entries: JournalEntry[] = [];

  for (const file of files) {
    const match = file.match(/^Day-(\d+)\.md$/);
    if (match === null) {
      continue;
    }
    const day = parseInt(match[1], 10);
    const entry = loadEntry(day);
    if (entry !== null) {
      entries.push(entry);
    }
  }

  return entries.sort((a, b) => a.day - b.day);
}

/** Convenience: load the current day's entry (or null if not yet written). */
export function loadCurrentEntry(): JournalEntry | null {
  return loadEntry(getCurrentDay());
}
