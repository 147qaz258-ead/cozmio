"use client";

import React, { useState, useEffect } from "react";
import Link from "next/link";
import { Clock, CheckCircle2, AlertCircle, ChevronRight, Search } from "lucide-react";
import { clsx } from "clsx";
import { getTasks } from "@/lib/api";
import { Task, TaskStatus } from "@/lib/types";

export default function TasksPage() {
  const [tasks, setTasks] = useState<Task[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setLoading(true);
    getTasks()
      .then((data) => setTasks(data))
      .catch((err) => {
        console.error("Failed to load tasks:", err);
        setError(err.message || "加载失败");
      })
      .finally(() => setLoading(false));
  }, []);

  const getStatusIcon = (status: TaskStatus) => {
    switch (status) {
      case "done": return <CheckCircle2 className="text-green-500" size={18} />;
      case "processing": return <Clock className="text-blue-500 animate-pulse" size={18} />;
      case "failed": return <AlertCircle className="text-red-500" size={18} />;
      default: return <Clock className="text-gray-400" size={18} />;
    }
  };

  const getStatusLabel = (status: TaskStatus) => {
    switch (status) {
      case "done": return "已完成";
      case "processing": return "执行中";
      case "failed": return "失败";
      case "queued": return "排队中";
      case "needs_review": return "待审核";
      case "cancelled": return "已取消";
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
      ) : error ? (
        <div className="text-center py-12">
          <p className="text-red-500 mb-2">{error}</p>
          <button onClick={() => window.location.reload()} className="text-sm text-blue-500 hover:underline">
            重试
          </button>
        </div>
      ) : tasks.length === 0 ? (
        <div className="text-center py-12">
          <p className="text-[#6b6259]">暂无任务</p>
          <Link href="/use/tasks/new" className="text-sm text-blue-500 hover:underline mt-2 inline-block">
            创建第一个任务
          </Link>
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
                    task.status === "processing" ? "bg-blue-50 text-blue-600" : 
                    task.status === "failed" ? "bg-red-50 text-red-600" : "bg-gray-50 text-gray-600"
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
