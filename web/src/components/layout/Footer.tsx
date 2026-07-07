"use client";

import Link from "next/link";
import { Container } from "@/components/layout/Container";
import { siteConfig } from "@/lib/site-config";

const footerGroups = [
  { title: "产品", links: [
    { label: "桌面节点", href: "/desktop" },
    { label: "Agent Finder", href: "/use" },
    { label: "Agents", href: "/agents" },
    { label: "项目", href: "/projects" },
    { label: "案例", href: "/cases" },
    { label: "博客", href: "/blog" },
  ]},
  { title: "资源", links: [
    { label: "研究基准稿", href: "/cozmio-research.html" },
    { label: "Desktop 基准稿", href: "/cozmio-desktop.html" },
    { label: "GitHub", href: siteConfig.links.github, external: true },
    { label: "X", href: siteConfig.links.x, external: true },
  ]},
  { title: "法律", links: [
    { label: "隐私政策", href: "/privacy" },
    { label: "服务条款", href: "/terms" },
  ]},
];

export function Footer() {
  return (
    <footer className="border-t border-black/6 bg-white/55 py-10 backdrop-blur-sm sm:py-12">
      <Container>
        <div className="grid gap-10 border-b border-black/6 pb-8 lg:grid-cols-[1.5fr_1fr_1fr_1fr]">
          <div className="max-w-[26rem]">
            <div className="text-base font-semibold text-primary-text">{siteConfig.name}</div>
            <p className="mt-3 text-sm leading-7 text-secondary-text">Agent Build Network — 让 Agent 接住你的工作。</p>
          </div>

          {footerGroups.map((group) => (
            <div key={group.title}>
              <div className="text-[11px] font-semibold uppercase tracking-[0.18em] text-secondary-text/68">
                {group.title}
              </div>
              <div className="mt-4 space-y-3">
                {group.links.map((link) =>
                  "external" in link && link.external ? (
                    <a key={link.label} href={link.href} target="_blank" rel="noreferrer" className="block text-sm text-secondary-text transition-colors hover:text-primary-text">
                      {link.label}
                    </a>
                  ) : (
                    <Link key={link.label} href={link.href} className="block text-sm text-secondary-text transition-colors hover:text-primary-text">
                      {link.label}
                    </Link>
                  )
                )}
              </div>
            </div>
          ))}
        </div>

        <div className="flex flex-col gap-3 pt-5 text-sm text-secondary-text sm:flex-row sm:items-center sm:justify-between">
          <p>© 2026 Cozmio. All rights reserved.</p>
          <div className="flex flex-wrap gap-4">
            <a href={siteConfig.links.email} className="transition-colors hover:text-primary-text">{siteConfig.email}</a>
            <a href={siteConfig.links.github} target="_blank" rel="noreferrer" className="transition-colors hover:text-primary-text">GitHub</a>
          </div>
        </div>
      </Container>
    </footer>
  );
}

