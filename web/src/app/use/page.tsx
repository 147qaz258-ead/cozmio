"use client";

import { Topbar } from "@/components/use/Topbar";
import { AgentGrid } from "@/components/use/AgentGrid";
import { InputBox } from "@/components/use/InputBox";
import { Plus } from "lucide-react";

export default function UsePage() {
  return (
    <>
      <Topbar 
        title="发现 Agents" 
        actions={
          <button className="use-topbar-btn use-topbar-btn-primary flex items-center gap-2">
            <Plus className="h-4 w-4" />
            新建任务
          </button>
        } 
      />
      <div className="use-content">
        <div className="use-content-scroll">
          <div className="mb-10">
            <h1 className="text-3xl font-bold tracking-tight text-[#1a1612]">发现 Agent</h1>
            <p className="mt-2 text-[#71717a]">选择一个 Agent，开始你的任务</p>
          </div>
          <AgentGrid />
        </div>
      </div>
      <InputBox />
    </>
  );
}