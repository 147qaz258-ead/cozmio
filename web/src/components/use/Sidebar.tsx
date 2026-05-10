"use client";

import { useState } from "react";
import { usePathname } from "next/navigation";
import { Grid3X3, ListChecks, User, Search, Menu, X } from "lucide-react";

const navItems = [
  { href: "/use", label: "浏览 Agents", icon: Grid3X3, matchExact: true },
  { href: "/use/tasks", label: "我的任务", icon: ListChecks, matchExact: false },
  { href: "/use/profile", label: "个人中心", icon: User, matchExact: true },
];

const recentHistory = [
  { label: "代码审查助手", time: "2小时前" },
  { label: "文档翻译 Agent", time: "昨天" },
  { label: "数据分析任务", time: "3天前" },
];

export function Sidebar() {
  const pathname = usePathname();
  const [mobileOpen, setMobileOpen] = useState(false);

  const isActive = (item: (typeof navItems)[number]) => {
    if (item.matchExact) return pathname === item.href;
    return pathname.startsWith(item.href);
  };

  const sidebarContent = (
    <>
      {/* Logo — display only, NOT a link */}
      <div className="px-5 pt-6 pb-4">
        <span className="text-[18px] font-extrabold tracking-tight text-[#1a1612]">Cozmio</span>
      </div>

      {/* Search */}
      <div className="px-4 pb-4">
        <div className="relative">
          <Search className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-[#a09888]" />
          <input
            type="text"
            placeholder="搜索..."
            className="h-9 w-full rounded-lg border border-[#e5e5e5] bg-white pl-9 pr-3 text-sm text-[#1a1612] outline-none placeholder:text-[#a09888] focus:border-[#d4d4d4]"
          />
        </div>
      </div>

      {/* Navigation */}
      <nav className="flex-1 px-3">
        <ul className="space-y-1">
          {navItems.map((item) => {
            const active = isActive(item);
            return (
              <li key={item.href}>
                <a
                  href={item.href}
                  onClick={() => setMobileOpen(false)}
                  className={`flex h-10 items-center gap-3 rounded-lg px-3 text-sm transition ${
                    active
                      ? "bg-[rgba(26,22,18,0.05)] font-semibold text-[#1a1612]"
                      : "text-[#6b6259] hover:bg-[rgba(26,22,18,0.03)]"
                  }`}
                >
                  <item.icon className="h-[18px] w-[18px] shrink-0" />
                  {item.label}
                </a>
              </li>
            );
          })}
        </ul>
      </nav>

      {/* Recent history */}
      <div className="px-4 pb-4">
        <p className="mb-2 px-1 text-xs font-semibold uppercase tracking-wider text-[#a09888]">最近访问</p>
        <ul className="space-y-1">
          {recentHistory.map((item) => (
            <li key={item.label}>
              <button className="flex w-full items-center justify-between rounded-lg px-2 py-1.5 text-left text-sm text-[#6b6259] transition hover:bg-[rgba(26,22,18,0.03)]">
                <span className="truncate">{item.label}</span>
                <span className="ml-2 shrink-0 text-xs text-[#a09888]">{item.time}</span>
              </button>
            </li>
          ))}
        </ul>
      </div>

      {/* User avatar */}
      <div className="border-t border-[#e5e5e5] px-4 py-4">
        <div className="flex items-center gap-3">
          <div className="h-8 w-8 shrink-0 rounded-full bg-gradient-to-br from-[#ffd589] to-[#7ee089]" />
          <div className="min-w-0">
            <p className="truncate text-sm font-medium text-[#1a1612]">用户</p>
            <p className="truncate text-xs text-[#a09888]">user@cozmio.com</p>
          </div>
        </div>
      </div>
    </>
  );

  return (
    <>
      {/* Mobile hamburger */}
      <button
        onClick={() => setMobileOpen(true)}
        className="fixed left-4 top-3 z-50 flex h-9 w-9 items-center justify-center rounded-lg border border-[#e5e5e5] bg-white shadow-sm lg:hidden"
        aria-label="打开菜单"
      >
        <Menu className="h-5 w-5 text-[#1a1612]" />
      </button>

      {/* Mobile overlay */}
      {mobileOpen && (
        <div
          className="fixed inset-0 z-40 bg-black/20 lg:hidden"
          onClick={() => setMobileOpen(false)}
        />
      )}

      {/* Sidebar */}
      <aside
        className={`fixed inset-y-0 left-0 z-50 flex w-[260px] flex-col bg-[#f7f7f8] transition-transform duration-200 lg:static lg:translate-x-0 ${
          mobileOpen ? "translate-x-0" : "-translate-x-full"
        }`}
      >
        {/* Mobile close button */}
        <button
          onClick={() => setMobileOpen(false)}
          className="absolute right-3 top-5 flex h-7 w-7 items-center justify-center rounded-md text-[#6b6259] hover:bg-[rgba(26,22,18,0.05)] lg:hidden"
          aria-label="关闭菜单"
        >
          <X className="h-4 w-4" />
        </button>

        {sidebarContent}
      </aside>
    </>
  );
}
