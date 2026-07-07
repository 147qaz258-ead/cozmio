"use client";

import { Edit3, ShieldAlert, Tags } from "lucide-react";
import { AdminAgentProfile } from "./AgentProfileEditor";

export function StatusBadge({ value }: { value: string }) {
  const className =
    value === "active"
      ? "border-[#bfe2d2] bg-[#f0faf5] text-[#1c6458]"
      : value === "disabled"
        ? "border-[#e8c8c0] bg-[#fff3ef] text-[#9a3c2b]"
        : value === "hidden"
          ? "border-[#d9d2e9] bg-[#f7f4ff] text-[#5b4c85]"
          : "border-[#ead2b0] bg-[#fff8eb] text-[#7a4a13]";

  return <span className={`inline-flex rounded-full border px-2 py-1 text-[11px] font-semibold ${className}`}>{value}</span>;
}

export function ConnectionBadge({ value }: { value: string }) {
  const className =
    value === "online"
      ? "border-[#bfe2d2] bg-[#f0faf5] text-[#1c6458]"
      : value === "offline"
        ? "border-[#e8c8c0] bg-[#fff3ef] text-[#9a3c2b]"
        : "border-[#d8d1c8] bg-[#fbf8f3] text-[#706961]";

  return <span className={`inline-flex rounded-full border px-2 py-1 text-[11px] font-semibold ${className}`}>{value}</span>;
}

export function EndpointBadge({ value }: { value: string }) {
  return (
    <span className="inline-flex rounded-full border border-[#d5e4de] bg-[#f4fbf8] px-2 py-1 text-[11px] font-semibold text-[#237768]">
      {value}
    </span>
  );
}

export function SummaryChips({ icon, items, empty }: { icon: "tags" | "capabilities"; items: string[]; empty: string }) {
  const visible = items.slice(0, 3);
  const extra = Math.max(0, items.length - visible.length);
  const Icon = icon === "tags" ? Tags : ShieldAlert;

  return (
    <div className="mb-2 flex flex-wrap items-center gap-1.5">
      <Icon className="h-3.5 w-3.5 text-[#8a8178]" />
      {visible.length ? (
        <>
          {visible.map((item) => (
            <span key={item} className="rounded-md bg-[#f4f1ec] px-2 py-1 text-[11px] text-[#554d45]">
              {item}
            </span>
          ))}
          {extra ? <span className="text-[11px] text-[#8a8178]">+{extra}</span> : null}
        </>
      ) : (
        <span className="text-[11px] text-[#aaa199]">{empty}</span>
      )}
    </div>
  );
}

export function AgentProfileDetail({ agent, onEdit }: { agent: AdminAgentProfile; onEdit: () => void }) {
  const cardJson = agent.a2aCardJson ? JSON.stringify(agent.a2aCardJson, null, 2) : "";

  return (
    <div className="overflow-hidden rounded-lg border border-[#e5e1dc] bg-white shadow-sm">
      <div className="flex items-start justify-between gap-4 border-b border-[#eee9e3] px-5 py-4">
        <div>
          <h2 className="text-base font-semibold text-[#1a1612]">{agent.name}</h2>
          <p className="mt-1 font-mono text-xs text-[#8a8178]">{agent.slug}</p>
        </div>
        <button
          onClick={onEdit}
          className="inline-flex items-center gap-2 rounded-md border border-[#d8d1c8] px-3 py-2 text-sm font-medium text-[#554d45] hover:bg-[#fbf8f3]"
        >
          <Edit3 className="h-4 w-4" />
          编辑
        </button>
      </div>

      <div className="space-y-5 px-5 py-5">
        <div className="grid grid-cols-2 gap-3">
          <DetailMetric label="Status" value={<StatusBadge value={agent.status} />} />
          <DetailMetric label="Connection" value={<ConnectionBadge value={agent.connectionStatus} />} />
          <DetailMetric label="Endpoint" value={<EndpointBadge value={agent.endpointKind} />} />
          <DetailMetric label="Category" value={agent.category || "-"} />
        </div>

        <DetailBlock label="Summary">
          <p className="text-sm leading-6 text-[#554d45]">{agent.summary || "-"}</p>
        </DetailBlock>

        <DetailBlock label="Tags">
          <ChipList items={agent.tags} />
        </DetailBlock>

        <DetailBlock label="Capabilities">
          <ChipList items={agent.capabilities} />
        </DetailBlock>

        <DetailBlock label="Limitations">
          <LineList items={agent.limitations} empty="No limitations recorded" />
        </DetailBlock>

        <DetailBlock label="Example Tasks">
          <LineList items={agent.exampleTasks} empty="No examples recorded" />
        </DetailBlock>

        <DetailBlock label="Endpoint URL">
          {agent.endpointUrl ? (
            <pre className="overflow-auto rounded-md border border-[#e5dfd6] bg-[#fbf8f3] px-3 py-2 font-mono text-[11px] text-[#2f2a25]">
              {agent.endpointUrl}
            </pre>
          ) : (
            <div className="rounded-md border border-dashed border-[#d8d1c8] px-3 py-2 text-xs text-[#8a8178]">未提供</div>
          )}
        </DetailBlock>

        <DetailBlock label="A2A Card JSON">
          {cardJson ? (
            <pre className="max-h-72 overflow-auto whitespace-pre-wrap break-words rounded-md border border-[#e5dfd6] bg-[#fbf8f3] px-3 py-2 font-mono text-[11px] leading-5 text-[#2f2a25]">
              {cardJson}
            </pre>
          ) : (
            <div className="rounded-md border border-dashed border-[#d8d1c8] px-3 py-2 text-xs text-[#8a8178]">未提供</div>
          )}
        </DetailBlock>

        <div className="border-t border-[#eee9e3] pt-4 text-xs text-[#8a8178]">
          <div>Source: {agent.source || "-"}</div>
          <div>Updated: {formatDate(agent.updatedAt)}</div>
        </div>
      </div>
    </div>
  );
}

function formatDate(value?: string): string {
  if (!value) return "-";
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  return date.toLocaleString();
}

function DetailMetric({ label, value }: { label: string; value: React.ReactNode }) {
  return (
    <div className="rounded-md border border-[#eee9e3] bg-[#fbf8f3] px-3 py-2">
      <div className="mb-1 text-[11px] font-semibold uppercase tracking-wide text-[#8a8178]">{label}</div>
      <div className="text-sm text-[#1a1612]">{value}</div>
    </div>
  );
}

function DetailBlock({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <section>
      <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-[#706961]">{label}</h3>
      {children}
    </section>
  );
}

function ChipList({ items }: { items: string[] }) {
  if (!items.length) return <div className="text-xs text-[#8a8178]">None</div>;
  return (
    <div className="flex flex-wrap gap-1.5">
      {items.map((item) => (
        <span key={item} className="rounded-md bg-[#f4f1ec] px-2 py-1 text-[11px] text-[#554d45]">
          {item}
        </span>
      ))}
    </div>
  );
}

function LineList({ items, empty }: { items: string[]; empty: string }) {
  if (!items.length) return <div className="text-xs text-[#8a8178]">{empty}</div>;
  return (
    <ul className="space-y-1.5 text-sm leading-6 text-[#554d45]">
      {items.map((item) => (
        <li key={item}>{item}</li>
      ))}
    </ul>
  );
}
