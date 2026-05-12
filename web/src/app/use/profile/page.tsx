"use client";

import React from "react";
import { User, Shield, Zap, History, Settings, ExternalLink, Cpu } from "lucide-react";

export default function ProfilePage() {
  return (
    <div className="max-w-4xl mx-auto py-12 px-6">
      <div className="flex items-center gap-6 mb-12">
        <div className="h-20 w-20 rounded-3xl bg-gradient-to-br from-[#1a1612] to-[#495057] flex items-center justify-center text-white text-3xl font-bold shadow-xl">
          U
        </div>
        <div>
          <h1 className="text-3xl font-bold text-[#1a1612]">User Profile</h1>
          <div className="flex items-center gap-2 mt-2">
            <span className="text-xs font-bold bg-[#f1f1f1] text-[#6b6259] px-2 py-1 rounded-md">FREE PLAN</span>
            <span className="text-xs text-[#a1a1aa]">Joined May 2026</span>
          </div>
        </div>
      </div>

      <div className="grid grid-cols-1 md:grid-cols-3 gap-6 mb-12">
        {[
          { label: "已执行任务", value: "128", icon: History, color: "text-blue-500" },
          { label: "活跃 Agent", value: "5", icon: Zap, color: "text-orange-500" },
          { label: "本地连接状态", value: "已连接", icon: Cpu, color: "text-green-500" },
        ].map((stat, i) => (
          <div key={i} className="bg-white border border-[rgba(0,0,0,0.05)] rounded-2xl p-6 shadow-sm">
            <div className="flex items-center gap-3 mb-3">
              <stat.icon size={18} className={stat.color} />
              <span className="text-xs font-bold text-[#a1a1aa] uppercase tracking-widest">{stat.label}</span>
            </div>
            <div className="text-2xl font-bold text-[#1a1612]">{stat.value}</div>
          </div>
        ))}
      </div>

      <div className="space-y-6">
        <h2 className="text-sm font-bold text-[#1a1612] uppercase tracking-widest mb-4">账户设置</h2>
        
        <div className="bg-white border border-[rgba(0,0,0,0.05)] rounded-2xl overflow-hidden divide-y divide-[rgba(0,0,0,0.05)]">
          {[
            { label: "连接本地桌面节点", desc: "允许云端 Agent 访问你的本地文件和工具", icon: Cpu },
            { label: "API 密钥管理", desc: "创建用于集成自定义工具的密钥", icon: Shield },
            { label: "偏好设置", desc: "语言、主题、通知选项", icon: Settings },
          ].map((item, i) => (
            <button key={i} className="w-full flex items-center justify-between p-5 hover:bg-gray-50 transition-colors group">
              <div className="flex items-center gap-4">
                <div className="p-2 bg-gray-100 rounded-xl text-[#6b6259] group-hover:bg-white transition-colors">
                  <item.icon size={20} />
                </div>
                <div className="text-left">
                  <div className="text-sm font-bold text-[#1a1612]">{item.label}</div>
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
