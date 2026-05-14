import { ReactNode } from "react";
import { Sidebar } from "@/components/use/Sidebar";
import "@/app/use/use-shell.css";

import { AuthGuard } from "@/components/auth/AuthGuard";

export default function UseLayout({ children }: { children: ReactNode }) {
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