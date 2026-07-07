"use client";

import Link from "next/link";
import Image from "next/image";
import { usePathname } from "next/navigation";
import { useState } from "react";
import { ArrowRight, GitBranch, Mail, Menu, X } from "lucide-react";
import { siteConfig } from "@/lib/site-config";

const nav = [
  { href: "/", label: "研究" },
  { href: "/desktop", label: "桌面节点" },
  { href: "/blog", label: "博客" },
  { href: "/cases", label: "案例" },
];

export function CozLogo() {
  return (
    <Link href="/" className="flex items-center gap-3">
      <span className="grid h-8 w-8 place-items-center border border-[var(--coz-border-strong)] bg-[var(--coz-bg)]">
        <Image src="/icon.svg" alt="" width={21} height={21} />
      </span>
      <span className="paper-serif text-xl text-[var(--coz-fg)]">Cozmio</span>
    </Link>
  );
}

export function CozHeader() {
  const pathname = usePathname();
  const [mobileOpen, setMobileOpen] = useState(false);
  return (
    <header className="paper-nav sticky top-0 z-50 flex justify-center">
      <div className="coz-shell flex h-16 items-center justify-between">
        <CozLogo />

        <nav className="hidden items-center gap-8 text-sm font-medium lg:flex">
          {nav.map((item) => {
            const active = item.href === "/" ? pathname === "/" : pathname === item.href || pathname?.startsWith(item.href + "/");
            return (
              <Link key={item.href} href={item.href} className={`paper-link ${active ? "paper-link-active" : ""}`}>
                {item.label}
              </Link>
            );
          })}
        </nav>

        <div className="flex items-center gap-4">
          <a href={siteConfig.links.github} target="_blank" rel="noreferrer" className="hidden h-9 items-center gap-2 border border-[var(--coz-border)] px-3 text-xs font-medium text-[var(--coz-muted)] transition hover:border-[var(--coz-border-strong)] hover:text-[var(--coz-fg)] md:flex">
            <GitBranch className="h-4 w-4" />
            GitHub
          </a>
          <Link href="/use" className="group flex h-9 items-center gap-2 bg-[var(--coz-fg)] px-4 text-xs font-semibold text-[var(--coz-bg)] transition hover:opacity-90">
            进入使用
            <ArrowRight className="h-3.5 w-3.5" />
          </Link>

          <button type="button" onClick={() => setMobileOpen(!mobileOpen)} className="grid h-9 w-9 place-items-center border border-[var(--coz-border)] lg:hidden">
            {mobileOpen ? <X className="h-5 w-5" /> : <Menu className="h-5 w-5" />}
          </button>
        </div>
      </div>

      {mobileOpen && (
        <div className="absolute left-4 right-4 top-[72px] z-50 border border-[var(--coz-border)] bg-[var(--coz-bg)] p-5 shadow-none lg:hidden">
          <nav className="flex flex-col gap-2 text-sm font-medium">
            {nav.map((item) => (
              <Link key={item.href} href={item.href} onClick={() => setMobileOpen(false)} className="px-3 py-3 transition-colors hover:bg-[var(--coz-surface)]">
                {item.label}
              </Link>
            ))}
            <Link href="/use" onClick={() => setMobileOpen(false)} className="mt-2 bg-[var(--coz-fg)] px-4 py-3 text-center text-[var(--coz-bg)]">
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
    { label: "Agent Finder", href: "/use" },
    { label: "下载 Desktop App", href: siteConfig.downloads.windows, external: true },
  ]},
  { title: "资源", links: [
    { label: "博客", href: "/blog" },
    { label: "案例", href: "/cases" },
    { label: "研究基准稿", href: "/cozmio-research.html" },
    { label: "Desktop 基准稿", href: "/cozmio-desktop.html" },
    { label: "GitHub", href: siteConfig.links.github, external: true },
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
      <div className="grid gap-10 border-t border-[var(--coz-border)] pt-10 md:grid-cols-[1.3fr_2fr_1.2fr]">
        <div>
          <CozLogo />
          <p className="mt-4 text-sm text-[var(--coz-muted)]">Agent Build Network</p>
          <p className="mt-10 text-xs text-[var(--coz-faint)]">© 2026 Cozmio. All rights reserved.</p>
        </div>
        <div className="grid grid-cols-1 gap-8 sm:grid-cols-3">
          {footerLinks.map((group) => (
            <div key={group.title}>
              <h3 className="paper-label text-[var(--coz-fg)]">{group.title}</h3>
              <div className="mt-4 space-y-3">
                {group.links.map((link) =>
                  "external" in link && link.external ? (
                    <a key={`${group.title}-${link.label}`} href={link.href} target="_blank" rel="noreferrer" className="paper-link block text-sm">
                      {link.label}
                    </a>
                  ) : (
                    <Link key={`${group.title}-${link.label}`} href={link.href} className="paper-link block text-sm">
                      {link.label}
                    </Link>
                  )
                )}
              </div>
            </div>
          ))}
        </div>
        <div>
          <h3 className="paper-label text-[var(--coz-fg)]">订阅更新</h3>
          <p className="mt-3 text-sm text-[var(--coz-muted)]">获取产品更新与网络动态</p>
          {subscribed ? (
            <p className="mt-5 text-sm text-[#146C43]">订阅成功！</p>
          ) : (
            <form onSubmit={handleSubscribe} className="mt-5">
              <div className="flex h-11 items-center border border-[var(--coz-border)] bg-transparent px-3">
                <input
                  type="email"
                  value={email}
                  onChange={e => setEmail(e.target.value)}
                  placeholder="输入你的邮箱"
                  className="min-w-0 flex-1 bg-transparent text-sm outline-none placeholder:text-[var(--coz-faint)]"
                  required
                />
                <button type="submit" disabled={loading} className="text-[var(--coz-muted)] hover:text-[var(--coz-fg)] disabled:opacity-50">
                  <Mail className="h-4 w-4" />
                </button>
              </div>
              {loading && <p className="mt-2 text-xs text-[var(--coz-muted)]">订阅中...</p>}
            </form>
          )}
          <div className="mt-6 flex gap-3">
            <a href={siteConfig.links.github} target="_blank" rel="noreferrer" className="grid h-9 w-9 place-items-center border border-[var(--coz-border)] text-xs font-semibold text-[var(--coz-fg)] hover:border-[var(--coz-border-strong)]">GH</a>
            <a href={siteConfig.links.x} target="_blank" rel="noreferrer" className="grid h-9 w-9 place-items-center border border-[var(--coz-border)] text-xs font-semibold text-[var(--coz-fg)] hover:border-[var(--coz-border-strong)]">X</a>
          </div>
        </div>
      </div>
    </footer>
  );
}

export function CozPageShell({ children }: { children: React.ReactNode }) {
  return (
    <div className="coz-page paper-page min-h-screen text-[var(--coz-fg)]">
      <div className="coz-light-field" />
      <CozHeader />
      <main className="relative z-10">{children}</main>
      <CozFooter />
    </div>
  );
}
