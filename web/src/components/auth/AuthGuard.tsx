"use client";

import { useUser } from "@/context/UserContext";
import { useRouter, usePathname } from "next/navigation";
import { useEffect } from "react";

interface AuthGuardProps {
  children: React.ReactNode;
  requireAdmin?: boolean;
}

// Routes inside /use that don't require authentication
// Users can browse agents and read pages without logging in.
// Login is only required for /use/tasks (their own tasks) and /use/profile.
const PUBLIC_USE_ROUTES = ["/use/login", "/use", "/use/agents"];

function isPublicRoute(pathname: string): boolean {
  // Exact match for /use root
  if (pathname === "/use" || pathname === "/use/") return true;
  // Exact match for /use/login or /use/login/...
  return PUBLIC_USE_ROUTES.some((p) => pathname === p || pathname.startsWith(p + "/"));
}

export function AuthGuard({ children, requireAdmin = false }: AuthGuardProps) {
  const { user, loading, isAdmin } = useUser();
  const router = useRouter();
  const pathname = usePathname();

  const publicRoute = isPublicRoute(pathname);

  useEffect(() => {
    if (publicRoute) return;
    if (!loading) {
      if (!user) {
        // Not logged in, redirect to appropriate login page
        const loginPath = requireAdmin ? "/admin/login" : "/use/login";
        router.push(`${loginPath}?redirect=${encodeURIComponent(pathname)}`);
      } else if (requireAdmin && !isAdmin) {
        // Logged in but not an admin, redirect to admin login or unauthorized page
        router.push("/admin/login?error=not_admin");
      }
    }
  }, [user, loading, isAdmin, requireAdmin, router, pathname, publicRoute]);

  if (publicRoute) {
    return <>{children}</>;
  }

  if (loading) {
    return (
      <div className="flex h-screen w-full items-center justify-center bg-white">
        <div className="flex flex-col items-center gap-4">
          <div className="h-8 w-8 animate-spin rounded-full border-4 border-[#1a1612] border-t-transparent"></div>
          <p className="text-sm font-medium text-[#6c757d]">正在验证身份...</p>
        </div>
      </div>
    );
  }

  // If we shouldn't be here, don't render children while redirecting
  if (!user || (requireAdmin && !isAdmin)) {
    return null;
  }

  return <>{children}</>;
}
