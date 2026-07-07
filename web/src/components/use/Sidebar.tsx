"use client";

import { useEffect, useState } from "react";
import { usePathname } from "next/navigation";
import Link from "next/link";
import { Grid3X3, ListChecks, User, Search, Plus, Menu, X, Radar } from "lucide-react";
import { getTasks } from "@/lib/api";
import { Task } from "@/lib/types";
import { useUser } from "@/context/UserContext";

/* ──────────────────────────────────────────────────────────
   Nav routes — each maps to a real Next.js route under /use
   ────────────────────────────────────────────────────────── */

const navItems = [
  { href: "/use", label: "一句话匹配", icon: Radar, matchExact: true },
  { href: "/use/agents", label: "Agent 目录", icon: Grid3X3, matchExact: true },
  { href: "/use/tasks", label: "我的任务", icon: ListChecks, matchExact: false },
  { href: "/use/profile", label: "个人中心", icon: User, matchExact: true },
];

/* ──────────────────────────────────────────────────────────
   Sidebar
   ────────────────────────────────────────────────────────── */

export function Sidebar() {
  const pathname = usePathname();
  const { user } = useUser();
  const [mobileOpen, setMobileOpen] = useState(false);
  const [search, setSearch] = useState("");
  const [recentTasks, setRecentTasks] = useState<Task[]>([]);

  useEffect(() => {
    if (user) {
      getTasks({ pageSize: 10 })
        .then(setRecentTasks)
        .catch(() => setRecentTasks([]));
    }
  }, [user]);

  const isActive = (item: (typeof navItems)[number]) => {
    if (item.matchExact) return pathname === item.href;
    return pathname?.startsWith(item.href);
  };

  const filteredTasks = search
    ? recentTasks.filter((t) => t.title.includes(search))
    : recentTasks;

  return (
    <>
      {/* Mobile hamburger */}
      <button
        onClick={() => setMobileOpen(true)}
        className="fixed left-4 top-[10px] z-50 flex h-8 w-8 items-center justify-center rounded-lg border border-[rgba(0,0,0,0.08)] bg-white shadow-sm lg:hidden"
        aria-label="打开菜单"
      >
        <Menu className="h-4 w-4 text-[#1a1612]" />
      </button>

      {/* Mobile overlay */}
      {mobileOpen && (
        <div
          className="use-mobile-overlay lg:hidden"
          onClick={() => setMobileOpen(false)}
        />
      )}

      {/* Sidebar */}
      <aside className={`use-sidebar ${mobileOpen ? "open" : ""}`}>
        {/* Mobile close */}
        <button
          onClick={() => setMobileOpen(false)}
          className="absolute right-3 top-4 flex h-7 w-7 items-center justify-center rounded-md text-[#6b6259] hover:bg-[rgba(0,0,0,0.05)] lg:hidden"
          aria-label="关闭菜单"
        >
          <X className="h-4 w-4" />
        </button>

        {/* Header */}
        <div className="use-sidebar-header">
          <span className="use-sidebar-logo">Cozmio</span>
          <Link
            href="/use/tasks/new"
            className="use-sidebar-new-btn"
            title="新建任务"
          >
            <Plus className="h-4 w-4" />
          </Link>
        </div>

        {/* Search */}
        <div className="relative mx-3 mb-3">
          <Search className="pointer-events-none absolute left-3 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[#a1a1aa]" />
          <input
            type="text"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder="搜索..."
            className="use-sidebar-search"
          />
        </div>

        {/* Nav section */}
        <div className="use-sidebar-section-title">导航</div>
        <div>
          {navItems.map((item) => {
            const active = isActive(item);
            const Icon = item.icon;
            return (
              <Link
                key={item.href}
                href={item.href}
                onClick={() => setMobileOpen(false)}
                className={`use-sidebar-item ${active ? "active" : ""}`}
              >
                <span className="use-sidebar-item-icon">
                  <Icon className="h-[16px] w-[16px]" />
                </span>
                {item.label}
              </Link>
            );
          })}
        </div>

        {/* Recent history */}
        {user && (
          <div className="use-sidebar-history">
            <div className="use-sidebar-section-title" style={{ padding: "8px 12px 4px" }}>
              最近
            </div>
            {filteredTasks.map((task) => (
              <Link
                key={task.id}
                href={`/use/tasks/${task.id}`}
                onClick={() => setMobileOpen(false)}
                className="use-history-item"
              >
                {task.title}
              </Link>
            ))}
            {filteredTasks.length === 0 && !search && (
              <p className="px-4 py-2 text-xs text-[#a1a1aa]">暂无历史任务</p>
            )}
            {filteredTasks.length === 0 && search && (
              <p className="px-4 py-2 text-xs text-[#a1a1aa]">无匹配历史</p>
            )}
          </div>
        )}

        {/* User footer */}
        {user ? (
          <div className="use-sidebar-footer">
            <div className="use-sidebar-avatar">
              {(user.name || user.email || "U").charAt(0).toUpperCase()}
            </div>
            <div className="min-w-0 flex-1">
              <div className="use-sidebar-user-name">{user.name || user.email}</div>
              <div className="use-sidebar-user-plan">
                {user.role === "admin" ? "Admin" : "Free Plan"}
              </div>
            </div>
          </div>
        ) : (
          <div className="use-sidebar-footer">
            <Link
              href="/use/login"
              className="flex items-center gap-3 w-full px-3 py-2 rounded-xl bg-[#1a1612] text-white text-sm font-medium hover:bg-[#2d2620] transition-colors"
            >
              <User className="h-4 w-4" />
              <span>登录</span>
            </Link>
          </div>
        )}
      </aside>
    </>
  );
}
