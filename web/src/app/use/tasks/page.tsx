"use client";

import React, { useState, useEffect } from "react";
import Link from "next/link";
import { ListChecks, Clock, CheckCircle2, AlertCircle, ChevronRight, Search } from "lucide-react";
import { clsx } from "clsx";

interface Task {
  id: string;
  title: string;
  status: "submitted" | "processing" | "done" | "failed";
  createdAt: string;
}

export default function TasksPage() {
  const [tasks, setTasks] = useState<Task[]>([]);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    // Mock fetching tasks from /api/tasks
    const mockTasks: Task[] = [
      { id: "task-1", title: "帮我分析一下这篇文章的逻辑缺陷", status: "done", createdAt: "2026-05-11T10:00:00Z" },
      { id: "task-2", title: "研究一下 Next.js 16 的核心变更", status: "processing", createdAt: "2026-05-11T11:20:00Z" },
      { id: "task-3", title: "重构 Auth 模块的鉴权逻辑", status: "failed", createdAt: "2026-05-10T15:45:00Z" },
    ];
    setTasks(mockTasks);
    setLoading(false);
  }, []);

  const getStatusIcon = (status: Task["status"]) => {
    switch (status) {
      case "done": return <CheckCircle2 className="text-green-500" size={18} />;
      case "processing": return <Clock className="text-blue-500 animate-pulse" size={18} />;
      case "failed": return <AlertCircle className="text-red-500" size={18} />;
      default: return <Clock className="text-gray-400" size={18} />;
    }
  };

  const getStatusLabel = (status: Task["status"]) => {
    switch (status) {
      case "done": return "已完成";
      case "processing": return "执行中";
      case "failed": return "失败";
      default: return "已提交";
    }
  };

  return (
    <div className="max-w-4xl mx-auto py-12 px-6">
      <div className="flex items-center justify-between mb-10">
        <div>
          <h1 className="text-3xl font-bold text-[#1a1612]">我的任务</h1>
          <p className="text-[#6b6259] mt-2">查看并管理你提交给 Agent 的所有指令</p>
        </div>
        <div className="relative">
          <Search className="absolute left-3 top-1/2 -translate-y-1/2 text-[#a1a1aa]" size={16} />
          <input 
            type="text" 
            placeholder="搜索任务..." 
            className="pl-10 pr-4 py-2 bg-white border border-[rgba(0,0,0,0.08)] rounded-xl text-sm focus:outline-none focus:ring-2 focus:ring-blue-500/20 transition-all"
          />
        </div>
      </div>

      {loading ? (
        <div className="space-y-4">
          {[1, 2, 3].map(i => <div key={i} className="h-20 bg-white/50 animate-pulse rounded-2xl border" />)}
        </div>
      ) : (
        <div className="space-y-3">
          {tasks.map((task) => (
            <Link 
              key={task.id}
              href={`/use/tasks/${task.id}`}
              className="group flex items-center gap-4 p-5 bg-white border border-[rgba(0,0,0,0.05)] rounded-2xl hover:shadow-lg hover:border-blue-100 transition-all duration-300"
            >
              <div className="flex-shrink-0">
                {getStatusIcon(task.status)}
              </div>
              
              <div className="flex-1 min-w-0">
                <h3 className="font-semibold text-[#1a1612] truncate group-hover:text-blue-600 transition-colors">
                  {task.title}
                </h3>
                <div className="flex items-center gap-3 mt-1">
                  <span className={clsx(
                    "text-[10px] font-bold uppercase tracking-wider px-2 py-0.5 rounded",
                    task.status === "done" ? "bg-green-50 text-green-600" : 
                    task.status === "processing" ? "bg-blue-50 text-blue-600" : "bg-red-50 text-red-600"
                  )}>
                    {getStatusLabel(task.status)}
                  </span>
                  <span className="text-xs text-[#a1a1aa]">
                    {new Date(task.createdAt).toLocaleString()}
                  </span>
                </div>
              </div>

              <ChevronRight size={18} className="text-[#d4d4d8] group-hover:translate-x-1 transition-transform" />
            </Link>
          ))}
        </div>
      )}
    </div>
  );
}