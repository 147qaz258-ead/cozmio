"use client";

import { useState } from "react";
import { useRouter } from "next/navigation";
import { agentItems } from "@/lib/cozmio-data";

const categories = ["全部", "代码", "研究", "设计", "自动化"];

export function AgentGrid() {
  const [activeFilter, setActiveFilter] = useState("全部");
  const router = useRouter();

  const filteredAgents = activeFilter === "全部"
    ? agentItems
    : agentItems.filter(item => item.categories.includes(activeFilter as any));

  return (
    <div className="flex flex-col h-full">
      {/* Category Filters */}
      <div className="use-filters">
        {categories.map(cat => (
          <button
            key={cat}
            onClick={() => setActiveFilter(cat)}
            className={`use-filter-chip ${activeFilter === cat ? "active" : ""}`}
          >
            {cat}
          </button>
        ))}
      </div>

      {/* Grid */}
      <div className="use-agents-grid">
        {filteredAgents.map((agent) => {
          const Icon = agent.icon;
          return (
            <div key={agent.name} className="use-agent-card">
              <div className="use-agent-card-header">
                <div className="use-agent-card-icon">
                  <Icon className="h-5 w-5 text-[#1a1612]" />
                </div>
                <div className="flex-1 min-w-0">
                  <div className="use-agent-card-name truncate">{agent.name}</div>
                  <div className={`use-agent-card-status ${agent.connected ? "" : "offline"}`}>
                    {agent.connected ? "在线" : "待接入"}
                  </div>
                </div>
              </div>
              
              <p className="use-agent-card-desc">{agent.description}</p>
              
              <div className="use-agent-card-tags">
                {agent.tags.map(tag => (
                  <span key={tag} className="use-agent-tag">{tag}</span>
                ))}
              </div>

              <div className="use-agent-card-action">
                <span className="use-agent-card-stats">{agent.cases} 次交付</span>
                <button
                  className="use-agent-card-btn"
                  onClick={() => router.push(`/use/tasks/new?agent=${encodeURIComponent(agent.name)}`)}
                  disabled={!agent.connected}
                  style={!agent.connected ? { opacity: 0.5, cursor: "not-allowed" } : undefined}
                >
                  {agent.connected ? "开始" : "待接入"}
                </button>
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}
