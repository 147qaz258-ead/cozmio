"use client";

import { AgentGrid } from "@/components/use/AgentGrid";
import { Topbar } from "@/components/use/Topbar";
import { ArrowLeft, Search } from "lucide-react";

export default function UseAgentsPage() {
  return (
    <>
      <Topbar
        title="Agent 目录"
        actions={
          <a href="/use" className="use-topbar-btn use-topbar-btn-primary flex items-center gap-2">
            <Search className="h-4 w-4" />
            一句话匹配
          </a>
        }
      />
      <div className="use-content">
        <div className="use-content-scroll">
          <div className="mb-8 flex flex-col gap-4 md:flex-row md:items-end md:justify-between">
            <div>
              <a href="/use" className="mb-4 inline-flex items-center gap-2 text-sm font-semibold text-[#4c6966] hover:text-[#237768]">
                <ArrowLeft className="h-4 w-4" />
                返回 Agent Finder
              </a>
              <h1 className="text-3xl font-black tracking-normal text-[#15201f]">Agent 目录</h1>
              <p className="mt-2 max-w-[620px] text-[#657372]">
                目录用于浏览能力边界。真正开始时，先用一句话匹配会更快。
              </p>
            </div>
          </div>
          <AgentGrid />
        </div>
      </div>
    </>
  );
}
