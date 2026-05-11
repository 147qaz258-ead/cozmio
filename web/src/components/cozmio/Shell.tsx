"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";
import { useState } from "react";
import { ArrowRight, GitBranch, Mail } from "lucide-react";
import { siteConfig } from "@/lib/site-config";

const nav = [
  { href: "/agents", label: "智能体" },
  { href: "/cases", label: "案例" },
  { href: "/desktop", label: "桌面节点" },
  { href: "/request", label: "提交任务" },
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
  return (
    <header className="coz-shell sticky top-6 z-50 flex justify-center">
      <div className="coz-glass flex h-[60px] w-full max-w-[1200px] items-center justify-between rounded-full px-6 shadow-[0_20px_50px_rgba(0,0,0,0.08)] backdrop-blur-xl">
        <CozLogo />
        <nav className="hidden items-center gap-12 text-[15px] font-bold tracking-tight text-[#1b1b1b] lg:flex">
          {nav.map((item) => {
            const active = pathname === item.href || (item.href === "/request" && pathname?.startsWith("/request"));
            return (
              <Link key={item.href} href={item.href} className={`relative py-5 transition-all duration-300 hover:text-[#000] ${active ? "text-[#000] opacity-100" : "text-[#1b1b1b] opacity-60"}`}>
                {item.label}
                {active && <span className="absolute inset-x-0 -bottom-1 h-[3px] rounded-full bg-[#111]" />}
              </Link>
            );
          })}
        </nav>
        <div className="flex items-center gap-4">
          <button className="hidden text-sm font-bold text-[#171717] sm:block">中 <span className="text-[#999] font-medium">/ EN</span></button>
          <a href={siteConfig.links.github} className="coz-btn-light hidden h-10 items-center gap-2 rounded-full px-6 text-[14px] font-bold md:flex">
            <GitBranch className="h-4 w-4" />
            GitHub
          </a>
          <Link href="/request" className="coz-btn-dark group flex h-10 items-center gap-3 rounded-full pl-6 pr-2 text-[13px] font-bold transition-all duration-300 hover:scale-[1.02]">
            提交任务
            <span className="flex h-7 w-7 items-center justify-center rounded-full bg-white/10 transition-transform duration-300 group-hover:rotate-[-45deg]">
              <ArrowRight className="h-3.5 w-3.5 text-white" />
            </span>
          </Link>
        </div>
      </div>
    </header>
  );
}

const footerLinks = [
  { title: "产品", links: [
    { label: "智能体", href: "/agents" },
    { label: "桌面节点", href: "/desktop" },
    { label: "提交任务", href: "/request" },
  ]},
  { title: "资源", links: [
    { label: "案例", href: "/cases" },
    { label: "文档", href: "/blog" },
    { label: "帮助中心", href: "/about" },
  ]},
  { title: "公司", links: [
    { label: "关于我们", href: "/about" },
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
                {group.links.map((link) => (
                  <Link key={link.href} href={link.href} className="block text-sm text-[#756e66] transition-colors hover:text-[#151515]">
                    {link.label}
                  </Link>
                ))}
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
            <a href="https://github.com/147qaz258-ead/cozmio" target="_blank" rel="noreferrer" className="grid h-10 w-10 place-items-center rounded-full border border-[#1a1612]/10 bg-white/65 text-xs font-bold text-[#151515] hover:bg-white">GH</a>
            <a href="https://x.com/wjnhng419090" target="_blank" rel="noreferrer" className="grid h-10 w-10 place-items-center rounded-full border border-[#1a1612]/10 bg-white/65 text-xs font-bold text-[#151515] hover:bg-white">X</a>
            <a href="https://discord.gg/cozmio" target="_blank" rel="noreferrer" className="grid h-10 w-10 place-items-center rounded-full border border-[#1a1612]/10 bg-white/65 text-xs font-bold text-[#151515] hover:bg-white">DC</a>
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
