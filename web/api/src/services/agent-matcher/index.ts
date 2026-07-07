import { createHash } from "node:crypto";
import { db } from "../../db/index.js";
import { aiProviderRuns } from "../../db/schema.js";
import { toProfileSummary, type AgentProfile } from "../agent-profiles.js";
import { createLocalMatch } from "./local.js";
import { callOpenRouter } from "./openrouter.js";
import { callPollinations } from "./pollinations.js";
import {
  formatProviderDiagnosticReason,
  providerSkippedDiagnostic,
  providerSuccessDiagnostic,
  toProviderFailureDiagnostic,
} from "./provider-diagnostics.js";
import { validateProviderOutput } from "./validate.js";
import type {
  AgentMatcherInput,
  AgentMatchResult,
  ProviderDiagnostic,
  ProviderCallInput,
  ProviderRawResult,
  ProviderValidationResult,
} from "./types.js";

function inputHash(input: ProviderCallInput): string {
  const payload = JSON.stringify({
    user_request: input.requestText,
    locale: input.locale,
    max_candidates: input.maxCandidates,
    agent_profile_summaries: input.profileSummaries,
  });
  return createHash("sha256").update(payload).digest("hex");
}

function auditMetadata(input: ProviderCallInput, extra: Record<string, unknown> = {}) {
  return {
    allowedPayloadFields: ["user_request", "locale", "max_candidates", "agent_profile_summaries"],
    profileCount: input.profileSummaries.length,
    maxCandidates: input.maxCandidates,
    ...extra,
  };
}

function serializeProviderResult(result: ProviderValidationResult) {
  return {
    summary: result.summary,
    followupQuestion: result.followupQuestion,
    parseIssues: result.parseIssues,
    candidates: result.candidates.map((candidate) => ({
      slug: candidate.profile.slug,
      rank: candidate.rank,
      score: candidate.score,
      confidence: candidate.confidence,
      reasons: candidate.reasons,
      bestFor: candidate.bestFor,
      limits: candidate.limits,
      nextAction: candidate.nextAction,
    })),
  };
}

function serializeMatchResult(result: AgentMatchResult) {
  return {
    summary: result.summary,
    followupQuestion: result.followupQuestion,
    providerStatus: result.providerStatus,
    localFallback: result.localFallback,
    provider: result.provider,
    model: result.model,
    fallbackReason: result.fallbackReason,
    providerDiagnostics: result.providerDiagnostics,
    candidates: result.candidates.map((candidate) => ({
      slug: candidate.profile.slug,
      rank: candidate.rank,
      score: candidate.score,
      confidence: candidate.confidence,
      reasons: candidate.reasons,
      bestFor: candidate.bestFor,
      limits: candidate.limits,
      nextAction: candidate.nextAction,
    })),
  };
}

async function recordProviderRun(params: {
  runId: string;
  provider: string;
  model: string;
  status: "success" | "error" | "fallback";
  hash: string;
  latencyMs?: number;
  rawOutput?: string;
  parsedOutputJson?: Record<string, unknown>;
  errorMessage?: string;
  metadata?: Record<string, unknown>;
}) {
  await db.insert(aiProviderRuns).values({
    matchRunId: params.runId,
    provider: params.provider,
    model: params.model,
    status: params.status,
    latencyMs: params.latencyMs,
    inputHash: params.hash,
    rawOutput: params.rawOutput,
    parsedOutputJson: params.parsedOutputJson,
    errorMessage: params.errorMessage,
    auditMetadata: params.metadata,
  });
}

async function tryProvider(params: {
  runId: string;
  hash: string;
  callInput: ProviderCallInput;
  profiles: AgentProfile[];
  providerName: string;
  modelHint: string;
  call: (input: ProviderCallInput) => Promise<ProviderRawResult>;
}): Promise<{ result: AgentMatchResult | null; diagnostic: ProviderDiagnostic }> {
  let rawResult: ProviderRawResult | null = null;
  const startedAt = Date.now();
  try {
    rawResult = await params.call(params.callInput);
    const validated = validateProviderOutput({
      rawOutput: rawResult.rawOutput,
      profiles: params.profiles,
      maxCandidates: params.callInput.maxCandidates,
    });
    const diagnostic = providerSuccessDiagnostic(rawResult, validated);

    await recordProviderRun({
      runId: params.runId,
      provider: rawResult.provider,
      model: rawResult.model,
      status: "success",
      hash: params.hash,
      latencyMs: rawResult.latencyMs,
      rawOutput: rawResult.rawOutput,
      parsedOutputJson: serializeProviderResult(validated),
      metadata: auditMetadata(params.callInput, {
        requestId: rawResult.requestId,
        providerDiagnostic: diagnostic,
      }),
    });

    return {
      result: {
        summary: validated.summary,
        candidates: validated.candidates,
        followupQuestion: validated.followupQuestion,
        providerStatus: "provider_success",
        localFallback: false,
        provider: rawResult.provider,
        model: rawResult.model,
        providerDiagnostics: [diagnostic],
      } satisfies AgentMatchResult,
      diagnostic,
    };
  } catch (error) {
    const diagnostic = toProviderFailureDiagnostic(error, {
      provider: rawResult?.provider ?? params.providerName,
      model: rawResult?.model ?? params.modelHint,
      latencyMs: rawResult?.latencyMs ?? Date.now() - startedAt,
      requestId: rawResult?.requestId,
      responseBytes: rawResult?.responseBytes,
    });

    await recordProviderRun({
      runId: params.runId,
      provider: diagnostic.provider,
      model: diagnostic.model,
      status: "error",
      hash: params.hash,
      latencyMs: diagnostic.latencyMs,
      rawOutput: process.env.AGENT_MATCHER_STORE_FAILED_RAW_OUTPUT === "true" ? rawResult?.rawOutput : undefined,
      errorMessage: formatProviderDiagnosticReason(diagnostic),
      metadata: auditMetadata(params.callInput, { providerDiagnostic: diagnostic }),
    });
    return { result: null, diagnostic };
  }
}

export async function matchAgents(input: AgentMatcherInput): Promise<AgentMatchResult> {
  const profileSummaries = input.profiles.map(toProfileSummary);
  const callInput: ProviderCallInput = {
    requestText: input.requestText,
    locale: input.locale || "zh-CN",
    maxCandidates: input.maxCandidates,
    profileSummaries,
  };
  const hash = inputHash(callInput);
  const fallbackReasons: string[] = [];
  const providerDiagnostics: ProviderDiagnostic[] = [];

  if (process.env.OPENROUTER_API_KEY) {
    const attempt = await tryProvider({
      runId: input.runId,
      hash,
      callInput,
      profiles: input.profiles,
      providerName: "openrouter",
      modelHint: process.env.OPENROUTER_MODEL || "openrouter/free",
      call: callOpenRouter,
    });
    providerDiagnostics.push(attempt.diagnostic);
    if (attempt.result) return attempt.result;
    fallbackReasons.push(formatProviderDiagnosticReason(attempt.diagnostic));
  } else {
    const diagnostic = providerSkippedDiagnostic({
      provider: "openrouter",
      model: process.env.OPENROUTER_MODEL || "openrouter/free",
      code: "api_key_missing",
    });
    providerDiagnostics.push(diagnostic);
    fallbackReasons.push(formatProviderDiagnosticReason(diagnostic));
  }

  if (process.env.POLLINATIONS_AGENT_MATCH_ENABLED === "true") {
    const attempt = await tryProvider({
      runId: input.runId,
      hash,
      callInput,
      profiles: input.profiles,
      providerName: "pollinations",
      modelHint: process.env.POLLINATIONS_MODEL || "openai",
      call: callPollinations,
    });
    providerDiagnostics.push(attempt.diagnostic);
    if (attempt.result) return attempt.result;
    fallbackReasons.push(formatProviderDiagnosticReason(attempt.diagnostic));
  } else {
    const diagnostic = providerSkippedDiagnostic({
      provider: "pollinations",
      model: process.env.POLLINATIONS_MODEL || "openai",
      code: "not_enabled",
    });
    providerDiagnostics.push(diagnostic);
    fallbackReasons.push(formatProviderDiagnosticReason(diagnostic));
  }

  const fallbackReason = fallbackReasons.join(";") || "external_provider_unavailable";
  const localResult = {
    ...createLocalMatch({
      requestText: input.requestText,
      profiles: input.profiles,
      maxCandidates: input.maxCandidates,
      fallbackReason,
    }),
    providerDiagnostics,
  };

  await recordProviderRun({
    runId: input.runId,
    provider: localResult.provider,
    model: localResult.model,
    status: "fallback",
    hash,
    latencyMs: 0,
    parsedOutputJson: serializeMatchResult(localResult),
    errorMessage: fallbackReason,
    metadata: auditMetadata(callInput, { fallbackReason, providerDiagnostics }),
  });

  return localResult;
}
