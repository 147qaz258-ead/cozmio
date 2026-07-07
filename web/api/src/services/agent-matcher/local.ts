import type { AgentProfile } from "../agent-profiles.js";
import type { AgentMatchResult, MatchCandidateResult } from "./types.js";

const LOCAL_MODEL = "deterministic-profile-overlap-v1";

function asTextList(values: string[] | null | undefined): string[] {
  return Array.isArray(values) ? values.filter((value) => typeof value === "string" && value.trim().length > 0) : [];
}

function profileTerms(profile: AgentProfile): string[] {
  return [
    profile.name,
    profile.summary,
    profile.category,
    ...asTextList(profile.tags),
    ...asTextList(profile.capabilities),
    ...asTextList(profile.exampleTasks),
  ];
}

function asciiTokens(text: string): string[] {
  return text
    .toLowerCase()
    .split(/[^a-z0-9]+/g)
    .map((token) => token.trim())
    .filter((token) => token.length >= 3);
}

function scoreProfile(requestText: string, profile: AgentProfile, stableIndex: number) {
  const requestLower = requestText.toLowerCase();
  const requestTokens = new Set(asciiTokens(requestText));
  const matchedTerms: string[] = [];
  let score = Math.max(1, 40 - stableIndex);

  for (const term of profileTerms(profile)) {
    const clean = term.trim();
    if (clean.length < 2) continue;
    const lower = clean.toLowerCase();
    if (requestLower.includes(lower)) {
      matchedTerms.push(clean);
      score += clean.length > 8 ? 24 : 16;
      continue;
    }

    for (const token of asciiTokens(clean)) {
      if (requestTokens.has(token)) {
        matchedTerms.push(token);
        score += 10;
      }
    }
  }

  const uniqueMatches = Array.from(new Set(matchedTerms)).slice(0, 5);
  return { score: Math.min(100, score), matchedTerms: uniqueMatches };
}

export function createLocalMatch(params: {
  requestText: string;
  profiles: AgentProfile[];
  maxCandidates: number;
  fallbackReason: string;
}): AgentMatchResult {
  const ranked = params.profiles
    .map((profile, index) => ({ profile, ...scoreProfile(params.requestText, profile, index) }))
    .sort((a, b) => {
      if (b.score !== a.score) return b.score - a.score;
      return a.profile.name.localeCompare(b.profile.name);
    })
    .slice(0, params.maxCandidates);

  const candidates: MatchCandidateResult[] = ranked.map((item, index) => {
    const matchedText = item.matchedTerms.length > 0 ? item.matchedTerms.join(", ") : "profile summary and stable ordering";
    return {
      profile: item.profile,
      rank: index + 1,
      score: item.score,
      confidence: item.score >= 75 ? "high" : item.score >= 50 ? "medium" : "low",
      reasons: [`Local profile match used: ${matchedText}.`],
      bestFor: asTextList(item.profile.exampleTasks).slice(0, 3),
      limits: asTextList(item.profile.limitations).slice(0, 3),
      nextAction: "create_task",
    };
  });

  return {
    summary: "Local deterministic fallback ranked available agent profiles from public profile text.",
    candidates,
    followupQuestion: candidates.length === 0 ? "Add an active agent profile, then run matching again." : null,
    providerStatus: "local_fallback",
    localFallback: true,
    provider: "local",
    model: LOCAL_MODEL,
    fallbackReason: params.fallbackReason,
  };
}
