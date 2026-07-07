import Link from "next/link";
import { ArrowRight, BookOpen, Cpu, Database, Download, Monitor, ShieldCheck, Sparkles, Zap } from "lucide-react";
import { siteConfig } from "@/lib/site-config";
import { agentItems } from "@/lib/cozmio-data";
import { CozButton, CozSection } from "./Primitives";
import { CozPageShell } from "./Shell";
import { AgentFinder } from "@/components/use/AgentFinder";

function SectionHeader({
  label,
  title,
  subtitle,
}: {
  label: string;
  title: string;
  subtitle?: string;
}) {
  return (
    <div>
      <div className="paper-label">{label}</div>
      <h2 className="paper-section-title">{title}</h2>
      {subtitle && <p className="paper-subtitle">{subtitle}</p>}
    </div>
  );
}

function HeroNetworkDiagram() {
  const nodes = [
    { x: 78, y: 86, label: "Desktop" },
    { x: 268, y: 64, label: "Finder" },
    { x: 374, y: 208, label: "Agent" },
    { x: 168, y: 286, label: "Memory" },
  ];

  return (
    <figure>
      <div className="paper-diagram p-5">
        <svg viewBox="0 0 460 360" className="h-auto w-full" role="img" aria-label="Cozmio Agent network diagram">
          <defs>
            <linearGradient id="homeLine" x1="60" y1="70" x2="400" y2="280" gradientUnits="userSpaceOnUse">
              <stop stopColor="#2D5DA1" />
              <stop offset="1" stopColor="#9C7B4A" />
            </linearGradient>
          </defs>
          <rect x="12" y="12" width="436" height="336" fill="none" stroke="rgba(26,24,22,.12)" />
          <path className="paper-dash" d="M78 86 C168 18 258 18 374 208 C330 306 238 322 168 286 C88 246 48 168 78 86Z" fill="none" stroke="url(#homeLine)" strokeWidth="1.6" />
          <path d="M78 86 L268 64 L374 208 L168 286 Z" fill="rgba(45,93,161,.05)" stroke="rgba(45,93,161,.16)" />
          <circle className="paper-pulse" cx="268" cy="64" r="34" fill="rgba(45,93,161,.09)" />
          <circle className="paper-pulse" cx="374" cy="208" r="38" fill="rgba(156,123,74,.1)" />
          {nodes.map((node) => (
            <g key={node.label}>
              <rect x={node.x - 52} y={node.y - 23} width="104" height="46" fill="#FAF8F3" stroke="rgba(26,24,22,.18)" />
              <circle cx={node.x - 34} cy={node.y} r="4" fill="#2D5DA1" />
              <text x={node.x - 20} y={node.y + 4} fill="#1A1816" fontSize="12" fontFamily="Inter, sans-serif">{node.label}</text>
            </g>
          ))}
          <g fill="#1A1816" opacity=".34">
            {Array.from({ length: 22 }).map((_, index) => (
              <circle key={index} cx={42 + (index * 37) % 360} cy={42 + (index * 53) % 260} r="1.3" />
            ))}
          </g>
        </svg>
      </div>
      <figcaption className="paper-caption">Fig. 01 / Public request, local context, agent capability and evidence loop.</figcaption>
    </figure>
  );
}

function NetworkArchitecture() {
  return (
    <div className="paper-diagram p-5">
      <svg viewBox="0 0 920 360" className="min-w-[680px]" role="img" aria-label="Agent network architecture">
        {["Request", "Match", "Desktop Node", "Executor", "Evidence"].map((label, index) => {
          const x = 90 + index * 180;
          return (
            <g key={label}>
              {index < 4 && <path className="paper-dash" d={`M${x + 62} 180 L${x + 118} 180`} stroke="#2D5DA1" strokeWidth="1.4" />}
              <rect x={x - 62} y="118" width="124" height="124" fill="#FAF8F3" stroke="rgba(26,24,22,.18)" />
              <text x={x} y="176" textAnchor="middle" fill="#1A1816" fontSize="15" fontFamily="Source Serif 4, Georgia, serif">{label}</text>
              <text x={x} y="200" textAnchor="middle" fill="rgba(26,24,22,.5)" fontSize="11" fontFamily="Inter, sans-serif">0{index + 1}</text>
            </g>
          );
        })}
      </svg>
    </div>
  );
}

function HeroSection() {
  return (
    <CozSection className="paper-hero">
      <div>
        <div className="paper-label">COZMIO / AGENT BUILD NETWORK</div>
        <h1 className="paper-hero-title">为 Agent 智能构建基础设施。</h1>
        <p className="mt-7 text-[17px] leading-8">
          Cozmio 把一句自然语言请求连接到合适的 Agent、本地桌面节点、执行工具和可追溯证据。网页端负责发现与承接，桌面端负责进入真实工作现场。
        </p>
        <div className="mt-9 flex flex-wrap gap-3">
          <CozButton href="/use">用一句话匹配 Agent<ArrowRight className="h-4 w-4" /></CozButton>
          <CozButton href="/desktop" variant="light">查看 Desktop Node</CozButton>
        </div>
      </div>
      <HeroNetworkDiagram />
    </CozSection>
  );
}

function ResearchSection() {
  const papers = [
    ["Working Paper 01", "Agent 网络中的多智能体协作与任务分配机制", "任务描述、能力边界、执行端状态和证据记录之间的匹配框架。"],
    ["Working Paper 02", "桌面节点的上下文感知与执行链设计", "本地观察、长期记忆、文件环境和外部执行器如何被安全接入。"],
    ["Working Paper 03", "证据优先的 Agent 交付验证框架", "把结果、来源、运行轨迹和失败边界作为交付验收的一部分。"],
  ];

  return (
    <CozSection className="paper-section-tight" id="research">
      <div className="mb-10 flex flex-col justify-between gap-5 md:flex-row md:items-end">
        <SectionHeader
          label="Selected Papers"
          title="研究与博客，不是装饰页。"
          subtitle="首页只展示精选入口，完整文章和卷号内容继续由现有 /blog CMS 页面承载。"
        />
        <Link href="/blog" className="paper-link inline-flex items-center gap-2 text-sm font-semibold">
          进入博客 <ArrowRight className="h-4 w-4" />
        </Link>
      </div>
      <div className="grid gap-4 md:grid-cols-3">
        {papers.map(([meta, title, body]) => (
          <Link key={title} href="/blog" className="paper-card block p-6">
            <span className="paper-tag">{meta}</span>
            <h3 className="mt-8 text-2xl leading-tight text-[var(--coz-fg)]">{title}</h3>
            <p className="mt-4 text-sm leading-7">{body}</p>
          </Link>
        ))}
      </div>
    </CozSection>
  );
}

function CapabilitiesSection() {
  const icons = [Monitor, Cpu, BookOpen, Sparkles, Zap, Database];
  return (
    <CozSection className="paper-section-tight" id="capabilities">
      <SectionHeader
        label="Agent Capabilities"
        title="从静态目录，变成一句话匹配。"
        subtitle="Starter profiles 仍然是候选能力库，真实使用时由 Agent Finder 返回排序、理由、限制和下一步动作。"
      />
      <div className="mt-10 grid gap-4 md:grid-cols-2 lg:grid-cols-3">
        {agentItems.slice(0, 6).map((agent, index) => {
          const Icon = icons[index % icons.length];
          return (
            <article key={agent.name} className="paper-card p-6">
              <Icon className="h-7 w-7 text-[var(--coz-blue)]" />
              <h3 className="mt-6 text-2xl text-[var(--coz-fg)]">{agent.name}</h3>
              <p className="mt-3 text-sm leading-7">{agent.description}</p>
              <div className="mt-5 flex flex-wrap gap-2">
                {agent.tags.slice(0, 3).map((tag) => <span key={tag} className="paper-tag">{tag}</span>)}
              </div>
            </article>
          );
        })}
      </div>
    </CozSection>
  );
}

function FinderSection() {
  return (
    <CozSection className="paper-section-tight" id="finder">
      <SectionHeader
        label="Live Matching"
        title="把网页门面接到真实交互。"
        subtitle="公开访客可以先预览，登录用户继续承接完整结果和任务创建流程。"
      />
      <div className="mt-10">
        <AgentFinder variant="module" />
      </div>
    </CozSection>
  );
}

function PhilosophySection() {
  const pillars = [
    ["Desktop-first", "核心能力必须进入真实电脑环境，而不是停在聊天窗口。", Monitor],
    ["Evidence-first", "Agent 输出需要来源、限制、轨迹和可验收结果。", ShieldCheck],
    ["Local-first", "长期记忆和执行上下文优先由本地节点掌控。", Database],
  ];
  return (
    <CozSection className="paper-section-tight" id="philosophy">
      <SectionHeader label="Our Approach" title="克制的界面，清楚的能力边界。" />
      <div className="mt-10 grid gap-4 md:grid-cols-3">
        {pillars.map(([title, body, Icon]) => (
          <div key={title as string} className="paper-card p-6">
            <Icon className="h-6 w-6 text-[var(--coz-accent)]" />
            <h3 className="mt-7 text-2xl text-[var(--coz-fg)]">{title as string}</h3>
            <p className="mt-4 text-sm leading-7">{body as string}</p>
          </div>
        ))}
      </div>
    </CozSection>
  );
}

function NetworkSection() {
  return (
    <CozSection className="paper-section-tight" id="network">
      <div className="grid gap-10 lg:grid-cols-[0.8fr_1.2fr] lg:items-center">
        <SectionHeader
          label="Network Architecture"
          title="网页发现，桌面执行，证据回流。"
          subtitle="这条链路保留了产品的核心：找到合适 Agent 后，下一步必须能进入真实执行环境，而不是只给一个名字。"
        />
        <div className="overflow-x-auto">
          <NetworkArchitecture />
          <div className="paper-caption">Fig. 02 / Request-to-evidence path used by public preview and logged-in task creation.</div>
        </div>
      </div>
    </CozSection>
  );
}

function DesktopTeaser() {
  return (
    <CozSection className="paper-section-tight" id="desktop">
      <div className="paper-card grid gap-8 p-7 md:grid-cols-[1fr_0.75fr] md:p-10">
        <div>
          <div className="paper-label">Desktop Node</div>
          <h2 className="mt-3 max-w-2xl text-4xl leading-tight md:text-5xl">你的电脑，是 Agent 网络的本地节点。</h2>
          <p className="mt-5 text-base leading-8">
            Desktop Node 负责观察窗口与文件、沉淀长期记忆、连接 Codex/Claude Code 等执行器，并把网页端的匹配结果落到可执行任务。
          </p>
          <div className="mt-7 flex flex-wrap gap-3">
            <CozButton href="/desktop">了解 Desktop Node<ArrowRight className="h-4 w-4" /></CozButton>
            <CozButton href={siteConfig.downloads.windows} variant="light">下载 Windows<Download className="h-4 w-4" /></CozButton>
          </div>
        </div>
        <div className="paper-diagram p-5">
          <svg viewBox="0 0 360 260" className="h-auto w-full" role="img" aria-label="Desktop node loop">
            <rect x="34" y="36" width="292" height="188" fill="#FAF8F3" stroke="rgba(26,24,22,.18)" />
            <path className="paper-dash" d="M84 166 C112 82 240 70 278 138 C306 188 210 218 126 190" fill="none" stroke="#2D5DA1" strokeWidth="1.5" />
            {[
              ["O", 86, 166],
              ["R", 152, 90],
              ["M", 250, 110],
              ["E", 244, 188],
            ].map(([label, x, y]) => (
              <g key={label as string}>
                <circle cx={x as number} cy={y as number} r="24" fill="#F0EDE6" stroke="rgba(26,24,22,.16)" />
                <text x={x as number} y={(y as number) + 5} textAnchor="middle" fill="#1A1816" fontSize="16" fontFamily="Source Serif 4, Georgia, serif">{label}</text>
              </g>
            ))}
          </svg>
        </div>
      </div>
    </CozSection>
  );
}

function CasesSection() {
  const cases = [
    ["Web 应用", "多租户 SaaS 管理平台", "产品拆解、代码实现、部署与文档交付。"],
    ["研究", "销售数据分析与预测", "数据清洗、洞察生成、报告结构化。"],
    ["设计", "品牌官网与设计系统", "视觉系统、前端组件、动效验收。"],
  ];
  return (
    <CozSection className="paper-section-tight" id="cases">
      <div className="mb-10 flex flex-col justify-between gap-5 md:flex-row md:items-end">
        <SectionHeader label="Case Studies" title="场景保留，但不抢主叙事。" />
        <Link href="/cases" className="paper-link inline-flex items-center gap-2 text-sm font-semibold">
          查看案例 <ArrowRight className="h-4 w-4" />
        </Link>
      </div>
      <div className="grid gap-4 md:grid-cols-3">
        {cases.map(([tag, title, body]) => (
          <Link key={title} href="/cases" className="paper-card block p-6">
            <span className="paper-tag">{tag}</span>
            <h3 className="mt-8 text-2xl text-[var(--coz-fg)]">{title}</h3>
            <p className="mt-4 text-sm leading-7">{body}</p>
            <span className="mt-6 inline-flex items-center gap-2 text-sm font-semibold text-[var(--coz-blue)]">
              查看链路 <ArrowRight className="h-4 w-4" />
            </span>
          </Link>
        ))}
      </div>
    </CozSection>
  );
}

function CtaSection() {
  return (
    <CozSection className="paper-section-tight">
      <div className="paper-card flex flex-col justify-between gap-8 p-8 md:flex-row md:items-center md:p-10">
        <div>
          <div className="paper-label">Next Step</div>
          <h2 className="mt-3 text-4xl leading-tight">从一句话开始，让 Agent 进入真实工作现场。</h2>
          <p className="mt-4 text-base leading-8">公开预览、登录承接、桌面执行和博客研究入口都保留在同一条产品路径里。</p>
        </div>
        <div className="flex shrink-0 flex-wrap gap-3">
          <CozButton href="/use">开始匹配<ArrowRight className="h-4 w-4" /></CozButton>
          <CozButton href="/blog" variant="light">阅读博客</CozButton>
        </div>
      </div>
    </CozSection>
  );
}

export function HomePage() {
  return (
    <CozPageShell>
      <HeroSection />
      <ResearchSection />
      <CapabilitiesSection />
      <FinderSection />
      <PhilosophySection />
      <NetworkSection />
      <DesktopTeaser />
      <CasesSection />
      <CtaSection />
    </CozPageShell>
  );
}
