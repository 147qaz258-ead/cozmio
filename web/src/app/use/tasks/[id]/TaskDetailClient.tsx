"use client";

import React, { useState, useEffect } from "react";
import { ChevronLeft, Terminal, Bot, CheckCircle2, AlertCircle, Clock, Loader2 } from "lucide-react";
import Link from "next/link";
import { getTask } from "@/lib/api";
import { TaskDetail, TaskEvent, TaskStatus } from "@/lib/types";

function clsx(...classes: (string | false | undefined)[]) {
  return classes.filter(Boolean).join(" ");
}

const STATUS_BADGE: Record<TaskStatus, { label: string; classes: string; icon: React.ComponentType<{ size?: number }> }> = {
  submitted: { label: "已提交", classes: "text-gray-600 bg-gray-50", icon: Clock },
  queued: { label: "排队中", classes: "text-gray-600 bg-gray-50", icon: Clock },
  processing: { label: "执行中", classes: "text-blue-600 bg-blue-50", icon: Loader2 },
  needs_review: { label: "待审核", classes: "text-yellow-600 bg-yellow-50", icon: Clock },
  done: { label: "已完成", classes: "text-green-600 bg-green-50", icon: CheckCircle2 },
  failed: { label: "失败", classes: "text-red-600 bg-red-50", icon: AlertCircle },
  cancelled: { label: "已取消", classes: "text-gray-500 bg-gray-50", icon: AlertCircle },
};

export default function TaskDetailClient({ taskId }: { taskId: string }) {
  const [task, setTask] = useState<TaskDetail | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!taskId || taskId === "placeholder") {
      setLoading(false);
      return;
    }

    const fetchTask = () => {
      getTask(taskId)
        .then((data) => {
          setTask(data);
          setError(null);
        })
        .catch((err) => setError(err.message || "加载失败"))
        .finally(() => setLoading(false));
    };

    fetchTask();

    // Poll every 2 seconds while task is in non-terminal status
    const interval = setInterval(() => {
      if (task && (task.status === "done" || task.status === "failed" || task.status === "cancelled")) {
        return;
      }
      fetchTask();
    }, 2000);

    return () => clearInterval(interval);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [taskId]);

  if (taskId === "placeholder") {
    return (
      <div className="max-w-4xl mx-auto py-12 px-6">
        <p className="text-[#6b6259]">该路径仅用于构建占位，请从任务列表打开真实任务。</p>
        <Link href="/use/tasks" className="text-blue-500 hover:underline text-sm mt-2 inline-block">
          返回任务列表
        </Link>
      </div>
    );
  }

  if (loading) {
    return (
      <div className="max-w-4xl mx-auto py-12 px-6">
        <div className="h-32 bg-white/50 animate-pulse rounded-2xl border" />
      </div>
    );
  }

  if (error) {
    return (
      <div className="max-w-4xl mx-auto py-12 px-6">
        <Link href="/use/tasks" className="flex items-center gap-2 text-sm text-[#6b6259] hover:text-[#1a1612] mb-4">
          <ChevronLeft size={16} />
          返回列表
        </Link>
        <div className="text-center py-12">
          <p className="text-red-500 mb-2">{error}</p>
          <button onClick={() => window.location.reload()} className="text-sm text-blue-500 hover:underline">
            重试
          </button>
        </div>
      </div>
    );
  }

  if (!task) {
    return (
      <div className="max-w-4xl mx-auto py-12 px-6">
        <p className="text-[#6b6259]">任务不存在</p>
      </div>
    );
  }

  const badge = STATUS_BADGE[task.status] || STATUS_BADGE.submitted;
  const BadgeIcon = badge.icon;

  return (
    <div className="max-w-4xl mx-auto py-12 px-6">
      <div className="mb-8">
        <Link
          href="/use/tasks"
          className="flex items-center gap-2 text-sm text-[#6b6259] hover:text-[#1a1612] transition-colors group"
        >
          <ChevronLeft size={16} className="group-hover:-translate-x-0.5 transition-transform" />
          返回列表
        </Link>
        <div className="flex items-center justify-between mt-4">
          <h1 className="text-2xl font-bold text-[#1a1612]">{task.title}</h1>
          <span className={clsx("flex items-center gap-2 text-xs font-bold px-3 py-1 rounded-full", badge.classes)}>
            <BadgeIcon size={14} />
            {badge.label}
          </span>
        </div>
        <div className="mt-2 p-4 bg-[#f8f9fa] border border-[rgba(0,0,0,0.05)] rounded-2xl">
          <div className="text-xs text-[#a1a1aa] font-medium uppercase tracking-widest mb-1">指令内容</div>
          <p className="text-[#1a1612] font-medium whitespace-pre-wrap">{task.prompt}</p>
        </div>
        <div className="mt-2 text-xs text-[#a1a1aa]">
          创建于 {new Date(task.createdAt).toLocaleString()}
        </div>
      </div>

      {task.resultSummary && (
        <div className="mb-8 p-5 bg-white border border-green-100 rounded-2xl">
          <div className="text-xs font-bold text-green-600 uppercase tracking-widest mb-2">结果</div>
          <p className="text-[#1a1612] whitespace-pre-wrap leading-relaxed">{task.resultSummary}</p>
        </div>
      )}

      {task.errorMessage && (
        <div className="mb-8 p-5 bg-white border border-red-100 rounded-2xl">
          <div className="text-xs font-bold text-red-600 uppercase tracking-widest mb-2">错误</div>
          <p className="text-red-700 whitespace-pre-wrap leading-relaxed">{task.errorMessage}</p>
        </div>
      )}

      <div className="space-y-6">
        <div className="flex items-center gap-2 mb-2">
          <Terminal size={18} className="text-[#1a1612]" />
          <h2 className="text-sm font-bold text-[#1a1612]">执行日志 (Trace)</h2>
        </div>

        {task.events && task.events.length > 0 ? (
          <div className="relative border-l-2 border-[#f1f1f1] ml-3 pl-8 space-y-8">
            {task.events.map((event: TaskEvent) => (
              <div key={event.id} className="relative">
                <div
                  className={clsx(
                    "absolute -left-[37px] top-1 h-4 w-4 rounded-full border-2 border-white shadow-sm",
                    event.eventType === "result_added" && "bg-green-500",
                    event.eventType === "created" && "bg-blue-500",
                    !["result_added", "created"].includes(event.eventType) && "bg-[#1a1612]"
                  )}
                />

                <div className="bg-white border border-[rgba(0,0,0,0.05)] rounded-2xl p-5 shadow-sm hover:shadow-md transition-shadow">
                  <div className="flex items-center justify-between mb-3">
                    <div className="flex items-center gap-2">
                      {event.eventType === "note_added" ? (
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
                  <p className="text-sm text-[#495057] leading-relaxed font-medium whitespace-pre-wrap">
                    {event.message || event.eventType}
                  </p>
                </div>
              </div>
            ))}
          </div>
        ) : (
          <p className="text-sm text-[#a1a1aa] py-4">暂无执行记录</p>
        )}
      </div>
    </div>
  );
}
