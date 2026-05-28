"use client";

import { ReactNode } from "react";
import { usePathname } from "next/navigation";
import { Sidebar } from "@/components/use/Sidebar";
import "@/app/use/use-shell.css";
import { AuthGuard } from "@/components/auth/AuthGuard";

const FULLSCREEN_ROUTES = ["/use/login"];

const PUBLIC_USE_ROUTES = ["/use/cozmio/journal", "/use/cozmio/interest"];

export default function UseLayout({ children }: { children: ReactNode }) {
  const pathname = usePathname();
  const isFullscreen = FULLSCREEN_ROUTES.some((p) => pathname === p || pathname.startsWith(p + "/"));
  const isPublicUse = PUBLIC_USE_ROUTES.some((p) => pathname === p || pathname.startsWith(p + "/"));

  if (isPublicUse) {
    return <>{children}</>;
  }

  if (isFullscreen) {
    return (
      <AuthGuard>
        {children}
      </AuthGuard>
    );
  }

  return (
    <AuthGuard>
      <div className="use-app">
        <Sidebar />
        <main className="use-main">
          {children}
        </main>
      </div>
    </AuthGuard>
  );
}
