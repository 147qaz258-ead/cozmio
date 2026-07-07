import { ArrowRight, CheckCircle2, Code2, Database, Download, HardDrive, Lock, Monitor, Network, ShieldCheck, TerminalSquare, Zap } from "lucide-react";
import { siteConfig } from "@/lib/site-config";
import { CozButton, CozSection } from "./Primitives";
import { CozPageShell } from "./Shell";

function SectionHeader({ label, title, subtitle }: { label: string; title: string; subtitle?: string }) {
  return (
    <div>
      <div className="paper-label">{label}</div>
      <h2 className="paper-section-title">{title}</h2>
      {subtitle && <p className="paper-subtitle">{subtitle}</p>}
    </div>
  );
}

function DesktopHeroDiagram() {
  return (
    <figure>
      <div className="paper-diagram p-5">
        <svg viewBox="0 0 480 360" className="h-auto w-full" role="img" aria-label="Desktop Node interface diagram">
          <rect x="28" y="42" width="424" height="260" fill="#FAF8F3" stroke="rgba(26,24,22,.18)" />
          <rect x="52" y="70" width="376" height="38" fill="#F0EDE6" stroke="rgba(26,24,22,.12)" />
          <circle cx="74" cy="89" r="4" fill="#2D5DA1" />
          <circle cx="90" cy="89" r="4" fill="#9C7B4A" />
          <text x="116" y="94" fill="#1A1816" fontSize="12" fontFamily="Inter, sans-serif">Cozmio Desktop Node</text>
          <rect x="62" y="134" width="144" height="122" fill="#F8F5EF" stroke="rgba(26,24,22,.14)" />
          <rect x="226" y="134" width="190" height="32" fill="#F8F5EF" stroke="rgba(26,24,22,.14)" />
          <rect x="226" y="184" width="190" height="32" fill="#F8F5EF" stroke="rgba(26,24,22,.14)" />
          <rect x="226" y="234" width="190" height="32" fill="#F8F5EF" stroke="rgba(26,24,22,.14)" />
          <path className="paper-dash" d="M134 194 C180 116 306 106 360 150 C408 190 362 254 278 252 C210 250 172 222 134 194Z" fill="none" stroke="#2D5DA1" strokeWidth="1.5" />
          <g className="paper-pulse">
            <circle cx="134" cy="194" r="25" fill="rgba(45,93,161,.08)" />
            <circle cx="134" cy="194" r="7" fill="#2D5DA1" />
          </g>
          <text x="82" y="158" fill="rgba(26,24,22,.52)" fontSize="11" fontFamily="Inter, sans-serif">Observe</text>
          <text x="246" y="155" fill="#1A1816" fontSize="12" fontFamily="Inter, sans-serif">Memory spine</text>
          <text x="246" y="205" fill="#1A1816" fontSize="12" fontFamily="Inter, sans-serif">Agent routing</text>
          <text x="246" y="255" fill="#1A1816" fontSize="12" fontFamily="Inter, sans-serif">Executor bridge</text>
        </svg>
      </div>
      <figcaption className="paper-caption">Fig. 01 / Local node interface for observation, memory, routing and execution.</figcaption>
    </figure>
  );
}

function Hero() {
  return (
    <CozSection className="paper-hero">
      <div>
        <div className="paper-label">COZMIO DESKTOP NODE</div>
        <h1 className="paper-hero-title">你的电脑，Agent 网络的本地节点。</h1>
        <p className="mt-7 text-[17px] leading-8">
          Desktop Node 把网页端的一句话匹配落到真实工作环境：观察窗口和文件，保留长期记忆，连接执行端，并把每次结果变成可追溯证据。
        </p>
        <div className="mt-9 flex flex-wrap gap-3">
          <CozButton href={siteConfig.downloads.windows}>下载 Desktop App<Download className="h-4 w-4" /></CozButton>
          <CozButton href="/use" variant="light">用一句话匹配 Agent<ArrowRight className="h-4 w-4" /></CozButton>
        </div>
      </div>
      <DesktopHeroDiagram />
    </CozSection>
  );
}

function OrmeSection() {
  const steps = [
    ["Observe", "读取窗口、文件、项目现场和任务变化。", Monitor],
    ["Remember", "把长期记忆和关键事实保留来源。", Database],
    ["Match", "把当前目标路由到合适 Agent。", Network],
    ["Execute", "交给本地执行端继续交付。", TerminalSquare],
  ];
  return (
    <CozSection className="paper-section-tight" id="orme">
      <SectionHeader
        label="ORME Loop"
        title="Observe → Remember → Match → Execute"
        subtitle="桌面端不是一个附属下载按钮，而是网页端 Agent Finder 能进入真实工作的原因。"
      />
      <div className="mt-10 overflow-x-auto">
        <div className="paper-diagram min-w-[780px] p-8">
          <div className="grid grid-cols-4 gap-5">
            {steps.map(([title, body, Icon], index) => (
              <div key={title as string} className="relative">
                {index < steps.length - 1 && <div className="absolute left-[calc(100%-6px)] top-10 h-px w-6 bg-[var(--coz-border-strong)]" />}
                <div className="paper-card h-full p-5">
                  <div className="flex items-center justify-between">
                    <Icon className="h-6 w-6 text-[var(--coz-blue)]" />
                    <span className="paper-label">0{index + 1}</span>
                  </div>
                  <h3 className="mt-8 text-2xl text-[var(--coz-fg)]">{title as string}</h3>
                  <p className="mt-3 text-sm leading-7">{body as string}</p>
                </div>
              </div>
            ))}
          </div>
        </div>
      </div>
    </CozSection>
  );
}

function ExecutorsSection() {
  const executors = [
    ["Claude Code", "代码执行、重构、调试与问题定位。", Code2, "available"],
    ["Codex", "工程实施、文件编辑和验证闭环。", TerminalSquare, "available"],
    ["Gemini", "多模态检查、长上下文研究和辅助审阅。", Zap, "adapter"],
    ["Custom CLI", "接入团队自己的脚本、工具和自动化命令。", HardDrive, "adapter"],
  ];
  return (
    <CozSection className="paper-section-tight" id="executors">
      <SectionHeader
        label="Executor Integrations"
        title="执行端是能力，不是页面装饰。"
        subtitle="Cozmio Desktop Node 的核心价值，是把 Agent 推荐连接到真实工具链。"
      />
      <div className="mt-10 grid gap-4 md:grid-cols-2">
        {executors.map(([title, body, Icon, status]) => (
          <article key={title as string} className="paper-card flex gap-5 p-6">
            <Icon className="h-8 w-8 shrink-0 text-[var(--coz-blue)]" />
            <div>
              <div className="flex flex-wrap items-center gap-3">
                <h3 className="text-2xl text-[var(--coz-fg)]">{title as string}</h3>
                <span className="paper-tag">{status as string}</span>
              </div>
              <p className="mt-3 text-sm leading-7">{body as string}</p>
            </div>
          </article>
        ))}
      </div>
    </CozSection>
  );
}

function ArchitectureSection() {
  return (
    <CozSection className="paper-section-tight" id="architecture">
      <div className="grid gap-10 lg:grid-cols-[0.82fr_1.18fr] lg:items-center">
        <SectionHeader
          label="Local Node Architecture"
          title="本地上下文层、记忆层、执行层保持分离。"
          subtitle="界面必须让用户知道 Cozmio 在连接哪些能力，也必须明确哪些能力只是候选或等待接入。"
        />
        <div className="overflow-x-auto">
          <div className="paper-diagram p-6">
            <svg viewBox="0 0 780 360" className="min-w-[680px]" role="img" aria-label="Desktop local node architecture">
              {[
                ["Web", 90, 90],
                ["Agent Finder", 310, 90],
                ["Desktop Node", 530, 90],
                ["Memory", 220, 238],
                ["Executors", 450, 238],
                ["Evidence", 640, 238],
              ].map(([label, x, y]) => (
                <g key={label as string}>
                  <rect x={(x as number) - 74} y={(y as number) - 35} width="148" height="70" fill="#FAF8F3" stroke="rgba(26,24,22,.18)" />
                  <text x={x as number} y={(y as number) + 5} textAnchor="middle" fill="#1A1816" fontSize="14" fontFamily="Source Serif 4, Georgia, serif">{label as string}</text>
                </g>
              ))}
              {[
                "M164 90 L236 90",
                "M384 90 L456 90",
                "M530 125 L450 203",
                "M530 125 L640 203",
                "M310 125 L220 203",
                "M450 238 L566 238",
              ].map((path) => <path key={path} className="paper-dash" d={path} fill="none" stroke="#2D5DA1" strokeWidth="1.4" />)}
            </svg>
          </div>
          <div className="paper-caption">Fig. 02 / Separated surfaces for discovery, local state, execution and evidence.</div>
        </div>
      </div>
    </CozSection>
  );
}

function TrustSection() {
  const items = [
    ["本地优先", "数据与记忆默认保存在本地。", Monitor],
    ["最小权限", "只暴露任务所需的能力。", Lock],
    ["透明可审计", "运行轨迹与结果可回看。", CheckCircle2],
    ["证据留存", "输出需要来源、限制和失败边界。", ShieldCheck],
  ];
  return (
    <CozSection className="paper-section-tight">
      <SectionHeader label="Trust Boundary" title="你的数据，你的规则。" />
      <div className="mt-10 grid gap-4 md:grid-cols-4">
        {items.map(([title, body, Icon]) => (
          <div key={title as string} className="paper-card p-6">
            <Icon className="h-6 w-6 text-[var(--coz-accent)]" />
            <h3 className="mt-7 text-2xl text-[var(--coz-fg)]">{title as string}</h3>
            <p className="mt-3 text-sm leading-7">{body as string}</p>
          </div>
        ))}
      </div>
    </CozSection>
  );
}

function DownloadSection() {
  const platforms = [
    ["Windows", "当前推荐", siteConfig.downloads.windows, true],
    ["macOS", "计划中", "#", false],
    ["Linux", "计划中", "#", false],
  ];
  return (
    <CozSection className="paper-section-tight" id="download">
      <SectionHeader
        label="Download"
        title="Download Cozmio Desktop"
        subtitle="正式下载路径使用现有后端 redirect API，静态 HTML 基准稿里的旧下载地址只作为兼容参考。"
      />
      <div className="mt-10 grid gap-4 md:grid-cols-3">
        {platforms.map(([name, note, href, active]) => (
          <div key={name as string} className={`paper-card p-7 text-center ${active ? "border-[var(--coz-border-strong)]" : "opacity-72"}`}>
            <Monitor className="mx-auto h-10 w-10 text-[var(--coz-blue)]" />
            <h3 className="mt-6 text-3xl text-[var(--coz-fg)]">{name as string}</h3>
            <p className="mx-auto mt-3 text-sm">{note as string}</p>
            {active ? (
              <a href={href as string} className="mt-6 inline-flex h-11 items-center justify-center gap-2 bg-[var(--coz-fg)] px-5 text-sm font-semibold text-[var(--coz-bg)]">
                下载 <Download className="h-4 w-4" />
              </a>
            ) : (
              <span className="mt-6 inline-flex h-11 items-center justify-center border border-[var(--coz-border)] px-5 text-sm text-[var(--coz-faint)]">Coming soon</span>
            )}
          </div>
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
          <div className="paper-label">Bridge</div>
          <h2 className="mt-3 text-4xl leading-tight">网页端发现 Agent，桌面端负责落地。</h2>
          <p className="mt-4 text-base leading-8">这两个页面现在应当互相解释，而不是各自像不同项目。</p>
        </div>
        <div className="flex shrink-0 flex-wrap gap-3">
          <CozButton href="/use">开始匹配<ArrowRight className="h-4 w-4" /></CozButton>
          <CozButton href="/" variant="light">回到研究首页</CozButton>
        </div>
      </div>
    </CozSection>
  );
}

export function DesktopPage() {
  return (
    <CozPageShell>
      <Hero />
      <OrmeSection />
      <ExecutorsSection />
      <ArchitectureSection />
      <TrustSection />
      <DownloadSection />
      <CtaSection />
    </CozPageShell>
  );
}
