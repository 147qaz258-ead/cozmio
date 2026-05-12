"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";
import { useState } from "react";
import { ArrowRight, GitBranch, Mail, Menu, X } from "lucide-react";
import { siteConfig } from "@/lib/site-config";

/* ──────────────────────────────────────────────────────────────
   Navigation — 3 items: 桌面节点 | 博客 + CTA 进入使用
   ────────────────────────────────────────────────────────────── */

const nav = [
  { href: "/desktop", label: "桌面节点" },
  { href: "/blog", label: "博客" },
];

export function CozLogo() {
  return (
    <Link href="/" className="flex items-center gap-3">
      <span className="grid h-10 w-10 place-items-center rounded-xl border border-[#e1d5b9] bg-white shadow-[0_8px_16px_rgba(23,20,16,0.1),inset_0_1px_0_rgba(255,255,255,0.9)]">
        <span className="h-5 w-5 rounded-full border-2 border-[#151515] bg-gradient-to-br from-[#ffd589] to-[#7ee089]" />
      </span>
      <span className="text-2xl font-black tracking-tighter text-[#111]">Cozmio</span>
    </Link>
  );
}

export function CozHeader() {
  const pathname = usePathname();
  const [mobileOpen, setMobileOpen] = useState(false);
  return (
    <header className="coz-shell sticky top-6 z-50 flex justify-center">
      <div className="coz-glass flex h-[60px] w-full max-w-[1200px] items-center justify-between rounded-full px-6 shadow-[0_20px_50px_rgba(0,0,0,0.08)] backdrop-blur-xl">
        <CozLogo />

        {/* Desktop nav */}
        <nav className="hidden items-center gap-12 text-[15px] font-bold tracking-tight text-[#1b1b1b] lg:flex">
          {nav.map((item) => {
            const active = pathname === item.href || pathname?.startsWith(item.href + "/");
            return (
              <Link key={item.href} href={item.href} className={`relative py-5 transition-all duration-300 hover:text-[#000] ${active ? "text-[#000] opacity-100" : "text-[#1b1b1b] opacity-60"}`}>
                {item.label}
                {active && <span className="absolute inset-x-0 -bottom-1 h-[3px] rounded-full bg-[#111]" />}
              </Link>
            );
          })}
        </nav>

        <div className="flex items-center gap-4">
          <a href={siteConfig.links.github} target="_blank" rel="noreferrer" className="coz-btn-light hidden h-10 items-center gap-2 rounded-full px-6 text-[14px] font-bold md:flex">
            <GitBranch className="h-4 w-4" />
            GitHub
          </a>
          <Link href="/use" className="coz-btn-dark group flex h-10 items-center gap-3 rounded-full pl-6 pr-2 text-[13px] font-bold transition-all duration-300 hover:scale-[1.02]">
            进入使用
            <span className="flex h-7 w-7 items-center justify-center rounded-full bg-white/10 transition-transform duration-300 group-hover:rotate-[-45deg]">
              <ArrowRight className="h-3.5 w-3.5 text-white" />
            </span>
          </Link>

          {/* Mobile menu toggle */}
          <button type="button" onClick={() => setMobileOpen(!mobileOpen)} className="grid h-10 w-10 place-items-center lg:hidden">
            {mobileOpen ? <X className="h-5 w-5" /> : <Menu className="h-5 w-5" />}
          </button>
        </div>
      </div>

      {/* Mobile menu */}
      {mobileOpen && (
        <div className="absolute left-4 right-4 top-[72px] z-50 rounded-3xl border border-[#1a1612]/10 bg-white/95 p-6 shadow-2xl backdrop-blur-xl lg:hidden">
          <nav className="flex flex-col gap-4 text-[15px] font-bold">
            {nav.map((item) => (
              <Link key={item.href} href={item.href} onClick={() => setMobileOpen(false)} className="rounded-2xl px-4 py-3 transition-colors hover:bg-[#f5f1eb]">
                {item.label}
              </Link>
            ))}
            <Link href="/use" onClick={() => setMobileOpen(false)} className="mt-2 rounded-2xl bg-[#151515] px-4 py-3 text-center text-white">
              进入使用
            </Link>
          </nav>
        </div>
      )}
    </header>
  );
}

/* ──────────────────────────────────────────────────────────────
   Footer — Simplified per redesign spec
   ────────────────────────────────────────────────────────────── */

const footerLinks = [
  { title: "产品", links: [
    { label: "桌面节点", href: "/desktop" },
    { label: "发现 Agents", href: "/use" },
    { label: "提交任务", href: "/use" },
    { label: "下载 Desktop App", href: siteConfig.downloads.windows, external: true },
  ]},
  { title: "资源", links: [
    { label: "博客文章", href: "/blog" },
    { label: "真实案例", href: "/" },
    { label: "GitHub", href: siteConfig.links.github, external: true },
    { label: "设计文档", href: siteConfig.links.github, external: true },
  ]},
  { title: "公司", links: [
    { label: "关于 Cozmio", href: "/" },
    { label: "隐私政策", href: "/privacy" },
    { label: "服务条款", href: "/terms" },
  ]},
];

export function CozFooter() {
  const [email, setEmail] = useState("");
  const [subscribed, setSubscribed] = useState(false);
  const [loading, setLoading] = useState(false);

  const handleSubscribe = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!email) return;
    setLoading(true);
    // Mock subscribe - in production this would call an API
    await new Promise(resolve => setTimeout(resolve, 800));
    setSubscribed(true);
    setLoading(false);
  };

  return (
    <footer className="coz-shell pb-14 pt-14">
      <div className="grid gap-10 border-t border-[#1a1612]/10 pt-10 md:grid-cols-[1.3fr_2fr_1.4fr]">
        <div>
          <CozLogo />
          <p className="mt-4 text-sm text-[#776f66]">Agent Build Network</p>
          <p className="mt-10 text-xs text-[#aaa198]">© 2026 Cozmio. All rights reserved.</p>
        </div>
        <div className="grid grid-cols-3 gap-8">
          {footerLinks.map((group) => (
            <div key={group.title}>
              <h3 className="text-sm font-bold text-[#191919]">{group.title}</h3>
              <div className="mt-4 space-y-3">
                {group.links.map((link) =>
                  "external" in link && link.external ? (
                    <a key={`${group.title}-${link.label}`} href={link.href} target="_blank" rel="noreferrer" className="block text-sm text-[#756e66] transition-colors hover:text-[#151515]">
                      {link.label}
                    </a>
                  ) : (
                    <Link key={`${group.title}-${link.label}`} href={link.href} className="block text-sm text-[#756e66] transition-colors hover:text-[#151515]">
                      {link.label}
                    </Link>
                  )
                )}
              </div>
            </div>
          ))}
        </div>
        <div>
          <h3 className="text-sm font-bold text-[#191919]">订阅更新</h3>
          <p className="mt-3 text-sm text-[#756e66]">获取产品更新与网络动态</p>
          {subscribed ? (
            <p className="mt-5 text-sm text-green-600">订阅成功！</p>
          ) : (
            <form onSubmit={handleSubscribe} className="mt-5">
              <div className="flex h-12 items-center rounded-2xl border border-[#1a1612]/10 bg-white/60 px-4">
                <input
                  type="email"
                  value={email}
                  onChange={e => setEmail(e.target.value)}
                  placeholder="输入你的邮箱"
                  className="min-w-0 flex-1 bg-transparent text-sm outline-none placeholder:text-[#aaa]"
                  required
                />
                <button type="submit" disabled={loading} className="text-[#888] hover:text-[#151515] disabled:opacity-50">
                  <Mail className="h-4 w-4" />
                </button>
              </div>
              {loading && <p className="mt-2 text-xs text-[#756e66]">订阅中...</p>}
            </form>
          )}
          <div className="mt-6 flex gap-3">
            <a href={siteConfig.links.github} target="_blank" rel="noreferrer" className="grid h-10 w-10 place-items-center rounded-full border border-[#1a1612]/10 bg-white/65 text-xs font-bold text-[#151515] hover:bg-white">GH</a>
            <a href={siteConfig.links.x} target="_blank" rel="noreferrer" className="grid h-10 w-10 place-items-center rounded-full border border-[#1a1612]/10 bg-white/65 text-xs font-bold text-[#151515] hover:bg-white">X</a>
          </div>
        </div>
      </div>
    </footer>
  );
}

export function CozPageShell({ children }: { children: React.ReactNode }) {
  return (
    <div className="coz-page min-h-screen text-[#151515]">
      <div className="coz-light-field" />
      <CozHeader />
      <main className="relative z-10">{children}</main>
      <CozFooter />
    </div>
  );
}
