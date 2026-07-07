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
    : agentItems.filter(item => (item.categories as readonly string[]).includes(activeFilter));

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
                    {agent.connected ? "已接入" : "候选能力"}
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
                <span className="use-agent-card-stats">starter profile</span>
                <button
                  className="use-agent-card-btn"
                  onClick={() => router.push(`/use?request=${encodeURIComponent(`我想使用 ${agent.name}：${agent.description}`)}`)}
                >
                  匹配
                </button>
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}
