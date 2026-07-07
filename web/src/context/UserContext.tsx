"use client";

import React, { createContext, useContext, useEffect, useState } from "react";
import { User } from "@/lib/types";
import { getMe, logout as apiLogout } from "@/lib/api";
import { useRouter, usePathname } from "next/navigation";

interface UserContextType {
  user: User | null;
  loading: boolean;
  login: (user: User) => void;
  logout: () => Promise<void>;
  isAdmin: boolean;
}

const UserContext = createContext<UserContextType | undefined>(undefined);

export function UserProvider({ children }: { children: React.ReactNode }) {
  const [user, setUser] = useState<User | null>(null);
  const [loading, setLoading] = useState(true);
  const router = useRouter();
  const pathname = usePathname();

  useEffect(() => {
    checkAuth();
  }, []);

  const checkAuth = async () => {
    // Check for mock admin token first (for testing)
    const isMockAdmin = typeof document !== "undefined" && document.cookie.includes("session_token=mock_admin_token");

    if (isMockAdmin) {
      setUser({ id: "admin-id", email: "admin@cozmio.net", name: "Admin (Mock)", role: "admin" } as any);
      setLoading(false);
      return;
    }

    const hasSessionToken = typeof document !== "undefined" && document.cookie.includes("session_token=");
    if (!hasSessionToken) {
      setUser(null);
      setLoading(false);
      return;
    }

    try {
      const userData = await getMe();
      setUser(userData);
    } catch (err) {
      setUser(null);
    } finally {
      setLoading(false);
    }
  };

  const login = (userData: User) => {
    setUser(userData);
  };

  const logout = async () => {
    try {
      await apiLogout();
      setUser(null);
      router.push("/");
    } catch (err) {
      console.error("Logout failed:", err);
      // Still clear local state
      setUser(null);
      router.push("/");
    }
  };

  const isAdmin = user?.role === "admin";

  return (
    <UserContext.Provider value={{ user, loading, login, logout, isAdmin }}>
      {children}
    </UserContext.Provider>
  );
}

export function useUser() {
  const context = useContext(UserContext);
  if (context === undefined) {
    throw new Error("useUser must be used within a UserProvider");
  }
  return context;
}
