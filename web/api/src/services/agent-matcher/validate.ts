import type { AgentProfile } from "../agent-profiles.js";
import type { MatchCandidateResult, MatchConfidence, MatchNextAction, ProviderValidationResult } from "./types.js";

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function readString(value: unknown, fallback = ""): string {
  return typeof value === "string" ? value.trim() : fallback;
}

function readStringArray(value: unknown, maxItems = 5): string[] {
  if (!Array.isArray(value)) return [];
  return value
    .filter((item): item is string => typeof item === "string")
    .map((item) => item.trim())
    .filter(Boolean)
    .slice(0, maxItems);
}

function normalizeConfidence(value: unknown): MatchConfidence {
  return value === "high" || value === "medium" || value === "low" ? value : "medium";
}

function normalizeNextAction(value: unknown): MatchNextAction {
  return value === "create_task" || value === "view_profile" || value === "ask_followup" ? value : "create_task";
}

function scoreFromConfidence(confidence: MatchConfidence, rank: number): number {
  const base = confidence === "high" ? 90 : confidence === "medium" ? 70 : 50;
  return Math.max(1, base - Math.max(0, rank - 1) * 4);
}

function extractJson(rawOutput: string): unknown {
  const trimmed = rawOutput.trim();
  const fenced = trimmed.match(/```(?:json)?\s*([\s\S]*?)```/i);
  const candidate = fenced?.[1]?.trim() ?? trimmed;
  try {
    return JSON.parse(candidate);
  } catch {
    const first = candidate.indexOf("{");
    const last = candidate.lastIndexOf("}");
    if (first >= 0 && last > first) {
      return JSON.parse(candidate.slice(first, last + 1));
    }
    throw new Error("provider_output_not_json");
  }
}

export function validateProviderOutput(params: {
  rawOutput: string;
  profiles: AgentProfile[];
  maxCandidates: number;
}): ProviderValidationResult {
  const parsed = extractJson(params.rawOutput);
  if (!isRecord(parsed)) {
    throw new Error("provider_output_not_object");
  }

  const profileBySlug = new Map(params.profiles.map((profile) => [profile.slug, profile]));
  const parseIssues: string[] = [];
  const rawCandidates = Array.isArray(parsed.candidates) ? parsed.candidates : [];
  const candidates: MatchCandidateResult[] = [];

  rawCandidates.slice(0, params.maxCandidates * 2).forEach((rawCandidate, index) => {
    if (!isRecord(rawCandidate)) {
      parseIssues.push(`candidate_${index + 1}_not_object`);
      return;
    }

    const slug = readString(rawCandidate.agent_slug);
    const profile = profileBySlug.get(slug);
    if (!profile) {
      parseIssues.push(`unknown_slug:${slug || "empty"}`);
      return;
    }

    const rankValue = typeof rawCandidate.rank === "number" ? rawCandidate.rank : index + 1;
    const rank = Math.max(1, Math.floor(rankValue));
    const confidence = normalizeConfidence(rawCandidate.confidence);
    const why = readString(rawCandidate.why);
    const bestFor = readStringArray(rawCandidate.best_for, 4);
    const limits = readStringArray(rawCandidate.limits, 4);
    const reasons = [why, ...bestFor.map((item) => `Best for: ${item}`)].filter(Boolean);

    candidates.push({
      profile,
      rank,
      score: scoreFromConfidence(confidence, rank),
      confidence,
      reasons: reasons.length > 0 ? reasons : ["Provider selected this profile from the supplied profile summaries."],
      bestFor,
      limits,
      nextAction: normalizeNextAction(rawCandidate.next_action),
    });
  });

  const normalized = candidates
    .sort((a, b) => a.rank - b.rank)
    .slice(0, params.maxCandidates)
    .map((candidate, index) => ({ ...candidate, rank: index + 1 }));

  if (normalized.length === 0) {
    throw new Error(parseIssues.length > 0 ? `no_valid_candidates:${parseIssues.join(",")}` : "no_valid_candidates");
  }

  return {
    summary: readString(parsed.summary, "Provider returned ranked agent candidates."),
    candidates: normalized,
    followupQuestion: readString(parsed.followup_question) || null,
    parseIssues,
  };
}
