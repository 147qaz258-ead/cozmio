import {
  User,
  Task,
  TaskDetail,
  TaskEvent,
  TaskStatus,
  ApiResponse,
  PaginatedResponse,
  AgentMatchRun,
} from "./types";

const API_BASE = process.env.NEXT_PUBLIC_API_BASE_URL || "/api";

// MOCK_MODE: Fallback to mock only if explicitly enabled or in local dev without backend
const MOCK_MODE = process.env.NEXT_PUBLIC_USE_MOCK === "true";

function getCookie(name: string): string | undefined {
  if (typeof document === "undefined") return undefined;
  const value = `; ${document.cookie}`;
  const parts = value.split(`; ${name}=`);
  if (parts.length === 2) return parts.pop()?.split(";").shift();
}

async function request<T>(path: string, options?: RequestInit): Promise<T> {
  const cookie = getCookie("session_token");
  const headers: Record<string, string> = {
    "Content-Type": "application/json",
    ...(cookie ? { Authorization: `Bearer ${cookie}` } : {}),
  };

  const res = await fetch(`${API_BASE}${path}`, {
    ...options,
    headers,
    credentials: "include",
  });

  const data = await res.json();
  if (!res.ok || !data.ok) {
    throw new Error(data.error?.message || "Request failed");
  }
  return data.data;
}

// Auth
export async function sendCode(email: string) {
  return request<{ message: string }>("/auth/send-code", {
    method: "POST",
    body: JSON.stringify({ email, type: "otp" }),
  });
}

export async function verifyCode(email: string, token: string) {
  return request<{ user: User; session_token: string; expires_at: string }>("/auth/verify", {
    method: "POST",
    body: JSON.stringify({ email, token }),
  });
}

export async function logout() {
  return request<{ message: string }>("/auth/logout", { method: "POST" });
}

export async function getMe() {
  return request<User>("/auth/me");
}

// Tasks
export async function getTasks(params?: { page?: number; pageSize?: number; status?: string }) {
  const searchParams = new URLSearchParams();
  if (params?.page) searchParams.set("page", String(params.page));
  if (params?.pageSize) searchParams.set("pageSize", String(params.pageSize));
  if (params?.status) searchParams.set("status", params.status);
  const query = searchParams.toString();
  return request<Task[]>(`/tasks${query ? `?${query}` : ""}`);
}

export async function getTask(id: string) {
  return request<TaskDetail>(`/tasks/${id}`);
}

export async function createTask(data: { title: string; prompt: string; sourceUrl?: string }) {
  return request<{ id: string; status: string }>("/tasks", {
    method: "POST",
    body: JSON.stringify(data),
  });
}

export async function createAgentMatchPreview(data: { request: string; source?: "home" | "use" | "login" }) {
  return request<AgentMatchRun>("/agent-matches/preview", {
    method: "POST",
    body: JSON.stringify(data),
  });
}

export async function createAgentMatch(data: { request: string; source?: "home" | "use" | "login" }) {
  return request<AgentMatchRun>("/agent-matches", {
    method: "POST",
    body: JSON.stringify(data),
  });
}

export async function claimAgentMatch(data: { claimToken: string }) {
  return request<AgentMatchRun>("/agent-matches/claim", {
    method: "POST",
    body: JSON.stringify(data),
  });
}

export async function createTaskFromAgentMatch(data: { matchRunId: string; agentProfileId: string }) {
  return request<{ id: string; status: string }>("/tasks/from-agent-match", {
    method: "POST",
    body: JSON.stringify(data),
  });
}

// Admin
export async function adminGetStats() {
  return request<{ tasksCount: number; agentsCount: number; usersCount: number }>("/admin/stats");
}

export async function adminGetTasks(params?: { page?: number; pageSize?: number }) {
  return request<PaginatedResponse<Task>>("/admin/tasks");
}

export async function adminGetAgents() {
  return request<any[]>("/admin/agents");
}

export async function adminUpdateAgent(id: string, data: any) {
  return request<any>(`/admin/agents/${id}`, {
    method: "PATCH",
    body: JSON.stringify(data),
  });
}
