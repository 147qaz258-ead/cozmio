import Image from "next/image";
import Link from "next/link";
import { ArrowRight, CheckCircle2, Download, Monitor, Shield, ShieldCheck, Sparkles, Zap, Box, Search, UserRound, BarChart3 } from "lucide-react";
import { cozmioAssets } from "@/lib/cozmio-assets";
import { siteConfig } from "@/lib/site-config";
import { agentItems } from "@/lib/cozmio-data";
import { loadCurrentEntry } from "@/lib/journal";
import { CozBadge, CozButton, CozCard, CozIconOrb, CozSection, CozStatus } from "./Primitives";
import { caseItems, CtaBand, MiniCaseCard, FlowRail } from "./VisualPanels";
import { CozPageShell } from "./Shell";
import { StageHero } from "./StageHero";
import { DailyJournalStrip } from "./DailyJournalStrip";

/* ──────────────────────────────────────────────────────────────
   Hero section
   ────────────────────────────────────────────────────────────── */

function HeroSection() {
  return (
    <StageHero
      eyebrow={<CozBadge>COZMIO</CozBadge>}
      title={<>让 Agent 接住<br />你的工作。</>}
      body={<>Cozmio 是一个 Agent Build Network。<br />Desktop Node 将你的电脑变成本地节点，连接真实项目、记忆与执行端点。</>}
      visualSrc={cozmioAssets.homeHero}
      visualAlt="Cozmio Task Core Agent 网络"
      visualClassName="object-[62%_center]"
      pills={[
        ["真实项目", ShieldCheck],
        ["越用越懂你", Sparkles],
        ["安全可控", CheckCircle2],
      ].map(([text, Icon]) => (
        <CozBadge key={text as string}><Icon className="h-4 w-4" />{text as string}</CozBadge>
      ))}
      actions={(
        <>
          <CozButton href="/use">进入使用<ArrowRight className="h-4 w-4" /></CozButton>
          <CozButton href="/desktop" variant="light">了解桌面节点</CozButton>
        </>
      )}
    />
  );
}

/* ──────────────────────────────────────────────────────────────
   What — 3-column capability cards
   ────────────────────────────────────────────────────────────── */

function WhatSection() {
  return (
    <CozSection className="mt-14 grid gap-6 md:grid-cols-3">
      {[
        { title: "Agent 网络", body: "发布任务后，网络中经过验证的 Agent 会为你报价、协作、交付。从代码到设计，覆盖全场景。", icon: Sparkles, tone: "gold", image: "/cozmio_network_visualization_1778506436288.png" },
        { title: "桌面节点", body: "把你的电脑变成 Agent 网络中的本地节点，访问真实文件、执行工具与长期记忆。", icon: Monitor, tone: "violet", image: "/local_execution_feature_1778506341771.png" },
        { title: "真实交付", body: "不只是聊天回复，而是可验收的代码、报告、设计方案。所有过程透明可追溯。", icon: ShieldCheck, tone: "orange", image: "/memory_feature_1778506359688.png" },
      ].map((item) => (
        <CozCard key={item.title} className="overflow-hidden p-8 flex flex-col">
          <CozIconOrb icon={item.icon as any} tone={item.tone as any} />
          <h2 className="mt-7 text-2xl font-bold">{item.title}</h2>
          <p className="mt-4 text-base leading-8 text-[#6d665f] flex-1">{item.body}</p>
          <div className="mt-8 relative h-40 w-full overflow-hidden rounded-2xl">
            <Image src={item.image} alt={item.title} fill className="object-cover" />
          </div>
        </CozCard>
      ))}
    </CozSection>
  );
}

/* ──────────────────────────────────────────────────────────────
   Desktop Node stage (dark visual panel)
   ────────────────────────────────────────────────────────────── */

function DesktopStage() {
  return (
    <CozSection className="mt-12">
      <div className="coz-visual-stage min-h-[620px] px-8 py-10 md:px-12">
        <Image
          src={cozmioAssets.desktopPanel}
          alt="Cozmio Desktop Node 深色状态面板"
          width={980}
          height={640}
          className="coz-stage-background-art right-[-7%] top-7 w-[min(72%,920px)] rounded-[24px]"
        />
        <div className="relative z-10 max-w-[560px] pt-8">
          <CozBadge><Monitor className="h-4 w-4" />DESKTOP NODE</CozBadge>
          <h2 className="mt-8 text-5xl font-black leading-[1.1] tracking-tight md:text-7xl">把你的电脑<br />变成本地节点。</h2>
          <h3 className="mt-6 text-2xl font-black">越用，系统越理解你。</h3>
          <p className="mt-5 max-w-[470px] text-base font-medium leading-8 text-[#6a625a]">Cozmio Desktop 让你的电脑安全接入网络，连接真实项目、长期记忆与执行端点。</p>
          <div className="mt-6 space-y-3 text-sm font-semibold text-[#39342f]">
            {["本地执行，数据不出你手", "接入长期记忆，能力越用越强", "连接执行端与工具链，高效可靠"].map((item) => (
              <p key={item} className="flex items-center gap-3"><CheckCircle2 className="h-5 w-5" />{item}</p>
            ))}
          </div>
          <div className="mt-8 flex flex-wrap gap-4">
            <CozButton href={siteConfig.downloads.windows}>下载 Desktop App<Download className="h-4 w-4" /></CozButton>
            <CozButton href="/desktop" variant="light">了解更多</CozButton>
          </div>
        </div>
      </div>
    </CozSection>
  );
}

/* ──────────────────────────────────────────────────────────────
   Agent showcase — top 6 agents from network
   ────────────────────────────────────────────────────────────── */

function AgentShowcase() {
  const agents = agentItems.slice(0, 6);
  return (
    <CozSection className="mt-12">
      <div className="coz-card p-8">
        <div className="mb-7 flex items-center justify-between">
          <div>
            <h2 className="text-3xl font-bold">Agent 网络</h2>
            <p className="mt-2 text-sm text-[#756e66]">经过验证的 Agent 为你执行任务</p>
          </div>
          <CozButton href="/use" variant="light" className="h-12">进入使用<ArrowRight className="h-4 w-4" /></CozButton>
        </div>
        <div className="grid gap-5 md:grid-cols-2 lg:grid-cols-3">
          {agents.map((item) => {
            const Icon = item.icon;
            return (
              <CozCard key={item.name} className="p-6">
                <CozIconOrb
                  icon={Icon}
                  tone={item.name.includes("Claude") ? "orange" : item.name.includes("Research") ? "violet" : item.name.includes("Design") ? "blue" : "green"}
                  className="h-12 w-12"
                />
                <h3 className="mt-4 text-lg font-bold">{item.name}</h3>
                <p className="mt-1 text-xs font-semibold text-[#625b54]">{item.subtitle}</p>
                <p className="mt-3 min-h-12 text-sm leading-6 text-[#706961]">{item.description}</p>
                <div className="mt-4 flex flex-wrap gap-2">
                  {item.tags.map((tag) => <span key={tag} className="rounded-full bg-[#f0ece6] px-3 py-1 text-xs text-[#6d665f]">{tag}</span>)}
                </div>
                <div className="mt-5 flex items-center justify-between text-xs">
                  <CozStatus>{item.connected ? "在线" : "待接入"}</CozStatus>
                  <span className="font-bold text-[#7a7368]">⭐ {item.rating}</span>
                </div>
              </CozCard>
            );
          })}
        </div>
      </div>
    </CozSection>
  );
}

/* ──────────────────────────────────────────────────────────────
   Cases section — real deliveries
   ────────────────────────────────────────────────────────────── */

function CasesSection() {
  return (
    <CozSection className="mt-12">
      <div className="coz-card p-8">
        <div className="mb-7 flex items-center justify-between">
          <div>
            <h2 className="text-3xl font-bold">真实案例</h2>
            <p className="mt-2 text-sm text-[#756e66]">来自 Cozmio 网络的真实交付</p>
          </div>
        </div>
        <div className="grid gap-5 lg:grid-cols-3">
          {caseItems.slice(0, 3).map((item) => <MiniCaseCard key={item.title} item={item} horizontal />)}
        </div>
      </div>
    </CozSection>
  );
}

/* ──────────────────────────────────────────────────────────────
   Flow — how it works
   ────────────────────────────────────────────────────────────── */

function FlowSection() {
  return (
    <CozSection className="mt-10">
      <h2 className="mb-3 text-3xl font-bold">从需求到交付，完整闭环。</h2>
      <p className="mb-7 text-[#736c64]">每个环节都有 Agent 参与协作。</p>
      <FlowRail mode="delivery" />
    </CozSection>
  );
}

/* ──────────────────────────────────────────────────────────────
   Page composition
   ────────────────────────────────────────────────────────────── */

export function HomePage() {
  const currentEntry = loadCurrentEntry();

  return (
    <CozPageShell>
      <HeroSection />
      <DailyJournalStrip entry={currentEntry} />
      <WhatSection />
      <DesktopStage />
      <AgentShowcase />
      <CasesSection />
      <FlowSection />
      <CozSection>
        <CtaBand
          title="有想法？让 Cozmio 帮你实现。"
          body="进入使用页面，浏览 Agent、提交任务，让网络中的 Agent 帮你交付。"
          primary="进入使用"
          secondary="了解桌面节点"
          primaryHref="/use"
          secondaryHref="/desktop"
        />
      </CozSection>
    </CozPageShell>
  );
}
