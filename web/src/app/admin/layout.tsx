"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";
import { LayoutDashboard, ListChecks, Users, Settings, ShieldAlert, BookOpen, Megaphone } from "lucide-react";
import { AuthGuard } from "@/components/auth/AuthGuard";

const menuItems = [
  { label: "仪表盘", href: "/admin", icon: LayoutDashboard },
  { label: "内容管理", href: "/admin/cms", icon: BookOpen },
  { label: "宣传/兴趣", href: "/admin/interest", icon: Megaphone },
  { label: "任务管理", href: "/admin/tasks", icon: ListChecks },
  { label: "Agent 管理", href: "/admin/agents", icon: ShieldAlert },
  { label: "用户管理", href: "/admin/users", icon: Users },
  { label: "系统设置", href: "/admin/settings", icon: Settings },
];

export default function AdminLayout({ children }: { children: React.ReactNode }) {
  const pathname = usePathname();
  const isLoginPage = pathname?.includes("/admin/login");

  if (isLoginPage) {
    return <>{children}</>;
  }

  return (
    <AuthGuard requireAdmin={true}>
      <div className="flex h-screen bg-[#f8f9fa]">
        {/* Sidebar */}
        <aside className="w-64 border-r border-[#e9ecef] bg-white flex flex-col">
          <div className="p-6">
            <Link href="/admin" className="text-xl font-bold tracking-tight text-[#1a1612]">Cozmio Admin</Link>
            <div className="mt-2 text-xs text-[#6c757d] font-medium">后台管理系统 v1.0</div>
          </div>

          <nav className="flex-1 px-4">
            <ul className="space-y-1">
              {menuItems.map((item) => {
                const active = pathname === item.href;
                const Icon = item.icon;
                return (
                  <li key={item.href}>
                    <Link
                      href={item.href}
                      className={`flex items-center gap-3 rounded-lg px-3 py-2 text-sm font-medium transition ${
                        active
                          ? "bg-[#1a1612] text-white"
                          : "text-[#495057] hover:bg-[#f1f3f5]"
                      }`}
                    >
                      <Icon className="h-4 w-4" />
                      {item.label}
                    </Link>
                  </li>
                );
              })}
            </ul>
          </nav>

          <div className="p-6 border-t border-[#e9ecef]">
            <Link href="/use" className="text-xs text-[#6c757d] hover:text-[#1a1612] transition-colors">← 返回应用端</Link>
          </div>
        </aside>

        {/* Main content */}
        <main className="flex-1 flex flex-col overflow-hidden">
          <header className="h-14 border-b border-[#e9ecef] bg-white flex items-center justify-between px-8">
            <h2 className="text-sm font-semibold text-[#495057]">
              {menuItems.find(m => m.href === pathname)?.label || "管理后台"}
            </h2>
            <div className="flex items-center gap-4">
              <div className="h-8 w-8 rounded-full bg-[#dee2e6] flex items-center justify-center text-xs font-bold">AD</div>
            </div>
          </header>
          <div className="flex-1 overflow-y-auto p-8">
            {children}
          </div>
        </main>
      </div>
    </AuthGuard>
  );
}
