export interface User {
  id: string;
  email: string;
  name?: string;
  role: "user" | "admin";
}

export type TaskStatus = "submitted" | "queued" | "processing" | "needs_review" | "done" | "failed" | "cancelled";

export interface Task {
  id: string;
  title: string;
  status: TaskStatus;
  createdAt: string;
  updatedAt: string;
  resultSummary?: string;
  errorMessage?: string;
  shareToken?: string;
}

export interface TaskDetail extends Task {
  prompt: string;
  sourceUrl?: string;
  sourceType?: string;
  events: TaskEvent[];
}

export interface TaskEvent {
  id: string;
  eventType: string;
  message?: string;
  createdAt: string;
}

export interface ApiResponse<T> {
  ok: boolean;
  data?: T;
  error?: {
    code: string;
    message: string;
  };
}

export interface PaginatedResponse<T> extends ApiResponse<T[]> {
  pagination: {
    page: number;
    pageSize: number;
    total: number;
  };
}

export type AgentProfileStatus = "available" | "preview" | "offline";

export interface AgentProfile {
  id: string;
  slug: string;
  name: string;
  summary: string;
  category: string;
  tags: string[];
  capabilities: string[];
  limitations: string[];
  exampleTasks: string[];
  status: AgentProfileStatus;
  source?: string;
  a2aCardJson?: unknown;
}

export interface AgentMatchCandidate {
  agentProfileId: string;
  slug: string;
  name: string;
  summary: string;
  category: string;
  rank: number;
  score: number;
  reasons: string[];
  limits: string[];
  nextAction: string;
  tags: string[];
  status: AgentProfileStatus;
}

export interface AgentMatchRun {
  id: string;
  request?: string;
  requestText?: string;
  status: "preview" | "matched" | "fallback" | "failed" | "claimed" | "completed" | "expired";
  providerStatus: "ai" | "provider_success" | "local_fallback" | "experimental_fallback" | "provider_error" | "unavailable";
  providerLabel?: string;
  localFallback?: boolean;
  claimToken?: string;
  expiresAt?: string;
  preview?: unknown;
  full?: unknown;
  candidates: AgentMatchCandidate[];
}
