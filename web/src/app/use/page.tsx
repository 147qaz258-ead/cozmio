"use client";

import { Suspense } from "react";
import { useSearchParams } from "next/navigation";
import { Topbar } from "@/components/use/Topbar";
import { AgentFinder } from "@/components/use/AgentFinder";
import { Search } from "lucide-react";

function UsePageContent() {
  const searchParams = useSearchParams();
  const request = searchParams.get("request") || "";
  const claimToken = searchParams.get("claimToken");

  return (
    <>
      <Topbar
        title="Agent Finder"
        actions={
          <a href="/use/agents" className="use-topbar-btn use-topbar-btn-primary flex items-center gap-2">
            <Search className="h-4 w-4" />
            Agent 目录
          </a>
        }
      />
      <AgentFinder variant="workspace" initialRequest={request} claimToken={claimToken} />
    </>
  );
}

export default function UsePage() {
  return (
    <Suspense fallback={null}>
      <UsePageContent />
    </Suspense>
  );
}
