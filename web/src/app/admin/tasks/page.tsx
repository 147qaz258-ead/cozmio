"use client";

import { useEffect, useState } from "react";
import { adminGetTasks } from "@/lib/api";
import { Task } from "@/lib/types";
import { Search, Filter, MoreHorizontal, Eye, Trash2, RefreshCw } from "lucide-react";
import Link from "next/link";

export default function AdminTasksPage() {
  const [tasks, setTasks] = useState<Task[]>([]);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    fetchTasks();
  }, []);

  const fetchTasks = async () => {
    setLoading(true);
    try {
      // Note: PaginatedResponse handling
      const response = await adminGetTasks();
      setTasks(Array.isArray(response) ? response : (response as any).data || (response as any).items || []);
    } catch (err) {
      console.error("Fetch tasks failed:", err);
    } finally {
      setLoading(false);
    }
  };

  return (
    <div className="space-y-6">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-2xl font-bold text-[#1a1612]">全网任务流水</h1>
          <p className="text-[#6c757d] text-sm mt-1">监控系统中所有 Agent 的执行状态</p>
        </div>
        <button 
          onClick={fetchTasks}
          className="use-topbar-btn flex items-center gap-2"
        >
          <RefreshCw className={`h-4 w-4 ${loading ? "animate-spin" : ""}`} />
          刷新数据
        </button>
      </div>

      {/* Filters Bar */}
      <div className="flex items-center gap-4 bg-white p-4 rounded-xl border border-[#e9ecef] shadow-sm">
        <div className="relative flex-1">
          <Search className="absolute left-3 top-1/2 -translate-y-1/2 h-4 w-4 text-[#adb5bd]" />
          <input 
            type="text" 
            placeholder="搜索任务 ID 或标题..." 
            className="w-full pl-10 pr-4 py-2 bg-[#f8f9fa] border-none rounded-lg text-sm focus:ring-2 focus:ring-[#1a1612]/10 outline-none"
          />
        </div>
        <button className="use-topbar-btn flex items-center gap-2">
          <Filter className="h-4 w-4" />
          筛选状态
        </button>
      </div>

      {/* Tasks Table */}
      <div className="bg-white rounded-2xl border border-[#e9ecef] shadow-sm overflow-hidden">
        <table className="w-full text-left border-collapse">
          <thead>
            <tr className="bg-[#f8f9fa] border-b border-[#e9ecef]">
              <th className="px-6 py-4 text-xs font-bold text-[#6c757d] uppercase tracking-wider">任务信息</th>
              <th className="px-6 py-4 text-xs font-bold text-[#6c757d] uppercase tracking-wider">用户/Agent</th>
              <th className="px-6 py-4 text-xs font-bold text-[#6c757d] uppercase tracking-wider">状态</th>
              <th className="px-6 py-4 text-xs font-bold text-[#6c757d] uppercase tracking-wider">创建时间</th>
              <th className="px-6 py-4 text-xs font-bold text-[#6c757d] uppercase tracking-wider text-right">操作</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-[#f1f3f5]">
            {loading ? (
              [...Array(5)].map((_, i) => (
                <tr key={i} className="animate-pulse">
                  <td colSpan={5} className="px-6 py-8 h-16 bg-[#fcfcfc]/50"></td>
                </tr>
              ))
            ) : tasks.map((task) => (
              <tr key={task.id} className="hover:bg-[#f8f9fa] transition-colors">
                <td className="px-6 py-4">
                  <div className="text-sm font-semibold text-[#1a1612] truncate max-w-[200px]">{task.title}</div>
                  <div className="text-[10px] text-[#adb5bd] font-mono mt-0.5">{task.id}</div>
                </td>
                <td className="px-6 py-4">
                  <div className="text-xs text-[#495057]">ID: {(task as any).userId?.slice(0,8) || "System"}</div>
                  <div className="text-[10px] text-[#adb5bd] mt-0.5">Agent: {(task as any).agentId || "N/A"}</div>
                </td>
                <td className="px-6 py-4">
                  <span className={`inline-flex items-center gap-1 px-2 py-1 rounded-full text-[10px] font-bold ${
                    task.status === "done" ? "bg-green-50 text-green-600" : 
                    task.status === "processing" ? "bg-blue-50 text-blue-600" : "bg-amber-50 text-amber-600"
                  }`}>
                    {task.status.toUpperCase()}
                  </span>
                </td>
                <td className="px-6 py-4 text-xs text-[#6c757d]">
                  {new Date(task.createdAt).toLocaleString()}
                </td>
                <td className="px-6 py-4 text-right">
                  <div className="flex justify-end gap-2">
                    <button className="p-2 hover:bg-[#f1f3f5] rounded-lg text-[#6c757d] transition">
                      <Eye className="h-4 w-4" />
                    </button>
                    <button className="p-2 hover:bg-red-50 rounded-lg text-red-500 transition">
                      <Trash2 className="h-4 w-4" />
                    </button>
                  </div>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        
        {!loading && tasks.length === 0 && (
          <div className="py-20 text-center text-[#adb5bd] text-sm">
            暂无任务流水
          </div>
        )}

        {/* Pagination placeholder */}
        <div className="px-6 py-4 bg-[#f8f9fa] border-t border-[#e9ecef] flex items-center justify-between">
          <span className="text-xs text-[#6c757d]">共 {tasks.length} 条记录</span>
          <div className="flex gap-2">
            <button disabled className="use-topbar-btn text-[11px] disabled:opacity-50">上一页</button>
            <button disabled className="use-topbar-btn text-[11px] disabled:opacity-50">下一页</button>
          </div>
        </div>
      </div>
    </div>
  );
}