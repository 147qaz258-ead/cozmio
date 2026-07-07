/**
 * MarketPanel — 专家市场页面
 *
 * 从 MarketView.js 完整翻译：
 * 搜索栏 + 三Tab切换(专家/技能/连接器) + 精选场景 + 专家网格 + 过滤标签
 */

import { useState } from "react";
import {
  Search,
  Star,
  Code2,
  Plug,
} from "lucide-react";
import { ConnectorPanel } from "./ConnectorPanel";

// ── 精选场景数据 ─────────────────────────────────────────────

const FEATURED_SCENARIOS = [
  {
    name: "代码审查助手",
    description: "自动审查代码变更，提供改进建议",
    experts: ["Claude", "GPT-4", "DeepSeek"],
    color: "#C96442",
  },
  {
    name: "文档写作工坊",
    description: "技术文档、API 说明、用户手册一键生成",
    experts: ["Claude", "Gemini"],
    color: "#2D8A4E",
  },
  {
    name: "数据分析专家",
    description: "数据清洗、可视化、统计分析全流程",
    experts: ["GPT-4", "CodeLlama"],
    color: "#D4A843",
  },
];

// ── 专家卡片数据 ─────────────────────────────────────────────

const EXPERT_CARDS = [
  { name: "Claude", desc: "通用推理与代码生成，擅长长文本理解和多步骤任务", tags: ["推理", "代码", "写作"], color: "#C96442" },
  { name: "GPT-4", desc: "多模态理解，强大的指令遵循和创意生成", tags: ["多模态", "推理", "翻译"], color: "#2D8A4E" },
  { name: "DeepSeek Coder", desc: "专注代码生成和理解，支持多种编程语言", tags: ["代码", "补全", "调试"], color: "#3898EC" },
  { name: "Llama 3", desc: "开源大模型，本地部署，隐私优先", tags: ["开源", "本地", "隐私"], color: "#D4A843" },
  { name: "Gemini", desc: "Google 多模态模型，擅长图片理解和搜索", tags: ["多模态", "搜索", "图片"], color: "#B53333" },
  { name: "CodeLlama", desc: "Meta 代码专用模型，支持长上下文代码补全", tags: ["代码", "补全", "长上下文"], color: "#8B5CF6" },
];

const FILTER_TAGS = ["全部", "推理", "代码", "写作", "多模态", "开源", "本地", "搜索"];

// ── Tab 定义 ─────────────────────────────────────────────────

const TABS = [
  { key: "expert", label: "专家", icon: Star },
  { key: "skill", label: "技能", icon: Code2 },
  { key: "connector", label: "连接器", icon: Plug },
] as const;

type TabKey = (typeof TABS)[number]["key"];

// ── 组件 ─────────────────────────────────────────────────────

export function MarketPanel() {
  const [activeTab, setActiveTab] = useState<TabKey>("expert");
  const [activeFilter, setActiveFilter] = useState("全部");
  const [searchText, setSearchText] = useState("");

  const filteredExperts =
    activeFilter === "全部"
      ? EXPERT_CARDS
      : EXPERT_CARDS.filter((e) => e.tags.includes(activeFilter));

  const searchFiltered = searchText
    ? filteredExperts.filter(
        (e) =>
          e.name.toLowerCase().includes(searchText.toLowerCase()) ||
          e.desc.toLowerCase().includes(searchText.toLowerCase()) ||
          e.tags.some((t) => t.includes(searchText))
      )
    : filteredExperts;

  return (
    <div className="flex h-full flex-col overflow-hidden">
      {/* 头部 */}
      <div className="border-b border-border px-6 py-4">
        <div className="flex items-start justify-between gap-4">
          <div>
            <div className="text-[11px] font-semibold uppercase tracking-widest text-fg-tertiary">
              MARKETPLACE
            </div>
            <h1 className="mt-1 text-xl font-bold text-fg">专家</h1>
            <p className="mt-0.5 text-sm text-fg-secondary">
              发现、连接和管理你的 AI 专家与技能
            </p>
          </div>
          <div className="flex items-center gap-2">
            {/* 搜索栏 */}
            <div className="flex items-center gap-2 rounded-[var(--radius-sm)] border border-border bg-surface px-3 py-2">
              <Search className="h-4 w-4 text-fg-tertiary" />
              <input
                type="text"
                value={searchText}
                onChange={(e) => setSearchText(e.target.value)}
                placeholder="搜索专家、技能..."
                className="w-48 bg-transparent text-sm text-fg outline-none placeholder:text-fg-tertiary"
              />
            </div>
            <button className="rounded-[var(--radius-sm)] border border-border bg-surface px-3 py-2 text-xs font-medium text-fg-secondary hover:bg-warm-200 hover:border-warm-400 transition-colors">
              我的专家
            </button>
          </div>
        </div>

        {/* Tab 切换 */}
        <div className="mt-4 flex gap-1">
          {TABS.map((tab) => {
            const Icon = tab.icon;
            const isActive = activeTab === tab.key;
            return (
              <button
                key={tab.key}
                onClick={() => setActiveTab(tab.key)}
                className={[
                  "flex items-center gap-1.5 rounded-[var(--radius-sm)] px-4 py-2 text-sm font-medium transition-colors",
                  isActive
                    ? "bg-surface border border-border text-fg"
                    : "text-fg-tertiary hover:bg-warm-200 hover:text-fg",
                ].join(" ")}
              >
                <Icon className="h-4 w-4" />
                {tab.label}
              </button>
            );
          })}
        </div>
      </div>

      {/* 内容 */}
      <div className="min-h-0 flex-1 overflow-y-auto px-6 py-5">
        {activeTab === "expert" ? (
          <ExpertContent
            experts={searchFiltered}
            activeFilter={activeFilter}
            onFilterChange={setActiveFilter}
          />
        ) : activeTab === "connector" ? (
          <ConnectorPanel />
        ) : (
          <PlaceholderContent tab={activeTab} />
        )}
      </div>
    </div>
  );
}

// ── 专家内容 ─────────────────────────────────────────────────

function ExpertContent({
  experts,
  activeFilter,
  onFilterChange,
}: {
  experts: typeof EXPERT_CARDS;
  activeFilter: string;
  onFilterChange: (tag: string) => void;
}) {
  return (
    <div className="space-y-6">
      {/* 精选场景 */}
      <section>
        <h2 className="mb-3 text-sm font-semibold text-fg">精选场景</h2>
        <div className="grid gap-3 lg:grid-cols-3">
          {FEATURED_SCENARIOS.map((s) => (
            <div
              key={s.name}
              className="overflow-hidden rounded-[var(--radius-md)] border border-border bg-surface"
            >
              <div
                className="h-1.5"
                style={{ background: s.color }}
              />
              <div className="p-4">
                <div className="text-sm font-semibold text-fg">{s.name}</div>
                <p className="mt-1 text-xs text-fg-secondary">
                  {s.description}
                </p>
                <div className="mt-2 flex flex-wrap gap-1">
                  {s.experts.map((e) => (
                    <span
                      key={e}
                      className="rounded-[var(--radius-xs)] bg-warm-100 px-2 py-0.5 text-xs font-medium text-fg-tertiary"
                    >
                      {e}
                    </span>
                  ))}
                </div>
              </div>
            </div>
          ))}
        </div>
      </section>

      {/* 专家列表 */}
      <section>
        <h2 className="mb-3 text-sm font-semibold text-fg">专家</h2>
        {/* 过滤标签 */}
        <div className="mb-4 flex flex-wrap gap-1.5">
          {FILTER_TAGS.map((tag) => (
            <button
              key={tag}
              onClick={() => onFilterChange(tag)}
              className={[
                "rounded-full px-3 py-1 text-xs font-medium transition-colors",
                activeFilter === tag
                  ? "bg-primary-soft text-primary"
                  : "text-fg-tertiary hover:bg-warm-200 hover:text-fg",
              ].join(" ")}
            >
              {tag}
            </button>
          ))}
        </div>

        {/* 专家网格 */}
        <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
          {experts.map((e) => (
            <div
              key={e.name}
              className="rounded-[var(--radius-md)] border border-border bg-surface p-4 transition-colors hover:border-warm-400"
            >
              <div className="flex items-start gap-3">
                <div
                  className="flex h-10 w-10 shrink-0 items-center justify-center rounded-full text-sm font-bold text-white"
                  style={{ background: e.color }}
                >
                  {e.name.charAt(0)}
                </div>
                <div className="min-w-0 flex-1">
                  <div className="text-sm font-semibold text-fg">{e.name}</div>
                  <p className="mt-0.5 text-xs leading-relaxed text-fg-secondary">
                    {e.desc}
                  </p>
                </div>
              </div>
              <div className="mt-3 flex flex-wrap gap-1">
                {e.tags.map((t) => (
                  <span
                    key={t}
                    className="rounded-[var(--radius-xs)] bg-warm-50 px-2 py-0.5 text-xs font-medium text-fg-tertiary"
                  >
                    {t}
                  </span>
                ))}
              </div>
            </div>
          ))}
        </div>
      </section>
    </div>
  );
}

// ── 占位符内容 ───────────────────────────────────────────────

function PlaceholderContent({ tab }: { tab: TabKey }) {
  const labels: Record<string, string> = {
    skill: "技能",
    connector: "连接器",
  };
  const label = labels[tab] || tab;
  const Icon = tab === "skill" ? Code2 : Plug;

  return (
    <div className="flex flex-col items-center py-16 text-center">
      <div className="mb-4 flex h-16 w-16 items-center justify-center rounded-full bg-warm-100">
        <Icon className="h-8 w-8 text-primary" />
      </div>
      <h3 className="text-lg font-semibold text-fg">{label}市场</h3>
      <p className="mt-2 text-sm text-fg-secondary">
        {label}市场正在建设中，敬请期待。
      </p>
      <p className="mt-1 text-xs text-fg-muted">
        后续将支持自定义{label}和外部{tab === "skill" ? "技能" : "连接器"}
        的浏览、安装和管理。
      </p>
    </div>
  );
}
