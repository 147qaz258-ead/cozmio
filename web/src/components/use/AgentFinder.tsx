"use client";

import Image from "next/image";
import Link from "next/link";
import { useEffect, useMemo, useState } from "react";
import { useRouter } from "next/navigation";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import {
  ArrowRight,
  CheckCircle2,
  Loader2,
  LockKeyhole,
  Radar,
  Route,
  Search,
  Send,
  Sparkles,
  TriangleAlert,
  Zap,
} from "lucide-react";
import { agentItems } from "@/lib/cozmio-data";
import { cozmioAssets } from "@/lib/cozmio-assets";
import { useUser } from "@/context/UserContext";
import {
  createAgentMatch,
  createAgentMatchPreview,
  claimAgentMatch,
  createTask,
  createTaskFromAgentMatch,
} from "@/lib/api";
import type { AgentMatchCandidate, AgentMatchRun } from "@/lib/types";

type FinderVariant = "home" | "workspace" | "login" | "module";

type AgentFinderProps = {
  variant?: FinderVariant;
  initialRequest?: string;
  claimToken?: string | null;
  className?: string;
};

const examples = [
  "我想重做官网首页，让它体现桌面端核心能力",
  "帮我审计网页端登录和 Agent 匹配流程",
  "给我找一个能做研究报告和竞品分析的 Agent",
  "我需要把重复运营任务自动化并接入工具链",
];

function buildLocalMatch(request: string, source: FinderVariant): AgentMatchRun {
  const text = request.toLowerCase();
  const scored = agentItems
    .map((agent) => {
      const haystack = [
        agent.name,
        agent.subtitle,
        agent.description,
        ...agent.tags,
        ...agent.categories,
      ].join(" ").toLowerCase();
      const keywordScore = [
        "网页",
        "官网",
        "ui",
        "设计",
        "代码",
        "审计",
        "研究",
        "报告",
        "自动化",
        "桌面",
        "agent",
      ].reduce((score, word) => {
        return score + (text.includes(word) && haystack.includes(word) ? 1 : 0);
      }, 0);
      return {
        agent,
        score: keywordScore + (agent.connected ? 1.2 : 0.4),
      };
    })
    .sort((a, b) => b.score - a.score)
    .slice(0, 3);

  return {
    id: `local-${source}-${Date.now()}`,
    request,
    status: "fallback",
    providerStatus: "local_fallback",
    providerLabel: "本地能力预览",
    claimToken: `local-${Date.now()}`,
    candidates: scored.map(({ agent, score }, index) => ({
      agentProfileId: agent.name,
      slug: agent.name.toLowerCase().replace(/[^a-z0-9]+/g, "-"),
      name: agent.name,
      summary: agent.description,
      category: agent.categories[0] || "Agent",
      rank: index + 1,
      score: Math.min(0.98, 0.62 + score * 0.08),
      reasons: [
        `${agent.subtitle} 与你的描述最接近`,
        agent.connected ? "可直接进入 Desktop Node 执行链路" : "当前作为候选能力展示",
      ],
      limits: agent.connected ? ["需要登录后创建任务"] : ["需要接入后才能执行"],
      nextAction: agent.connected ? "继续生成任务 brief" : "查看候选能力",
      tags: Array.from(agent.tags),
      status: agent.connected ? "available" : "preview",
    })),
  };
}

type RawCandidate = Partial<AgentMatchCandidate> & {
  id?: string;
  reason?: string;
  profile?: {
    id?: string;
    slug?: string;
    name?: string;
    summary?: string;
    category?: string;
    tags?: string[];
    status?: string;
  };
};

type RawMatchRun = Partial<AgentMatchRun> & {
  preview?: {
    candidates?: RawCandidate[];
    topAgent?: RawCandidate;
    providerStatus?: string;
    localFallback?: boolean;
  };
  full?: {
    candidates?: RawCandidate[];
    providerStatus?: string;
    localFallback?: boolean;
    summary?: string;
  };
};

function mapProviderLabel(run: RawMatchRun) {
  if (run.providerLabel) return run.providerLabel;
  if (run.providerStatus === "provider_success" || run.providerStatus === "ai") return "实时 AI 匹配";
  if (run.providerStatus === "experimental_fallback") return "实验 fallback";
  return "本地能力预览";
}

function normalizeCandidate(candidate: RawCandidate, index: number): AgentMatchCandidate {
  const profile = candidate.profile || {};
  const slug = candidate.slug || profile.slug || candidate.id || `candidate-${index + 1}`;
  const name = candidate.name || profile.name || slug;
  return {
    agentProfileId: candidate.agentProfileId || profile.id || candidate.id || slug,
    slug,
    name,
    summary: candidate.summary || profile.summary || candidate.reason || "候选 Agent 能力与当前请求相关。",
    category: candidate.category || profile.category || "agent",
    rank: candidate.rank || index + 1,
    score: typeof candidate.score === "number" ? (candidate.score > 1 ? candidate.score / 100 : candidate.score) : 0.72 - index * 0.08,
    reasons: candidate.reasons?.length ? candidate.reasons : [candidate.reason || "能力摘要与请求相符"],
    limits: candidate.limits?.length ? candidate.limits : ["登录后查看完整能力边界"],
    nextAction: candidate.nextAction || "登录后继续生成任务 brief",
    tags: candidate.tags || profile.tags || [],
    status: candidate.status || (profile.status === "active" ? "available" : "preview"),
  };
}

function normalizeRun(input: unknown, request: string, source: FinderVariant): AgentMatchRun {
  const run = (input || {}) as RawMatchRun;
  const rawCandidates =
    run.candidates?.length
      ? run.candidates
      : run.full && Array.isArray(run.full.candidates) && run.full.candidates.length
        ? run.full.candidates
        : run.preview && Array.isArray(run.preview.candidates) && run.preview.candidates.length
          ? run.preview.candidates
          : run.preview?.topAgent
            ? [run.preview.topAgent]
            : [];

  if (!rawCandidates.length) return buildLocalMatch(request, source);

  const providerStatus = (run.providerStatus || run.full?.providerStatus || run.preview?.providerStatus || (run.localFallback ? "local_fallback" : "provider_success")) as AgentMatchRun["providerStatus"];
  return {
    id: run.id || `match-${Date.now()}`,
    request: run.request || run.requestText || request,
    requestText: run.requestText || request,
    status: run.status || (run.claimToken ? "preview" : "matched"),
    providerStatus,
    providerLabel: mapProviderLabel({ ...run, providerStatus }),
    localFallback: Boolean(run.localFallback || run.full?.localFallback || run.preview?.localFallback || providerStatus === "local_fallback"),
    claimToken: run.claimToken,
    expiresAt: run.expiresAt,
    preview: run.preview,
    full: run.full,
    candidates: rawCandidates.map(normalizeCandidate),
  };
}

function providerTone(status: AgentMatchRun["providerStatus"]) {
  if (status === "ai" || status === "provider_success") return "text-[#24795d] bg-[#e7f8ef] border-[#bcebd1]";
  if (status === "experimental_fallback") return "text-[#8a5a12] bg-[#fff7de] border-[#f2d78e]";
  return "text-[#65717a] bg-white/80 border-[#d9e6e5]";
}

function MatchNetwork({ active }: { active: boolean }) {
  const reduceMotion = useReducedMotion();
  const nodeClasses = "absolute grid h-16 w-16 place-items-center rounded-2xl border border-white/80 bg-white/78 text-[#314044] shadow-[0_18px_48px_rgba(70,113,118,0.16)] backdrop-blur";
  return (
    <div className="pointer-events-none absolute inset-0 overflow-hidden">
      <svg className="absolute inset-0 h-full w-full" viewBox="0 0 680 480" fill="none" aria-hidden>
        <motion.path
          d="M108 316 C190 238 264 224 334 268 S480 360 586 212"
          stroke="url(#agentFinderRoute)"
          strokeWidth="7"
          strokeLinecap="round"
          strokeDasharray="14 18"
          initial={false}
          animate={reduceMotion || !active ? { pathLength: 0.9, opacity: 0.55 } : { pathLength: [0.2, 1, 0.55], opacity: [0.35, 0.95, 0.55] }}
          transition={{ duration: 5.5, repeat: Infinity, ease: "easeInOut" }}
        />
        <motion.path
          d="M146 176 C250 134 344 174 420 232 S534 286 610 122"
          stroke="#d7eef6"
          strokeWidth="5"
          strokeLinecap="round"
          strokeDasharray="10 16"
          initial={false}
          animate={reduceMotion ? { opacity: 0.42 } : { opacity: [0.2, 0.72, 0.2] }}
          transition={{ duration: 4.5, repeat: Infinity, ease: "easeInOut" }}
        />
        <defs>
          <linearGradient id="agentFinderRoute" x1="108" y1="316" x2="586" y2="212" gradientUnits="userSpaceOnUse">
            <stop stopColor="#7bdced" />
            <stop offset="0.55" stopColor="#84e5bd" />
            <stop offset="1" stopColor="#f0bd5a" />
          </linearGradient>
        </defs>
      </svg>
      <motion.div
        className={`${nodeClasses} left-[14%] top-[28%]`}
        animate={reduceMotion ? undefined : { y: [0, -8, 0] }}
        transition={{ duration: 4.5, repeat: Infinity, ease: "easeInOut" }}
      >
        <Search className="h-7 w-7" />
      </motion.div>
      <motion.div
        className={`${nodeClasses} right-[20%] top-[18%]`}
        animate={reduceMotion ? undefined : { y: [0, 9, 0] }}
        transition={{ duration: 5.2, repeat: Infinity, ease: "easeInOut" }}
      >
        <Sparkles className="h-7 w-7" />
      </motion.div>
      <motion.div
        className={`${nodeClasses} bottom-[18%] left-[42%] border-[#f1d58a] bg-[#fff8df]/90`}
        animate={reduceMotion ? undefined : { scale: active ? [1, 1.06, 1] : 1 }}
        transition={{ duration: 2.6, repeat: Infinity, ease: "easeInOut" }}
      >
        <Route className="h-7 w-7 text-[#a97814]" />
      </motion.div>
    </div>
  );
}

function CandidateCard({
  candidate,
  selected,
  onSelect,
}: {
  candidate: AgentMatchCandidate;
  selected: boolean;
  onSelect: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onSelect}
      className={`w-full rounded-[18px] border bg-white/86 p-4 text-left shadow-[0_16px_40px_rgba(70,92,96,0.08)] transition ${
        selected ? "border-[#edc569] ring-4 ring-[#fff0be]" : "border-[#dfe9e7] hover:border-[#a8d8d1]"
      }`}
    >
      <div className="flex items-start justify-between gap-4">
        <div>
          <div className="text-xs font-bold uppercase tracking-[0.16em] text-[#7b8b8c]">#{candidate.rank} match</div>
          <h3 className="mt-1 text-lg font-black text-[#15201f]">{candidate.name}</h3>
          <p className="mt-2 text-sm leading-6 text-[#60706f]">{candidate.summary}</p>
        </div>
        <span className="rounded-full bg-[#eefaf5] px-3 py-1 text-xs font-bold text-[#287c61]">
          {Math.round(candidate.score * 100)}%
        </span>
      </div>
      <div className="mt-3 flex flex-wrap gap-2">
        {candidate.tags.slice(0, 4).map((tag) => (
          <span key={tag} className="rounded-full bg-[#f4f7f6] px-2.5 py-1 text-xs font-semibold text-[#6d7978]">
            {tag}
          </span>
        ))}
      </div>
      <div className="mt-4 grid gap-2 text-xs leading-5 text-[#657372]">
        {candidate.reasons.slice(0, 2).map((reason) => (
          <span key={reason} className="flex gap-2">
            <CheckCircle2 className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[#36a36d]" />
            {reason}
          </span>
        ))}
      </div>
    </button>
  );
}

export function AgentFinder({
  variant = "workspace",
  initialRequest = "",
  claimToken,
  className = "",
}: AgentFinderProps) {
  const router = useRouter();
  const { user } = useUser();
  const reduceMotion = useReducedMotion();
  const [requestText, setRequestText] = useState(initialRequest);
  const [phase, setPhase] = useState<"idle" | "matching" | "done" | "creating">("idle");
  const [run, setRun] = useState<AgentMatchRun | null>(null);
  const [selectedSlug, setSelectedSlug] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(claimToken ? "登录后会尝试承接上一条公开预览结果。" : null);
  const [error, setError] = useState<string | null>(null);

  const selected = useMemo(() => {
    if (!run?.candidates.length) return null;
    return run.candidates.find((candidate) => candidate.slug === selectedSlug) || run.candidates[0];
  }, [run, selectedSlug]);

  const isHome = variant === "home";
  const isLogin = variant === "login";
  const isModule = variant === "module";
  const isWorkspace = variant === "workspace";

  useEffect(() => {
    if (!claimToken || !user || phase !== "idle") return;
    let cancelled = false;
    setPhase("matching");
    setNotice("正在承接公开预览结果...");
    claimAgentMatch({ claimToken })
      .then((result) => {
        if (cancelled) return;
        const normalized = normalizeRun(result, requestText || result.requestText || "", variant);
        setRun(normalized);
        setSelectedSlug(normalized.candidates[0]?.slug || null);
        setNotice("公开预览已承接到你的账户。");
        setPhase("done");
      })
      .catch((err) => {
        if (cancelled) return;
        setNotice("公开预览已过期或不可用，可以用当前请求重新匹配。");
        setPhase("idle");
        console.warn("Claim match failed:", err);
      });
    return () => {
      cancelled = true;
    };
  }, [claimToken, user, phase, requestText, variant]);

  const handleMatch = async (e?: React.FormEvent) => {
    e?.preventDefault();
    const cleaned = requestText.trim();
    if (!cleaned || phase === "matching") return;

    setPhase("matching");
    setError(null);
    setNotice(null);

    try {
      const source = isHome || isModule ? "home" : isLogin ? "login" : "use";
      const result = user && variant === "workspace"
        ? await createAgentMatch({ request: cleaned, source: "use" })
        : await createAgentMatchPreview({ request: cleaned, source });
      const normalized = normalizeRun(result, cleaned, variant);
      setRun(normalized);
      setSelectedSlug(normalized.candidates[0]?.slug || null);
    } catch (err) {
      const fallback = buildLocalMatch(cleaned, variant);
      setRun(fallback);
      setSelectedSlug(fallback.candidates[0]?.slug || null);
      setNotice("实时 AI 匹配暂时不可用，已切换为本地能力预览。");
      console.warn("Agent match fallback:", err);
    } finally {
      setPhase("done");
    }
  };

  const handleContinue = async () => {
    if (!selected || !run) return;
    if (!user) {
      const params = new URLSearchParams({
        redirect: "/use",
        request: requestText,
      });
      if (run.claimToken) params.set("claimToken", run.claimToken);
      router.push(`/use/login?${params.toString()}`);
      return;
    }

    setPhase("creating");
    setError(null);
    try {
      const result = run.id.startsWith("local-")
        ? await createTask({
            title: requestText.slice(0, 36) + (requestText.length > 36 ? "..." : ""),
            prompt: `${requestText}\n\n候选 Agent: ${selected.name}\n下一步: ${selected.nextAction}`,
          })
        : await createTaskFromAgentMatch({
            matchRunId: run.id,
            agentProfileId: selected.agentProfileId,
          });
      router.push(result.id ? `/use/tasks/${result.id}` : "/use/tasks");
    } catch (err: any) {
      setError(err?.message || "创建任务失败，请稍后再试。");
      setPhase("done");
    }
  };

  return (
    <section
      className={`relative overflow-hidden ${
        isHome
          ? "coz-stage-shell pt-6 md:pt-8"
          : isModule
            ? ""
          : isLogin
            ? ""
            : "min-h-full bg-[#f7f6f2]"
      } ${className}`}
      data-agent-finder
    >
      <div
        className={`relative overflow-hidden border border-[#dce9e5] bg-[#fbfdfb] shadow-[0_32px_90px_rgba(64,92,96,0.12)] ${
          isHome
            ? "min-h-[720px] rounded-[40px]"
            : isModule
              ? "min-h-0 rounded-none border-[var(--coz-border)] bg-[color-mix(in_srgb,white_46%,var(--coz-bg))] shadow-none"
              : isLogin
                ? "min-h-[560px] rounded-[28px]"
                : "min-h-[calc(100vh-64px)] rounded-none border-0 bg-[#f7f6f2] shadow-none"
        }`}
      >
        {!isModule && !isWorkspace && (
          <>
            <picture className="absolute inset-0 block">
              <source media="(max-width: 700px)" srcSet={cozmioAssets.agentFinderHeroMobile} />
              <Image
                src={isLogin ? cozmioAssets.loginMatchScene : cozmioAssets.agentFinderHeroDesktop}
                alt=""
                fill
                priority
                className={`object-cover ${isHome ? "object-center" : isLogin ? "object-left" : "opacity-75 object-right"}`}
              />
            </picture>
            <div className="absolute inset-0 bg-[linear-gradient(90deg,#fbfdfb_0%,rgba(251,253,251,0.94)_34%,rgba(251,253,251,0.66)_58%,rgba(251,253,251,0.1)_100%)]" />
          </>
        )}
        {!isLogin && !isModule && !isWorkspace && <MatchNetwork active={phase === "matching" || Boolean(run)} />}

        <div className={`relative z-10 grid ${isWorkspace ? "gap-6 p-5 md:grid-cols-[minmax(340px,420px)_minmax(0,1fr)] md:p-6 xl:p-8" : `min-h-[inherit] gap-8 ${isHome ? "p-7 md:grid-cols-[minmax(0,0.9fr)_minmax(440px,1.1fr)] md:p-12 lg:p-16" : isModule ? "p-5 md:grid-cols-[minmax(320px,0.82fr)_minmax(360px,1.18fr)] md:p-6" : isLogin ? "p-6" : "p-6 md:grid-cols-[minmax(360px,0.92fr)_minmax(420px,1.08fr)] md:p-10 xl:p-14"}`}`}>
          <div className={`flex flex-col ${isLogin ? "justify-end" : isWorkspace ? "justify-start" : "justify-center"}`}>
            <div className={`${isModule ? "paper-tag" : isWorkspace ? "inline-flex w-fit items-center gap-2 border border-[#d9d3c8] bg-white px-3 py-2 text-xs font-semibold uppercase tracking-[0.14em] text-[#54615e]" : "inline-flex w-fit items-center gap-2 rounded-full border border-[#d7ebe5] bg-white/82 px-3.5 py-2 text-xs font-black uppercase tracking-[0.16em] text-[#4f716e] shadow-sm"}`}>
              <Radar className="h-4 w-4 text-[#2ba775]" />
              Cozmio Agent Finder
            </div>

            <h1 className={`${isHome ? "mt-8 text-5xl md:text-7xl font-black leading-[1.03]" : isModule ? "paper-serif mt-5 text-3xl font-black leading-[1.03] md:text-4xl" : isLogin ? "mt-5 text-3xl font-black leading-[1.03] md:text-4xl" : "mt-5 text-3xl font-semibold leading-tight md:text-4xl"} max-w-[760px] tracking-normal text-[#111918]`}>
              {isWorkspace ? "描述目标，匹配 Agent" : "一句话，找到真正适合执行的 Agent。"}
            </h1>
            <p className={`${isHome ? "mt-6 max-w-[580px] text-lg" : isModule ? "mt-4 max-w-[560px] text-sm" : isWorkspace ? "mt-3 max-w-[520px] text-sm" : "mt-4 max-w-[560px] text-base"} leading-7 text-[#5e6d6b]`}>
              {isWorkspace
                ? "这是使用区入口：输入任务目标，系统返回可用 Agent、匹配理由、能力限制和下一步动作。"
                : "先描述目标，Cozmio 会把需求映射到 Agent 能力、限制、下一步动作和 Desktop Node 执行链路。"}
            </p>

            <form onSubmit={handleMatch} className={`${isModule ? "mt-6 max-w-[720px] border border-[var(--coz-border)] bg-transparent p-3 shadow-none" : isWorkspace ? "mt-5 max-w-[720px] border border-[#ddd7cc] bg-white p-3 shadow-none" : "mt-8 max-w-[720px] rounded-[24px] border border-[#d9e8e5] bg-white/90 p-3 shadow-[0_22px_58px_rgba(55,91,96,0.12)] backdrop-blur"}`}>
              <textarea
                value={requestText}
                onChange={(event) => setRequestText(event.target.value)}
                rows={isHome || isModule || isWorkspace ? 3 : 4}
                placeholder={isWorkspace ? "例如：我想审计网页端，整理 Agent 匹配入口并修复登录流程" : "例如：我想重做 Cozmio 官网，让它体现桌面端核心和 Agent 匹配能力"}
                className={`${isModule ? "min-h-[92px] border border-[var(--coz-border)] bg-[var(--coz-bg)]" : isWorkspace ? "min-h-[116px] border border-[#e6e0d5] bg-[#fbfaf7] focus:bg-white" : "min-h-[92px] rounded-[18px] border-0 bg-[#f8fbfa] focus:bg-white"} w-full resize-none px-5 py-4 text-base leading-7 text-[#14201f] outline-none placeholder:text-[#95a3a1]`}
              />
              <div className={`mt-3 flex flex-col gap-3 ${isWorkspace ? "" : "md:flex-row md:items-center md:justify-between"}`}>
                <div className="flex flex-wrap gap-2">
                  {examples.slice(0, isHome || isModule || isWorkspace ? 2 : 4).map((item) => (
                    <button
                      key={item}
                      type="button"
                      onClick={() => setRequestText(item)}
                      className={`${isModule ? "border border-[var(--coz-border)] bg-transparent" : isWorkspace ? "border border-[#e4ded3] bg-[#fbfaf7]" : "rounded-full border border-[#e1ece9] bg-white"} px-3 py-1.5 text-xs font-semibold text-[#61716f] transition hover:border-[#b7ddd5] hover:text-[#254f4b]`}
                    >
                      {item}
                    </button>
                  ))}
                </div>
                <button
                  type="submit"
                  disabled={!requestText.trim() || phase === "matching"}
                  className={`${isModule ? "bg-[var(--coz-fg)] text-[var(--coz-bg)]" : isWorkspace ? "w-full bg-[#237768] text-white hover:bg-[#1c6458]" : "rounded-full bg-[#237768] text-white shadow-[0_14px_32px_rgba(35,119,104,0.24)] hover:bg-[#1c6458]"} inline-flex h-12 shrink-0 items-center justify-center gap-2 px-5 text-sm font-black transition disabled:cursor-not-allowed disabled:opacity-45`}
                >
                  {phase === "matching" ? <Loader2 className="h-4 w-4 animate-spin" /> : <Send className="h-4 w-4" />}
                  开始匹配
                </button>
              </div>
            </form>

            {notice && (
              <p className="mt-4 flex max-w-[640px] items-center gap-2 rounded-2xl border border-[#e6e0c1] bg-[#fff8dc]/88 px-4 py-3 text-sm font-semibold text-[#7d641a]">
                <TriangleAlert className="h-4 w-4 shrink-0" />
                {notice}
              </p>
            )}
          </div>

          <div className={`relative flex ${isLogin ? "hidden" : isWorkspace ? "items-start" : "items-center"}`}>
            <div className={`${isModule ? "border border-[var(--coz-border)] bg-[var(--coz-bg)] p-3 shadow-none" : isWorkspace ? "border border-[#ddd7cc] bg-white p-3 shadow-none" : "rounded-[28px] border border-white/80 bg-white/62 p-4 shadow-[0_26px_70px_rgba(48,84,90,0.12)] backdrop-blur-xl"} w-full`}>
              <div className="flex items-center justify-between gap-3 border-b border-[#e4eeeb] px-2 pb-4">
                <div>
                  <div className="text-xs font-black uppercase tracking-[0.18em] text-[#7d8b8a]">Match Result</div>
                  <div className="mt-1 text-xl font-black text-[#15201f]">
                    {run ? "候选 Agent 已排序" : "等待你的目标"}
                  </div>
                </div>
                <span className={`rounded-full border px-3 py-1.5 text-xs font-black ${run ? providerTone(run.providerStatus) : "border-[#d9e6e5] bg-white text-[#7b8b8a]"}`}>
                  {run ? run.providerLabel : "准备就绪"}
                </span>
              </div>

              <AnimatePresence mode="popLayout">
                {!run && (
                  <motion.div
                    key="empty"
                    initial={reduceMotion ? false : { opacity: 0, y: 12 }}
                    animate={{ opacity: 1, y: 0 }}
                    exit={reduceMotion ? undefined : { opacity: 0, y: -8 }}
                    className={`grid ${isWorkspace ? "min-h-[260px]" : "min-h-[360px]"} place-items-center px-6 text-center`}
                  >
                    <div>
                      <div className="mx-auto grid h-16 w-16 place-items-center rounded-3xl bg-[#effbf7] text-[#237768]">
                        <Zap className="h-7 w-7" />
                      </div>
                      <p className="mt-5 max-w-[320px] text-sm leading-7 text-[#627270]">
                        输入目标后，这里会显示 Agent 排名、理由、限制和下一步动作。
                      </p>
                    </div>
                  </motion.div>
                )}

                {run && (
                  <motion.div
                    key="result"
                    initial={reduceMotion ? false : { opacity: 0, y: 16 }}
                    animate={{ opacity: 1, y: 0 }}
                    exit={reduceMotion ? undefined : { opacity: 0, y: -8 }}
                    className="space-y-3 pt-4"
                  >
                    {run.candidates.map((candidate) => (
                      <CandidateCard
                        key={candidate.slug}
                        candidate={candidate}
                        selected={selected?.slug === candidate.slug}
                        onSelect={() => setSelectedSlug(candidate.slug)}
                      />
                    ))}

                    <div className="rounded-[20px] border border-[#e3ece9] bg-[#f8fbfa] p-4">
                      <div className="flex items-center gap-2 text-sm font-black text-[#1d2b2a]">
                        {user ? <CheckCircle2 className="h-4 w-4 text-[#2ba775]" /> : <LockKeyhole className="h-4 w-4 text-[#9b741b]" />}
                        {user ? "可以继续创建任务" : "登录后解锁完整结果"}
                      </div>
                      {selected && (
                        <p className="mt-2 text-sm leading-6 text-[#647370]">
                          下一步：{selected.nextAction}
                          {selected.limits[0] ? `。限制：${selected.limits[0]}` : ""}
                        </p>
                      )}
                      {error && <p className="mt-3 text-sm font-semibold text-[#b42318]">{error}</p>}
                      <button
                        type="button"
                        onClick={handleContinue}
                        disabled={phase === "creating"}
                        className="mt-4 inline-flex h-11 w-full items-center justify-center gap-2 rounded-full bg-[#237768] px-5 text-sm font-black text-white shadow-[0_14px_28px_rgba(35,119,104,0.22)] transition hover:bg-[#1c6458] disabled:opacity-50"
                      >
                        {phase === "creating" ? <Loader2 className="h-4 w-4 animate-spin" /> : <ArrowRight className="h-4 w-4" />}
                        {user ? "用这个 Agent 创建任务" : "登录查看完整匹配"}
                      </button>
                    </div>
                  </motion.div>
                )}
              </AnimatePresence>
            </div>
          </div>
        </div>
      </div>
      {isHome && (
        <div className="mx-auto mt-4 flex w-[min(100%-48px,1200px)] flex-wrap items-center justify-between gap-3 px-2 text-xs font-semibold text-[#7c8987]">
          <span>公开访客可先预览匹配方向，登录后承接完整结果。</span>
          <Link href="/use" className="inline-flex items-center gap-1 text-[#237768]">
            直接进入 Agent Finder <ArrowRight className="h-3.5 w-3.5" />
          </Link>
        </div>
      )}
    </section>
  );
}
