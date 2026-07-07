import type { AgentProfile } from "../agent-profiles.js";
export type MatchConfidence = "high" | "medium" | "low";
export type MatchNextAction = "create_task" | "view_profile" | "ask_followup";
export type MatchProviderStatus = "provider_success" | "provider_error" | "local_fallback";
export type ProviderDiagnosticStatus = "success" | "error" | "skipped";
export type ProviderDiagnosticStage = "configuration" | "request" | "http" | "response" | "validation" | "unknown";
export interface ProviderDiagnostic {
    provider: string;
    model: string;
    status: ProviderDiagnosticStatus;
    code: string;
    stage?: ProviderDiagnosticStage;
    retryable?: boolean;
    httpStatus?: number;
    latencyMs?: number;
    requestId?: string;
    responseBytes?: number;
    candidateCount?: number;
    validCandidateSlugs?: string[];
    parseIssueCount?: number;
    parseIssues?: string[];
}
export interface AgentProfileSummary {
    id: string;
    slug: string;
    name: string;
    summary: string;
    category: string;
    tags: string[];
    capabilities: string[];
    limitations: string[];
    exampleTasks: string[];
    status: string;
    source: string;
}
export interface AgentMatcherInput {
    runId: string;
    requestText: string;
    locale?: string;
    maxCandidates: number;
    profiles: AgentProfile[];
}
export interface MatchCandidateResult {
    profile: AgentProfile;
    rank: number;
    score: number;
    confidence: MatchConfidence;
    reasons: string[];
    bestFor: string[];
    limits: string[];
    nextAction: MatchNextAction;
}
export interface AgentMatchResult {
    summary: string;
    candidates: MatchCandidateResult[];
    followupQuestion: string | null;
    providerStatus: MatchProviderStatus;
    localFallback: boolean;
    provider: string;
    model: string;
    fallbackReason?: string;
    providerDiagnostics?: ProviderDiagnostic[];
}
export interface ProviderCallInput {
    requestText: string;
    locale: string;
    maxCandidates: number;
    profileSummaries: AgentProfileSummary[];
}
export interface ProviderRawResult {
    provider: string;
    model: string;
    rawOutput: string;
    latencyMs: number;
    requestId?: string;
    responseBytes?: number;
}
export interface ProviderValidationResult {
    summary: string;
    candidates: MatchCandidateResult[];
    followupQuestion: string | null;
    parseIssues: string[];
}
//# sourceMappingURL=types.d.ts.map