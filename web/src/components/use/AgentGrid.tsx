"use client";

const agents = [
  {
    id: "a1",
    icon: "🔍",
    name: "代码审查助手",
    description: "自动审查代码质量、安全漏洞和最佳实践",
    tags: ["代码", "安全"],
    usageCount: 1280,
  },
  {
    id: "a2",
    icon: "📝",
    name: "文档翻译 Agent",
    description: "多语言文档翻译与本地化，保持技术术语准确",
    tags: ["翻译", "文档"],
    usageCount: 960,
  },
  {
    id: "a3",
    icon: "📊",
    name: "数据分析专家",
    description: "数据清洗、可视化和洞察报告生成",
    tags: ["数据", "分析"],
    usageCount: 2100,
  },
  {
    id: "a4",
    icon: "🎨",
    name: "UI 设计助手",
    description: "界面设计建议、原型生成和设计系统维护",
    tags: ["设计", "UI"],
    usageCount: 750,
  },
  {
    id: "a5",
    icon: "🧪",
    name: "测试工程师",
    description: "自动化测试用例生成、回归测试和质量报告",
    tags: ["测试", "QA"],
    usageCount: 640,
  },
  {
    id: "a6",
    icon: "📦",
    name: "部署运维 Agent",
    description: "CI/CD 流水线配置、容器编排和监控告警",
    tags: ["DevOps", "部署"],
    usageCount: 890,
  },
  {
    id: "a7",
    icon: "🧠",
    name: "知识库管理",
    description: "文档整理、知识图谱构建和智能检索",
    tags: ["知识", "检索"],
    usageCount: 1540,
  },
  {
    id: "a8",
    icon: "💬",
    name: "客服对话 Agent",
    description: "智能客服、工单分类和自动回复",
    tags: ["客服", "对话"],
    usageCount: 3200,
  },
  {
    id: "a9",
    icon: "🔐",
    name: "安全审计助手",
    description: "安全漏洞扫描、合规检查和风险评估",
    tags: ["安全", "审计"],
    usageCount: 430,
  },
];

interface AgentGridProps {
  filter?: string;
}

export function AgentGrid({ filter }: AgentGridProps) {
  const filtered = filter && filter !== "全部"
    ? agents.filter((a) => a.tags.some((t) => t === filter))
    : agents;

  return (
    <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
      {filtered.map((agent) => (
        <article
          key={agent.id}
          className="group cursor-pointer rounded-xl border border-[#e5e5e5] bg-white p-5 transition hover:border-[#d4d4d4] hover:shadow-[0_4px_12px_rgba(0,0,0,0.06)]"
        >
          <div className="flex items-start gap-3">
            <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-lg bg-[#f7f7f8] text-xl">
              {agent.icon}
            </div>
            <div className="min-w-0 flex-1">
              <h3 className="truncate text-sm font-semibold text-[#1a1612]">{agent.name}</h3>
              <p className="mt-1 line-clamp-2 text-xs leading-5 text-[#6b6259]">{agent.description}</p>
            </div>
          </div>
          <div className="mt-4 flex items-center justify-between">
            <div className="flex gap-1.5">
              {agent.tags.map((tag) => (
                <span
                  key={tag}
                  className="rounded-md bg-[#f7f7f8] px-2 py-0.5 text-[11px] font-medium text-[#6b6259]"
                >
                  {tag}
                </span>
              ))}
            </div>
            <span className="text-xs text-[#a09888]">{agent.usageCount.toLocaleString()} 次使用</span>
          </div>
        </article>
      ))}
    </div>
  );
}
