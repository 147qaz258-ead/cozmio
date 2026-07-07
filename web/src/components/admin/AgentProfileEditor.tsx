"use client";

import { FormEvent, useMemo, useState } from "react";
import { AlertTriangle, Info, Save, X } from "lucide-react";

export interface AdminAgentProfile {
  id: string;
  slug: string;
  name: string;
  summary: string;
  description?: string;
  category: string;
  categories?: string[];
  tags: string[];
  capabilities: string[];
  limitations: string[];
  exampleTasks: string[];
  status: string;
  connectionStatus: string;
  endpointKind: string;
  endpointUrl?: string | null;
  a2aCardJson?: unknown;
  source?: string | null;
  connected?: boolean;
  createdAt?: string;
  updatedAt?: string;
}

export interface AgentProfileFormValues {
  slug: string;
  name: string;
  summary: string;
  category: string;
  status: string;
  connectionStatus: string;
  endpointKind: string;
  source: string;
  tagsText: string;
  capabilitiesText: string;
  limitationsText: string;
  exampleTasksText: string;
}

export const PROFILE_STATUS_OPTIONS = ["draft", "active", "hidden", "disabled"];
export const CONNECTION_STATUS_OPTIONS = ["online", "offline", "manual", "unknown"];
export const ENDPOINT_KIND_OPTIONS = ["internal", "manual", "openrouter", "a2a", "external_url"];

export function blankAgentProfileForm(): AgentProfileFormValues {
  return {
    slug: "",
    name: "",
    summary: "",
    category: "general",
    status: "draft",
    connectionStatus: "unknown",
    endpointKind: "manual",
    source: "admin",
    tagsText: "",
    capabilitiesText: "",
    limitationsText: "",
    exampleTasksText: "",
  };
}

export function agentToForm(agent?: AdminAgentProfile | null): AgentProfileFormValues {
  if (!agent) return blankAgentProfileForm();

  return {
    slug: agent.slug ?? "",
    name: agent.name ?? "",
    summary: agent.summary ?? agent.description ?? "",
    category: agent.category ?? agent.categories?.[0] ?? "general",
    status: agent.status ?? (agent.connected ? "active" : "disabled"),
    connectionStatus: agent.connectionStatus ?? "unknown",
    endpointKind: agent.endpointKind ?? "manual",
    source: agent.source ?? "admin",
    tagsText: (agent.tags ?? []).join("\n"),
    capabilitiesText: (agent.capabilities ?? []).join("\n"),
    limitationsText: (agent.limitations ?? []).join("\n"),
    exampleTasksText: (agent.exampleTasks ?? []).join("\n"),
  };
}

export function formToAgentPayload(values: AgentProfileFormValues): Record<string, unknown> {
  return {
    slug: values.slug.trim(),
    name: values.name.trim(),
    summary: values.summary.trim(),
    category: values.category.trim() || "general",
    status: values.status,
    connectionStatus: values.connectionStatus,
    endpointKind: values.endpointKind,
    source: values.source.trim() || "admin",
    tags: parseListInput(values.tagsText),
    capabilities: parseListInput(values.capabilitiesText),
    limitations: parseListInput(values.limitationsText),
    exampleTasks: parseListInput(values.exampleTasksText),
  };
}

function parseListInput(value: string): string[] {
  return value
    .split(/[\n,]+/)
    .map((item) => item.trim())
    .filter(Boolean);
}

function withCurrentOption(options: string[], current: string): string[] {
  if (!current || options.includes(current)) return options;
  return [current, ...options];
}

function prettyJson(value: unknown): string {
  if (!value) return "";
  try {
    return JSON.stringify(value, null, 2);
  } catch {
    return String(value);
  }
}

interface AgentProfileEditorProps {
  mode: "create" | "edit";
  agent?: AdminAgentProfile | null;
  saving?: boolean;
  error?: string | null;
  onCancel: () => void;
  onSubmit: (values: AgentProfileFormValues) => Promise<void> | void;
}

export function AgentProfileEditor({
  mode,
  agent,
  saving = false,
  error,
  onCancel,
  onSubmit,
}: AgentProfileEditorProps) {
  const [values, setValues] = useState<AgentProfileFormValues>(() => agentToForm(agent));
  const [localError, setLocalError] = useState<string | null>(null);

  const endpointJson = useMemo(() => prettyJson(agent?.a2aCardJson), [agent?.a2aCardJson]);

  const updateValue = (key: keyof AgentProfileFormValues, next: string) => {
    setValues((current) => ({ ...current, [key]: next }));
  };

  const submit = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (!values.slug.trim() || !values.name.trim() || !values.summary.trim()) {
      setLocalError("slug、name、summary 是必填字段。");
      return;
    }
    setLocalError(null);
    await onSubmit(values);
  };

  const title = mode === "create" ? "创建 Agent Profile" : "编辑 Agent Profile";
  const statusOptions = withCurrentOption(PROFILE_STATUS_OPTIONS, values.status);
  const connectionOptions = withCurrentOption(CONNECTION_STATUS_OPTIONS, values.connectionStatus);
  const endpointOptions = withCurrentOption(ENDPOINT_KIND_OPTIONS, values.endpointKind);

  return (
    <form onSubmit={submit} className="bg-white border border-[#e5e1dc] rounded-lg shadow-sm overflow-hidden">
      <div className="flex items-start justify-between gap-4 border-b border-[#eee9e3] px-5 py-4">
        <div>
          <h2 className="text-base font-semibold text-[#1a1612]">{title}</h2>
          <p className="mt-1 text-xs text-[#706961]">
            基础字段会写入 admin profile；endpoint URL 与 A2A card 保持只读。
          </p>
        </div>
        <button
          type="button"
          onClick={onCancel}
          className="rounded-md p-2 text-[#706961] hover:bg-[#f4f1ec] hover:text-[#1a1612]"
          title="关闭"
        >
          <X className="h-4 w-4" />
        </button>
      </div>

      {(error || localError) && (
        <div className="mx-5 mt-4 flex gap-2 rounded-md border border-[#ead2b0] bg-[#fff8eb] px-3 py-2 text-xs text-[#7a4a13]">
          <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" />
          <span>{error || localError}</span>
        </div>
      )}

      <div className="space-y-5 px-5 py-5">
        <div className="grid grid-cols-1 gap-4">
          <Field label="Name" required>
            <input
              value={values.name}
              onChange={(event) => updateValue("name", event.target.value)}
              className="w-full rounded-md border border-[#ded8d0] bg-[#fffdf9] px-3 py-2 text-sm text-[#1a1612] outline-none focus:border-[#237768]"
              placeholder="Cozmio Desktop Agent"
            />
          </Field>

          <Field label="Slug" required>
            <input
              value={values.slug}
              onChange={(event) => updateValue("slug", event.target.value)}
              className="w-full rounded-md border border-[#ded8d0] bg-[#fffdf9] px-3 py-2 font-mono text-sm text-[#1a1612] outline-none focus:border-[#237768]"
              placeholder="cozmio-desktop-agent"
            />
          </Field>

          <Field label="Summary" required>
            <textarea
              value={values.summary}
              onChange={(event) => updateValue("summary", event.target.value)}
              rows={4}
              className="w-full resize-none rounded-md border border-[#ded8d0] bg-[#fffdf9] px-3 py-2 text-sm leading-6 text-[#1a1612] outline-none focus:border-[#237768]"
              placeholder="Short profile description shown in matching and admin views."
            />
          </Field>

          <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
            <Field label="Category">
              <input
                value={values.category}
                onChange={(event) => updateValue("category", event.target.value)}
                className="w-full rounded-md border border-[#ded8d0] bg-[#fffdf9] px-3 py-2 text-sm text-[#1a1612] outline-none focus:border-[#237768]"
                placeholder="automation"
              />
            </Field>

            <Field label="Source">
              <input
                value={values.source}
                onChange={(event) => updateValue("source", event.target.value)}
                className="w-full rounded-md border border-[#ded8d0] bg-[#fffdf9] px-3 py-2 text-sm text-[#1a1612] outline-none focus:border-[#237768]"
                placeholder="admin"
              />
            </Field>
          </div>

          <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
            <SelectField
              label="Status"
              value={values.status}
              options={statusOptions}
              onChange={(next) => updateValue("status", next)}
            />
            <SelectField
              label="Connection"
              value={values.connectionStatus}
              options={connectionOptions}
              onChange={(next) => updateValue("connectionStatus", next)}
            />
            <SelectField
              label="Endpoint Kind"
              value={values.endpointKind}
              options={endpointOptions}
              onChange={(next) => updateValue("endpointKind", next)}
            />
          </div>

          <Field label="Tags">
            <textarea
              value={values.tagsText}
              onChange={(event) => updateValue("tagsText", event.target.value)}
              rows={3}
              className="w-full resize-none rounded-md border border-[#ded8d0] bg-[#fffdf9] px-3 py-2 text-sm leading-6 text-[#1a1612] outline-none focus:border-[#237768]"
              placeholder={"desktop\nautomation\ncode"}
            />
          </Field>

          <Field label="Capabilities">
            <textarea
              value={values.capabilitiesText}
              onChange={(event) => updateValue("capabilitiesText", event.target.value)}
              rows={4}
              className="w-full resize-none rounded-md border border-[#ded8d0] bg-[#fffdf9] px-3 py-2 text-sm leading-6 text-[#1a1612] outline-none focus:border-[#237768]"
              placeholder={"Continue a task from desktop context\nPrepare follow-up work"}
            />
          </Field>

          <Field label="Limitations">
            <textarea
              value={values.limitationsText}
              onChange={(event) => updateValue("limitationsText", event.target.value)}
              rows={3}
              className="w-full resize-none rounded-md border border-[#ded8d0] bg-[#fffdf9] px-3 py-2 text-sm leading-6 text-[#1a1612] outline-none focus:border-[#237768]"
              placeholder={"No external A2A execution is enabled from this web API"}
            />
          </Field>

          <Field label="Example Tasks">
            <textarea
              value={values.exampleTasksText}
              onChange={(event) => updateValue("exampleTasksText", event.target.value)}
              rows={3}
              className="w-full resize-none rounded-md border border-[#ded8d0] bg-[#fffdf9] px-3 py-2 text-sm leading-6 text-[#1a1612] outline-none focus:border-[#237768]"
              placeholder={"Continue a product implementation task"}
            />
          </Field>
        </div>

        <div className="rounded-md border border-[#e7e1d8] bg-[#fbf8f3] p-3">
          <div className="flex gap-2 text-xs text-[#706961]">
            <Info className="mt-0.5 h-4 w-4 shrink-0" />
            <span>
              Endpoint URL 与 A2A card 由后端返回；当前表单不会写入或伪造这些连接数据。
            </span>
          </div>
          <div className="mt-3 space-y-3">
            <ReadonlyValue label="Endpoint URL" value={agent?.endpointUrl || ""} />
            <ReadonlyValue label="A2A Card JSON" value={endpointJson} multiline />
          </div>
        </div>
      </div>

      <div className="flex items-center justify-end gap-3 border-t border-[#eee9e3] bg-[#fbf8f3] px-5 py-4">
        <button
          type="button"
          onClick={onCancel}
          className="rounded-md border border-[#d8d1c8] px-3 py-2 text-sm font-medium text-[#554d45] hover:bg-white"
        >
          取消
        </button>
        <button
          type="submit"
          disabled={saving}
          className="inline-flex items-center gap-2 rounded-md bg-[#237768] px-4 py-2 text-sm font-semibold text-white hover:bg-[#1c6458] disabled:cursor-not-allowed disabled:opacity-60"
        >
          <Save className="h-4 w-4" />
          {saving ? "保存中" : "保存"}
        </button>
      </div>
    </form>
  );
}

function Field({ label, required, children }: { label: string; required?: boolean; children: React.ReactNode }) {
  return (
    <label className="block">
      <span className="mb-1.5 block text-xs font-semibold uppercase tracking-wide text-[#706961]">
        {label}
        {required ? <span className="text-[#b84a35]"> *</span> : null}
      </span>
      {children}
    </label>
  );
}

function SelectField({
  label,
  value,
  options,
  onChange,
}: {
  label: string;
  value: string;
  options: string[];
  onChange: (value: string) => void;
}) {
  return (
    <Field label={label}>
      <select
        value={value}
        onChange={(event) => onChange(event.target.value)}
        className="w-full rounded-md border border-[#ded8d0] bg-[#fffdf9] px-3 py-2 text-sm text-[#1a1612] outline-none focus:border-[#237768]"
      >
        {options.map((option) => (
          <option key={option} value={option}>
            {option}
          </option>
        ))}
      </select>
    </Field>
  );
}

function ReadonlyValue({ label, value, multiline = false }: { label: string; value: string; multiline?: boolean }) {
  return (
    <div>
      <div className="mb-1 text-[11px] font-semibold uppercase tracking-wide text-[#8a8178]">{label}</div>
      {value ? (
        <pre
          className={`rounded-md border border-[#e5dfd6] bg-white px-3 py-2 font-mono text-[11px] leading-5 text-[#2f2a25] ${
            multiline ? "max-h-48 overflow-auto whitespace-pre-wrap break-words" : "overflow-auto whitespace-pre"
          }`}
        >
          {value}
        </pre>
      ) : (
        <div className="rounded-md border border-dashed border-[#d8d1c8] bg-white px-3 py-2 text-xs text-[#8a8178]">
          未提供
        </div>
      )}
    </div>
  );
}
