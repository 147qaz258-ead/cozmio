"use client";

import React, { useEffect, useState } from "react";
import { Shield, Zap, History, Settings, ExternalLink, Cpu } from "lucide-react";
import { useUser } from "@/context/UserContext";
import { getTasks, logout as apiLogout } from "@/lib/api";

export default function ProfilePage() {
  const { user, logout } = useUser();
  const [taskCount, setTaskCount] = useState<number | null>(null);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    if (!user) {
      setLoading(false);
      return;
    }
    getTasks({ pageSize: 1 })
      .then((tasks) => {
        // tasks is a paginated response; we need total count
        // For now, fetch all and count length (suboptimal but accurate)
        return getTasks({ pageSize: 100 });
      })
      .then((tasks) => setTaskCount(Array.isArray(tasks) ? tasks.length : 0))
      .catch(() => setTaskCount(0))
      .finally(() => setLoading(false));
  }, [user]);

  if (!user) {
    return (
      <div className="max-w-4xl mx-auto py-12 px-6">
        <p className="text-[#6b6259]">请先登录</p>
      </div>
    );
  }

  const initial = (user.name || user.email || "U").charAt(0).toUpperCase();
  const displayName = user.name || user.email || "User";
  const planLabel = user.role === "admin" ? "ADMIN" : "FREE PLAN";

  return (
    <div className="max-w-4xl mx-auto py-12 px-6">
      <div className="flex items-center gap-6 mb-12">
        <div className="h-20 w-20 rounded-3xl bg-gradient-to-br from-[#1a1612] to-[#495057] flex items-center justify-center text-white text-3xl font-bold shadow-xl">
          {initial}
        </div>
        <div>
          <h1 className="text-3xl font-bold text-[#1a1612]">{displayName}</h1>
          <div className="flex items-center gap-2 mt-2">
            <span className="text-xs font-bold bg-[#f1f1f1] text-[#6b6259] px-2 py-1 rounded-md">{planLabel}</span>
            <span className="text-xs text-[#a1a1aa]">{user.email}</span>
          </div>
        </div>
        <div className="ml-auto">
          <button
            onClick={() => logout()}
            className="px-4 py-2 text-sm border border-[rgba(0,0,0,0.08)] rounded-xl hover:bg-gray-50 transition-colors"
          >
            退出登录
          </button>
        </div>
      </div>

      <div className="grid grid-cols-1 md:grid-cols-3 gap-6 mb-12">
        <div className="bg-white border border-[rgba(0,0,0,0.05)] rounded-2xl p-6 shadow-sm">
          <div className="flex items-center gap-3 mb-3">
            <History size={18} className="text-blue-500" />
            <span className="text-xs font-bold text-[#a1a1aa] uppercase tracking-widest">已执行任务</span>
          </div>
          <div className="text-2xl font-bold text-[#1a1612]">
            {loading ? "..." : taskCount ?? 0}
          </div>
        </div>
        <div className="bg-white border border-[rgba(0,0,0,0.05)] rounded-2xl p-6 shadow-sm">
          <div className="flex items-center gap-3 mb-3">
            <Zap size={18} className="text-orange-500" />
            <span className="text-xs font-bold text-[#a1a1aa] uppercase tracking-widest">活跃 Agent</span>
          </div>
          <div className="text-2xl font-bold text-[#1a1612]">—</div>
        </div>
        <div className="bg-white border border-[rgba(0,0,0,0.05)] rounded-2xl p-6 shadow-sm">
          <div className="flex items-center gap-3 mb-3">
            <Cpu size={18} className="text-gray-400" />
            <span className="text-xs font-bold text-[#a1a1aa] uppercase tracking-widest">本地连接状态</span>
          </div>
          <div className="text-2xl font-bold text-[#1a1612]">未连接</div>
        </div>
      </div>

      <div className="space-y-6">
        <h2 className="text-sm font-bold text-[#1a1612] uppercase tracking-widest mb-4">账户设置</h2>
        
        <div className="bg-white border border-[rgba(0,0,0,0.05)] rounded-2xl overflow-hidden divide-y divide-[rgba(0,0,0,0.05)]">
          {[
            { label: "连接本地桌面节点", desc: "允许云端 Agent 访问你的本地文件和工具", icon: Cpu, disabled: true },
            { label: "API 密钥管理", desc: "创建用于集成自定义工具的密钥", icon: Shield, disabled: true },
            { label: "偏好设置", desc: "语言、主题、通知选项", icon: Settings, disabled: true },
          ].map((item, i) => (
            <button
              key={i}
              disabled={item.disabled}
              className="w-full flex items-center justify-between p-5 hover:bg-gray-50 transition-colors group disabled:opacity-50 disabled:cursor-not-allowed"
            >
              <div className="flex items-center gap-4">
                <div className="p-2 bg-gray-100 rounded-xl text-[#6b6259] group-hover:bg-white transition-colors">
                  <item.icon size={20} />
                </div>
                <div className="text-left">
                  <div className="text-sm font-bold text-[#1a1612]">
                    {item.label}
                    {item.disabled && <span className="ml-2 text-[10px] text-[#a1a1aa]">即将上线</span>}
                  </div>
                  <div className="text-xs text-[#a1a1aa] mt-0.5">{item.desc}</div>
                </div>
              </div>
              <ExternalLink size={16} className="text-[#d4d4d8]" />
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}
