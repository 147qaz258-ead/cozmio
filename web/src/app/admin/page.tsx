"use client";

import { useEffect, useState } from "react";
import { adminGetStats } from "@/lib/api";
import { LayoutDashboard, ListChecks, ShieldAlert, Users } from "lucide-react";

export default function AdminDashboard() {
  const [stats, setStats] = useState({ tasksCount: 0, agentsCount: 0, usersCount: 0 });
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    adminGetStats()
      .then(setStats)
      .catch(err => {
        console.error("Failed to fetch admin stats:", err);
        // Fallback to zeros if API fails
      })
      .finally(() => setLoading(false));
  }, []);

  const statCards = [
    { label: "总任务数", value: stats.tasksCount, icon: ListChecks, color: "bg-blue-50 text-blue-600" },
    { label: "活跃 Agent", value: stats.agentsCount, icon: ShieldAlert, color: "bg-green-50 text-green-600" },
    { label: "总用户数", value: stats.usersCount, icon: Users, color: "bg-purple-50 text-purple-600" },
  ];

  return (
    <div className="space-y-8">
      <div>
        <h1 className="text-2xl font-bold text-[#1a1612]">系统概览</h1>
        <p className="text-[#6c757d] text-sm mt-1">实时监控 Cozmio 网络运行状态</p>
      </div>

      <div className="grid grid-cols-1 md:grid-cols-3 gap-6">
        {statCards.map((card) => (
          <div key={card.label} className="bg-white p-6 rounded-2xl border border-[#e9ecef] shadow-sm">
            <div className="flex items-center justify-between">
              <div>
                <p className="text-sm font-medium text-[#6c757d]">{card.label}</p>
                <h3 className="text-3xl font-bold text-[#1a1612] mt-2">
                  {loading ? "..." : card.value.toLocaleString()}
                </h3>
              </div>
              <div className={`p-3 rounded-xl ${card.color}`}>
                <card.icon className="h-6 w-6" />
              </div>
            </div>
          </div>
        ))}
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-2 gap-8">
        <div className="bg-white p-6 rounded-2xl border border-[#e9ecef] shadow-sm">
          <h3 className="font-bold text-[#1a1612] mb-4">系统健康</h3>
          <div className="space-y-4">
            <div className="flex items-center justify-between py-2 border-b border-[#f1f3f5]">
              <span className="text-sm text-[#495057]">API 服务</span>
              <span className="text-xs font-bold text-green-500 bg-green-50 px-2 py-1 rounded">运行中</span>
            </div>
            <div className="flex items-center justify-between py-2 border-b border-[#f1f3f5]">
              <span className="text-sm text-[#495057]">数据库连接</span>
              <span className="text-xs font-bold text-green-500 bg-green-50 px-2 py-1 rounded">正常</span>
            </div>
            <div className="flex items-center justify-between py-2">
              <span className="text-sm text-[#495057]">Relay 引擎</span>
              <span className="text-xs font-bold text-amber-500 bg-amber-50 px-2 py-1 rounded">繁忙</span>
            </div>
          </div>
        </div>

        <div className="bg-white p-6 rounded-2xl border border-[#e9ecef] shadow-sm">
          <h3 className="font-bold text-[#1a1612] mb-4">快捷操作</h3>
          <div className="grid grid-cols-2 gap-4">
            <button className="p-4 rounded-xl border border-[#e9ecef] text-sm font-medium text-[#495057] hover:bg-[#f8f9fa] transition">
              清理缓存
            </button>
            <button className="p-4 rounded-xl border border-[#e9ecef] text-sm font-medium text-[#495057] hover:bg-[#f8f9fa] transition">
              系统日志
            </button>
            <button className="p-4 rounded-xl border border-[#e9ecef] text-sm font-medium text-[#495057] hover:bg-[#f8f9fa] transition">
              重启服务
            </button>
            <button className="p-4 rounded-xl border border-[#e9ecef] text-sm font-medium text-red-500 hover:bg-red-50 transition">
              紧急停止
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}