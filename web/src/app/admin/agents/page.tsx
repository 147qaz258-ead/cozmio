"use client";

import { useCallback, useEffect, useMemo, useState } from "react";
import { adminGetAgents, adminUpdateAgent } from "@/lib/api";
import {
  Activity,
  Bot,
  CheckCircle2,
  Edit3,
  Eye,
  Plus,
  RefreshCw,
  Router,
  Search,
} from "lucide-react";
import {
  AgentProfileEditor,
  formToAgentPayload,
} from "@/components/admin/AgentProfileEditor";
import type { AdminAgentProfile, AgentProfileFormValues } from "@/components/admin/AgentProfileEditor";
import {
  AgentProfileDetail,
  ConnectionBadge,
  EndpointBadge,
  StatusBadge,
  SummaryChips,
} from "@/components/admin/AgentProfileDisplay";

const API_BASE = process.env.NEXT_PUBLIC_API_BASE_URL || "/api";

type PanelMode = "detail" | "create" | "edit";

function getCookie(name: string): string | undefined {
  if (typeof document === "undefined") return undefined;
  const value = `; ${document.cookie}`;
  const parts = value.split(`; ${name}=`);
  if (parts.length === 2) return parts.pop()?.split(";").shift();
}

function authHeaders(): Record<string, string> {
  const cookie = getCookie("session_token");
  return {
    "Content-Type": "application/json",
    ...(cookie ? { Authorization: `Bearer ${cookie}` } : {}),
  };
}

async function adminCreateAgent(data: Record<string, unknown>): Promise<AdminAgentProfile> {
  const response = await fetch(`${API_BASE}/admin/agents`, {
    method: "POST",
    headers: authHeaders(),
    credentials: "include",
    body: JSON.stringify(data),
  });

  const payload = await response.json().catch(() => null);
  if (!response.ok || !payload?.ok) {
    const message = payload?.error?.message || `POST /admin/agents returned ${response.status}`;
    throw new Error(message);
  }

  return normalizeAgent(payload.data);
}

function normalizeAgent(value: unknown): AdminAgentProfile {
  const record = isRecord(value) ? value : {};
  const summary = readString(record.summary) || readString(record.description) || "";
  const category = readString(record.category) || readStringArray(record.categories)[0] || "general";
  const status = readString(record.status) || (record.connected === true ? "active" : "disabled");

  return {
    id: readString(record.id) || readString(record.slug) || crypto.randomUUID(),
    slug: readString(record.slug) || readString(record.id) || "unknown-agent",
    name: readString(record.name) || "Unnamed Agent",
    summary,
    description: readString(record.description),
    category,
    categories: readStringArray(record.categories),
    tags: readStringArray(record.tags),
    capabilities: readStringArray(record.capabilities),
    limitations: readStringArray(record.limitations),
    exampleTasks: readStringArray(record.exampleTasks),
    status,
    connectionStatus: readString(record.connectionStatus) || (record.connected === true ? "online" : "unknown"),
    endpointKind: readString(record.endpointKind) || "manual",
    endpointUrl: typeof record.endpointUrl === "string" ? record.endpointUrl : null,
    a2aCardJson: record.a2aCardJson,
    source: typeof record.source === "string" ? record.source : null,
    connected: record.connected === true || status === "active",
    createdAt: readString(record.createdAt),
    updatedAt: readString(record.updatedAt),
  };
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function readString(value: unknown): string | undefined {
  return typeof value === "string" && value.trim() ? value.trim() : undefined;
}

function readStringArray(value: unknown): string[] {
  if (!Array.isArray(value)) return typeof value === "string" && value.trim() ? [value.trim()] : [];
  return value.filter((item): item is string => typeof item === "string").map((item) => item.trim()).filter(Boolean);
}

function sortAgents(agents: AdminAgentProfile[]): AdminAgentProfile[] {
  return [...agents].sort((left, right) => left.name.localeCompare(right.name));
}

function mergeAgent(agents: AdminAgentProfile[], agent: AdminAgentProfile): AdminAgentProfile[] {
  const exists = agents.some((item) => item.id === agent.id);
  const next = exists ? agents.map((item) => (item.id === agent.id ? agent : item)) : [...agents, agent];
  return sortAgents(next);
}

export default function AdminAgentsPage() {
  const [agents, setAgents] = useState<AdminAgentProfile[]>([]);
  const [loading, setLoading] = useState(true);
  const [pageError, setPageError] = useState<string | null>(null);
  const [formError, setFormError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [panelMode, setPanelMode] = useState<PanelMode>("detail");
  const [saving, setSaving] = useState(false);
  const [search, setSearch] = useState("");

  const fetchAgents = useCallback(async () => {
    setLoading(true);
    setPageError(null);
    try {
      const data = await adminGetAgents();
      const next = sortAgents(Array.isArray(data) ? data.map(normalizeAgent) : []);
      setAgents(next);
      setSelectedId((current) => {
        if (current && next.some((agent) => agent.id === current)) return current;
        return next[0]?.id ?? null;
      });
    } catch (err) {
      console.error("Failed to fetch agents:", err);
      setPageError(err instanceof Error ? err.message : "Agent profile 列表读取失败。");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    fetchAgents();
  }, [fetchAgents]);

  const filteredAgents = useMemo(() => {
    const query = search.trim().toLowerCase();
    if (!query) return agents;

    return agents.filter((agent) => {
      const haystack = [
        agent.name,
        agent.slug,
        agent.summary,
        agent.category,
        agent.status,
        agent.connectionStatus,
        agent.endpointKind,
        ...agent.tags,
        ...agent.capabilities,
      ]
        .join(" ")
        .toLowerCase();
      return haystack.includes(query);
    });
  }, [agents, search]);

  const selectedAgent = useMemo(
    () => agents.find((agent) => agent.id === selectedId) ?? null,
    [agents, selectedId],
  );

  const stats = useMemo(
    () => [
      { label: "Profiles", value: agents.length, icon: Bot },
      { label: "Active", value: agents.filter((agent) => agent.status === "active").length, icon: CheckCircle2 },
      { label: "Online", value: agents.filter((agent) => agent.connectionStatus === "online").length, icon: Activity },
      { label: "A2A", value: agents.filter((agent) => agent.endpointKind === "a2a").length, icon: Router },
    ],
    [agents],
  );

  const openCreate = () => {
    setFormError(null);
    setNotice(null);
    setPanelMode("create");
  };

  const openEdit = (agent: AdminAgentProfile) => {
    setSelectedId(agent.id);
    setFormError(null);
    setNotice(null);
    setPanelMode("edit");
  };

  const openDetail = (agent: AdminAgentProfile) => {
    setSelectedId(agent.id);
    setFormError(null);
    setPanelMode("detail");
  };

  const handleSubmit = async (values: AgentProfileFormValues) => {
    setSaving(true);
    setFormError(null);
    setNotice(null);
    const payload = formToAgentPayload(values);

    try {
      if (panelMode === "create") {
        const created = await adminCreateAgent(payload);
        setAgents((current) => mergeAgent(current, created));
        setSelectedId(created.id);
        setPanelMode("detail");
        setNotice("Agent profile 已创建。");
        return;
      }

      if (!selectedAgent) {
        throw new Error("没有选中的 Agent profile。");
      }

      const updated = normalizeAgent(await adminUpdateAgent(selectedAgent.id, payload));
      setAgents((current) => mergeAgent(current, updated));
      setSelectedId(updated.id);
      setPanelMode("detail");
      setNotice("Agent profile 已保存。");
    } catch (err) {
      const action = panelMode === "create" ? "创建" : "保存";
      setFormError(`${action}失败：${err instanceof Error ? err.message : "API 未返回成功结果"}。`);
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="space-y-6">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-2xl font-bold text-[#1a1612]">Agent 资源管理</h1>
          <p className="text-[#6c757d] text-sm mt-1">管理 Agent profiles、连接状态与公开匹配信息</p>
        </div>
        <div className="flex items-center gap-2">
          <button onClick={fetchAgents} className="use-topbar-btn flex items-center gap-2" disabled={loading}>
            <RefreshCw className={`h-4 w-4 ${loading ? "animate-spin" : ""}`} />
            同步
          </button>
          <button
            onClick={openCreate}
            className="inline-flex items-center gap-2 rounded-md bg-[#237768] px-3 py-2 text-sm font-semibold text-white hover:bg-[#1c6458]"
          >
            <Plus className="h-4 w-4" />
            新建 Profile
          </button>
        </div>
      </div>

      {pageError && (
        <div className="rounded-md border border-[#ead2b0] bg-[#fff8eb] px-4 py-3 text-sm text-[#7a4a13]">
          {pageError}
        </div>
      )}

      {notice && (
        <div className="rounded-md border border-[#cfe4dc] bg-[#f2fbf7] px-4 py-3 text-sm text-[#1c6458]">
          {notice}
        </div>
      )}

      <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        {stats.map((stat) => {
          const Icon = stat.icon;
          return (
            <div key={stat.label} className="rounded-lg border border-[#e5e1dc] bg-white px-4 py-3 shadow-sm">
              <div className="flex items-center justify-between">
                <span className="text-xs font-semibold uppercase tracking-wide text-[#8a8178]">{stat.label}</span>
                <Icon className="h-4 w-4 text-[#237768]" />
              </div>
              <div className="mt-2 text-2xl font-semibold text-[#1a1612]">{stat.value}</div>
            </div>
          );
        })}
      </div>

      <div className="grid grid-cols-1 gap-6 xl:grid-cols-[minmax(0,1fr)_420px]">
        <div className="space-y-4">
          <div className="flex items-center gap-3 rounded-lg border border-[#e5e1dc] bg-white p-3 shadow-sm">
            <Search className="h-4 w-4 text-[#8a8178]" />
            <input
              value={search}
              onChange={(event) => setSearch(event.target.value)}
              className="w-full bg-transparent text-sm text-[#1a1612] outline-none placeholder:text-[#aaa199]"
              placeholder="搜索 profile、tag、capability、endpoint..."
            />
          </div>

          <div className="overflow-hidden rounded-lg border border-[#e5e1dc] bg-white shadow-sm">
            <div className="overflow-x-auto">
              <table className="w-full min-w-[920px] text-left">
                <thead>
                  <tr className="border-b border-[#eee9e3] bg-[#fbf8f3]">
                    <th className="px-5 py-3 text-xs font-semibold uppercase tracking-wide text-[#706961]">Profile</th>
                    <th className="px-5 py-3 text-xs font-semibold uppercase tracking-wide text-[#706961]">Status</th>
                    <th className="px-5 py-3 text-xs font-semibold uppercase tracking-wide text-[#706961]">Connection</th>
                    <th className="px-5 py-3 text-xs font-semibold uppercase tracking-wide text-[#706961]">Endpoint</th>
                    <th className="px-5 py-3 text-xs font-semibold uppercase tracking-wide text-[#706961]">Tags / Capabilities</th>
                    <th className="px-5 py-3 text-right text-xs font-semibold uppercase tracking-wide text-[#706961]">Actions</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-[#f1ede7]">
                  {loading ? (
                    [...Array(5)].map((_, index) => (
                      <tr key={index} className="animate-pulse">
                        <td colSpan={6} className="px-5 py-5">
                          <div className="h-10 rounded-md bg-[#f3eee7]" />
                        </td>
                      </tr>
                    ))
                  ) : filteredAgents.length > 0 ? (
                    filteredAgents.map((agent) => (
                      <tr
                        key={agent.id}
                        onClick={() => openDetail(agent)}
                        className={`cursor-pointer transition-colors hover:bg-[#fbf8f3] ${
                          selectedId === agent.id ? "bg-[#f5fbf8]" : ""
                        }`}
                      >
                        <td className="px-5 py-4 align-top">
                          <div className="font-semibold text-[#1a1612]">{agent.name}</div>
                          <div className="mt-1 font-mono text-[11px] text-[#8a8178]">{agent.slug}</div>
                          <div className="mt-2 max-w-[260px] text-xs leading-5 text-[#706961]">{agent.summary || "-"}</div>
                        </td>
                        <td className="px-5 py-4 align-top">
                          <StatusBadge value={agent.status} />
                        </td>
                        <td className="px-5 py-4 align-top">
                          <ConnectionBadge value={agent.connectionStatus} />
                        </td>
                        <td className="px-5 py-4 align-top">
                          <EndpointBadge value={agent.endpointKind} />
                          {agent.endpointUrl ? (
                            <div className="mt-2 max-w-[150px] truncate font-mono text-[11px] text-[#8a8178]">
                              {agent.endpointUrl}
                            </div>
                          ) : null}
                        </td>
                        <td className="px-5 py-4 align-top">
                          <SummaryChips icon="tags" items={agent.tags} empty="No tags" />
                          <SummaryChips icon="capabilities" items={agent.capabilities} empty="No capabilities" />
                        </td>
                        <td className="px-5 py-4 align-top">
                          <div className="flex justify-end gap-2">
                            <button
                              type="button"
                              onClick={(event) => {
                                event.stopPropagation();
                                openDetail(agent);
                              }}
                              className="rounded-md p-2 text-[#706961] hover:bg-[#f4f1ec] hover:text-[#1a1612]"
                              title="查看"
                            >
                              <Eye className="h-4 w-4" />
                            </button>
                            <button
                              type="button"
                              onClick={(event) => {
                                event.stopPropagation();
                                openEdit(agent);
                              }}
                              className="rounded-md p-2 text-[#706961] hover:bg-[#f4f1ec] hover:text-[#1a1612]"
                              title="编辑"
                            >
                              <Edit3 className="h-4 w-4" />
                            </button>
                          </div>
                        </td>
                      </tr>
                    ))
                  ) : (
                    <tr>
                      <td colSpan={6} className="px-5 py-16 text-center text-sm text-[#8a8178]">
                        暂无符合条件的 Agent profile。
                      </td>
                    </tr>
                  )}
                </tbody>
              </table>
            </div>

            <div className="flex items-center justify-between border-t border-[#eee9e3] bg-[#fbf8f3] px-5 py-3">
              <span className="text-xs text-[#706961]">
                显示 {filteredAgents.length} / {agents.length} 个 profiles
              </span>
              <span className="text-xs text-[#8a8178]">创建与保存都以 API 返回成功为准</span>
            </div>
          </div>
        </div>

        <aside className="xl:sticky xl:top-0 xl:self-start">
          {panelMode === "create" ? (
            <AgentProfileEditor
              mode="create"
              saving={saving}
              error={formError}
              onCancel={() => setPanelMode("detail")}
              onSubmit={handleSubmit}
            />
          ) : panelMode === "edit" && selectedAgent ? (
            <AgentProfileEditor
              key={selectedAgent.id}
              mode="edit"
              agent={selectedAgent}
              saving={saving}
              error={formError}
              onCancel={() => setPanelMode("detail")}
              onSubmit={handleSubmit}
            />
          ) : selectedAgent ? (
            <AgentProfileDetail agent={selectedAgent} onEdit={() => openEdit(selectedAgent)} />
          ) : (
            <div className="rounded-lg border border-dashed border-[#d8d1c8] bg-white p-6 text-sm text-[#706961]">
              选择一个 Agent profile 查看详情，或新建 profile。
            </div>
          )}
        </aside>
      </div>
    </div>
  );
}
