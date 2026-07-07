"use client";

import { useRouter, useSearchParams } from "next/navigation";
import { useEffect, Suspense } from "react";
import Image from "next/image";
import { ArrowRight, CheckCircle2, LockKeyhole, Radar, Sparkles } from "lucide-react";
import { EmailLoginForm } from "@/components/use/EmailLoginForm";
import { useUser } from "@/context/UserContext";
import Link from "next/link";

function LoginDiagram() {
  return (
    <div className="paper-diagram p-5">
      <svg viewBox="0 0 520 320" className="h-auto w-full" role="img" aria-label="Login handoff diagram">
        <rect x="24" y="36" width="472" height="248" fill="#FAF8F3" stroke="rgba(26,24,22,.16)" />
        <path className="paper-dash" d="M92 188 C156 92 286 72 398 138 C454 172 420 242 304 244 C204 246 134 224 92 188Z" fill="none" stroke="#2D5DA1" strokeWidth="1.5" />
        {[
          ["Preview", 96, 188],
          ["Account", 250, 96],
          ["Task", 404, 152],
          ["Desktop", 304, 244],
        ].map(([label, x, y]) => (
          <g key={label as string}>
            <rect x={(x as number) - 50} y={(y as number) - 20} width="100" height="40" fill="#F0EDE6" stroke="rgba(26,24,22,.18)" />
            <text x={x as number} y={(y as number) + 4} textAnchor="middle" fill="#1A1816" fontSize="12" fontFamily="Inter, sans-serif">{label as string}</text>
          </g>
        ))}
        <circle className="paper-pulse" cx="250" cy="96" r="34" fill="rgba(45,93,161,.08)" />
      </svg>
    </div>
  );
}

function LoginContent() {
  const router = useRouter();
  const searchParams = useSearchParams();
  const { user, loading } = useUser();
  const redirect = searchParams.get("redirect") || "/use";
  const request = searchParams.get("request") || "";
  const claimToken = searchParams.get("claimToken");
  const redirectWithContext = claimToken || request
    ? `/use?${new URLSearchParams({
        ...(claimToken ? { claimToken } : {}),
        ...(request ? { request } : {}),
      }).toString()}`
    : redirect;

  useEffect(() => {
    if (!loading && user) router.push(redirectWithContext);
  }, [user, loading, redirectWithContext, router]);

  const handleSuccess = async () => {
    window.location.href = redirectWithContext;
  };

  if (loading) {
    return (
      <div className="grid min-h-screen place-items-center bg-[var(--coz-bg)]">
        <div className="h-8 w-8 animate-spin rounded-full border-4 border-[var(--coz-fg)] border-t-transparent" />
      </div>
    );
  }

  return (
    <div className="coz-page paper-page min-h-screen px-4 py-4 text-[var(--coz-fg)] md:px-6">
      <div className="coz-shell grid min-h-[calc(100vh-32px)] overflow-hidden border border-[var(--coz-border)] bg-[color-mix(in_srgb,white_42%,var(--coz-bg))] md:grid-cols-[1fr_440px]">
        <section className="flex flex-col justify-between gap-10 border-b border-[var(--coz-border)] p-6 md:border-b-0 md:border-r md:p-10">
          <div>
            <Link href="/" className="inline-flex items-center gap-3">
              <span className="grid h-8 w-8 place-items-center border border-[var(--coz-border-strong)] bg-[var(--coz-bg)]">
                <Image src="/icon.svg" alt="" width={21} height={21} />
              </span>
              <span className="paper-serif text-xl text-[var(--coz-fg)]">Cozmio</span>
            </Link>

            <div className="mt-16 inline-flex items-center gap-2">
              <span className="paper-tag">
                <Radar className="h-4 w-4" />
                Agent Finder
              </span>
            </div>
            <h1 className="paper-serif mt-6 max-w-2xl text-5xl leading-none md:text-6xl">
              先看匹配方向，登录后承接完整结果。
            </h1>
            <p className="mt-6 max-w-xl text-base leading-8 text-[var(--coz-muted)]">
              Cozmio 会保留你的请求、候选 Agent、能力理由和下一步动作。登录不是中断，而是把公开预览接入你的任务和 Desktop Node 执行链路。
            </p>
          </div>

          <div>
            <LoginDiagram />
            <div className="paper-caption">Fig. 01 / Public preview can be claimed into a signed-in workspace.</div>
            <div className="mt-6 paper-card p-5">
              <div className="flex items-center gap-3 text-sm font-semibold text-[var(--coz-fg)]">
                <Sparkles className="h-5 w-5 text-[var(--coz-blue)]" />
                {request ? "待承接的公开预览" : "登录后你会得到"}
              </div>
              {request ? (
                <p className="mt-3 border border-[var(--coz-border)] bg-[var(--coz-bg)] px-4 py-3 text-sm leading-7 text-[var(--coz-muted)]">
                  {request}
                </p>
              ) : (
                <div className="mt-4 grid gap-3 text-sm font-medium text-[var(--coz-muted)]">
                  {["完整 Agent 排名与理由", "Desktop Node 执行链路", "可追溯任务记录"].map((item) => (
                    <span key={item} className="flex items-center gap-2">
                      <CheckCircle2 className="h-4 w-4 text-[#146C43]" />
                      {item}
                    </span>
                  ))}
                </div>
              )}
            </div>
          </div>
        </section>

        <section className="flex items-center justify-center p-6 md:p-8">
          <div className="w-full max-w-[380px]">
            <div className="mb-7">
              <span className="paper-tag">
                <LockKeyhole className="h-3.5 w-3.5" />
                Secure sign in
              </span>
              <h2 className="paper-serif mt-5 text-4xl leading-tight">登录 Cozmio</h2>
              <p className="mt-3 text-sm leading-7 text-[var(--coz-muted)]">
                使用邮箱验证码进入 Agent Finder。首次登录会自动创建账户。
              </p>
            </div>

            <div className="paper-card p-5">
              <EmailLoginForm onSuccess={handleSuccess} />
            </div>

            <div className="mt-5 flex flex-col gap-3 text-sm font-medium text-[var(--coz-muted)]">
              <Link href="/use" className="inline-flex items-center justify-center gap-2 border border-[var(--coz-border)] px-4 py-3 transition hover:border-[var(--coz-border-strong)] hover:text-[var(--coz-fg)]">
                先进入公开预览
                <ArrowRight className="h-4 w-4" />
              </Link>
              <p className="text-center text-xs text-[var(--coz-faint)]">
                登录即代表你同意 Cozmio 的服务条款与隐私政策。
              </p>
            </div>
          </div>
        </section>
      </div>
    </div>
  );
}

export default function LoginPage() {
  return (
    <Suspense fallback={null}>
      <LoginContent />
    </Suspense>
  );
}
