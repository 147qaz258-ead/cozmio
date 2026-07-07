import type { ProviderDiagnostic, ProviderDiagnosticStage, ProviderRawResult, ProviderValidationResult } from "./types.js";

export class ProviderCallError extends Error {
  readonly diagnostic: ProviderDiagnostic;

  constructor(diagnostic: Omit<ProviderDiagnostic, "status">) {
    super(`${diagnostic.provider}:${diagnostic.stage ?? "unknown"}:${diagnostic.code}`);
    this.name = "ProviderCallError";
    this.diagnostic = { ...diagnostic, status: "error" };
  }
}

export function byteLength(value: string): number {
  return new TextEncoder().encode(value).length;
}

export function providerSkippedDiagnostic(params: {
  provider: string;
  model: string;
  code: string;
}): ProviderDiagnostic {
  return {
    provider: params.provider,
    model: params.model,
    status: "skipped",
    stage: "configuration",
    code: params.code,
    retryable: false,
  };
}

export function providerSuccessDiagnostic(rawResult: ProviderRawResult, validated: ProviderValidationResult): ProviderDiagnostic {
  return {
    provider: rawResult.provider,
    model: rawResult.model,
    status: "success",
    code: "provider_success",
    latencyMs: rawResult.latencyMs,
    requestId: rawResult.requestId,
    responseBytes: rawResult.responseBytes,
    candidateCount: validated.candidates.length,
    validCandidateSlugs: validated.candidates.map((candidate) => candidate.profile.slug),
    parseIssueCount: validated.parseIssues.length,
    parseIssues: validated.parseIssues,
  };
}

function classifyErrorMessage(error: unknown): {
  stage: ProviderDiagnosticStage;
  code: string;
  retryable: boolean;
  parseIssues?: string[];
} {
  const message = error instanceof Error ? error.message : "";

  if (message.startsWith("provider_output_not_json")) {
    return { stage: "response", code: "output_not_json", retryable: false };
  }
  if (message.startsWith("provider_output_not_object")) {
    return { stage: "response", code: "output_not_object", retryable: false };
  }
  if (message.startsWith("no_valid_candidates")) {
    const issueText = message.includes(":") ? message.slice(message.indexOf(":") + 1) : "";
    const parseIssues = issueText
      .split(",")
      .map((issue) => issue.trim())
      .filter(Boolean)
      .slice(0, 20);
    return { stage: "validation", code: "no_valid_candidates", retryable: false, parseIssues };
  }
  if (error instanceof SyntaxError) {
    return { stage: "response", code: "response_not_json", retryable: false };
  }
  if (error instanceof Error && error.name === "AbortError") {
    return { stage: "request", code: "request_timeout", retryable: true };
  }

  return { stage: "unknown", code: "unexpected_error", retryable: false };
}

export function toProviderFailureDiagnostic(
  error: unknown,
  fallback: {
    provider: string;
    model: string;
    latencyMs?: number;
    requestId?: string;
    responseBytes?: number;
  }
): ProviderDiagnostic {
  if (error instanceof ProviderCallError) {
    return {
      ...error.diagnostic,
      latencyMs: error.diagnostic.latencyMs ?? fallback.latencyMs,
      requestId: error.diagnostic.requestId ?? fallback.requestId,
      responseBytes: error.diagnostic.responseBytes ?? fallback.responseBytes,
    };
  }

  const classified = classifyErrorMessage(error);
  return {
    provider: fallback.provider,
    model: fallback.model,
    status: "error",
    stage: classified.stage,
    code: classified.code,
    retryable: classified.retryable,
    latencyMs: fallback.latencyMs,
    requestId: fallback.requestId,
    responseBytes: fallback.responseBytes,
    parseIssues: classified.parseIssues,
    parseIssueCount: classified.parseIssues?.length,
  };
}

export function formatProviderDiagnosticReason(diagnostic: ProviderDiagnostic): string {
  const parts = [diagnostic.provider, diagnostic.stage ?? diagnostic.status, diagnostic.code];
  if (diagnostic.httpStatus && !diagnostic.code.includes(String(diagnostic.httpStatus))) {
    parts.push(`http_${diagnostic.httpStatus}`);
  }
  return parts.join(":");
}
