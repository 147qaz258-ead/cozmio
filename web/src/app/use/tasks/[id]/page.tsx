"use client";

import React, { useState, useEffect } from "react";
import { useParams } from "next/navigation";
import { ChevronLeft, Terminal, Bot, User, Clock, CheckCircle2 } from "lucide-react";
import Link from "next/link";

interface TaskEvent {
  id: string;
  eventType: string;
  message: string;
  createdAt: string;
}

export default function TaskDetailPage() {
  const { id } = useParams();
  const [loading, setLoading] = useState(true);
  const [events, setEvents] = useState<TaskEvent[]>([]);

  useEffect(() => {
    // Mock task trace events
    const mockEvents: TaskEvent[] = [
      { id: "e1", eventType: "created", message: "任务已接收，正在初始化执行环境...", createdAt: "2026-05-11T10:00:00Z" },
      { id: "e2", eventType: "thinking", message: "正在分析用户提供的文档，识别核心逻辑链...", createdAt: "2026-05-11T10:00:05Z" },
      { id: "e3", eventType: "acting", message: "正在执行代码审计，搜索潜在的竞态条件...", createdAt: "2026-05-11T10:00:15Z" },
      { id: "e4", eventType: "thinking", message: "发现 Auth 模块在 token 刷新时未加锁，确认为逻辑缺陷。", createdAt: "2026-05-11T10:00:45Z" },
      { id: "e5", eventType: "done", message: "分析完成，报告已生成。", createdAt: "2026-05-11T10:01:00Z" },
    ];
    setEvents(mockEvents);
    setLoading(false);
  }, [id]);

  return (
    <div className="max-w-4xl mx-auto py-12 px-6">
      <div className="mb-8">
        <Link href="/use/tasks" className="flex items-center gap-2 text-sm text-[#6b6259] hover:text-[#1a1612] transition-colors group">
          <ChevronLeft size={16} className="group-hover:-translate-x-0.5 transition-transform" />
          返回列表
        </Link>
        <div className="flex items-center justify-between mt-4">
          <h1 className="text-2xl font-bold text-[#1a1612]">任务执行详情</h1>
          <span className="flex items-center gap-2 text-xs font-bold text-green-600 bg-green-50 px-3 py-1 rounded-full">
            <CheckCircle2 size={14} />
            已完成
          </span>
        </div>
        <div className="mt-2 p-4 bg-[#f8f9fa] border border-[rgba(0,0,0,0.05)] rounded-2xl">
          <div className="text-xs text-[#a1a1aa] font-medium uppercase tracking-widest mb-1">当前指令</div>
          <p className="text-[#1a1612] font-medium">帮我分析一下这篇文章的逻辑缺陷</p>
        </div>
      </div>

      <div className="space-y-6">
        <div className="flex items-center gap-2 mb-2">
          <Terminal size={18} className="text-[#1a1612]" />
          <h2 className="text-sm font-bold text-[#1a1612]">执行日志 (Trace)</h2>
        </div>

        <div className="relative border-l-2 border-[#f1f1f1] ml-3 pl-8 space-y-8">
          {events.map((event, i) => (
            <div key={event.id} className="relative">
              {/* Dot on timeline */}
              <div className={clsx(
                "absolute -left-[37px] top-1 h-4 w-4 rounded-full border-2 border-white shadow-sm",
                event.eventType === "done" ? "bg-green-500" : "bg-[#1a1612]"
              )} />
              
              <div className="bg-white border border-[rgba(0,0,0,0.05)] rounded-2xl p-5 shadow-sm hover:shadow-md transition-shadow">
                <div className="flex items-center justify-between mb-3">
                  <div className="flex items-center gap-2">
                    {event.eventType === "thinking" ? (
                      <Bot size={14} className="text-blue-500" />
                    ) : (
                      <Terminal size={14} className="text-gray-400" />
                    )}
                    <span className="text-[10px] font-bold uppercase tracking-widest text-[#a1a1aa]">
                      {event.eventType}
                    </span>
                  </div>
                  <span className="text-[10px] font-mono text-[#d4d4d8]">
                    {new Date(event.createdAt).toLocaleTimeString()}
                  </span>
                </div>
                <p className="text-sm text-[#495057] leading-relaxed font-medium">
                  {event.message}
                </p>
              </div>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}

function clsx(...classes: string[]) {
  return classes.filter(Boolean).join(" ");
}