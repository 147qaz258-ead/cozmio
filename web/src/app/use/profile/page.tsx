"use client";

import { useEffect, useState } from "react";
import Link from "next/link";
import { getMe, getTasks, logout } from "@/lib/api";
import type { User } from "@/lib/types";

export default function ProfilePage() {
  const [user, setUser] = useState<User | null>(null);
  const [tasks, setTasks] = useState<{ total: number; done: number; active: number } | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [loggingOut, setLoggingOut] = useState(false);

  useEffect(() => {
    Promise.all([getMe().catch(() => null), getTasks({ pageSize: 100 }).catch(() => [])])
      .then(([me, taskList]) => {
        setUser(me as User | null);
        if (Array.isArray(taskList)) {
          const done = taskList.filter((t: any) => t.status === "done").length;
          const active = taskList.filter((t: any) => ["submitted", "queued", "processing", "needs_review"].includes(t.status)).length;
          setTasks({ total: taskList.length, done, active });
        }
      })
      .catch(() => setError("无法加载个人资料"))
      .finally(() => setLoading(false));
  }, []);

  const handleLogout = async () => {
    setLoggingOut(true);
    try {
      await logout();
      setUser(null);
    } catch {
      // ignore
    }
    setLoggingOut(false);
  };

  if (loading) {
    return (
      <div className="rounded-xl border border-[#e5e5e5] bg-white p-10 text-center text-sm text-[#6b6259]">
        加载中...
      </div>
    );
  }

  return (
    <div className="space-y-5">
      {!user ? (
        <div className="rounded-xl border border-[#e5e5e5] bg-white p-10 text-center">
          <p className="text-lg font-semibold text-[#1a1612]">登录后查看个人资料</p>
          <p className="mt-2 text-sm text-[#6b6259]">登录可以保存任务历史，查看交付记录和个人统计。</p>
          <Link href="/request" className="mt-5 inline-flex h-10 items-center rounded-lg bg-[#1a1612] px-5 text-sm font-semibold text-white hover:bg-[#2a2521]">
            登录 / 注册
          </Link>
        </div>
      ) : (
        <>
          {/* User info card */}
          <div className="rounded-xl border border-[#e5e5e5] bg-white p-6">
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-4">
                <div className="h-12 w-12 rounded-full bg-gradient-to-br from-[#ffd589] to-[#7ee089]" />
                <div>
                  <p className="text-base font-semibold text-[#1a1612]">{user.name || user.email}</p>
                  <p className="text-sm text-[#6b6259]">{user.email}</p>
                </div>
              </div>
              <button
                onClick={handleLogout}
                disabled={loggingOut}
                className="rounded-lg border border-[#e5e5e5] px-4 py-2 text-sm font-medium text-[#6b6259] transition hover:border-[#d4d4d4] hover:text-[#1a1612] disabled:opacity-50"
              >
                {loggingOut ? "退出中..." : "退出登录"}
              </button>
            </div>
          </div>

          {/* Usage stats */}
          {tasks && (
            <div className="grid gap-4 sm:grid-cols-3">
              {[
                { label: "提交任务", value: tasks.total },
                { label: "进行中", value: tasks.active },
                { label: "已完成", value: tasks.done },
              ].map(({ label, value }) => (
                <div key={label} className="rounded-xl border border-[#e5e5e5] bg-white p-5 text-center">
                  <p className="text-3xl font-bold text-[#1a1612]">{value}</p>
                  <p className="mt-1 text-sm text-[#6b6259]">{label}</p>
                </div>
              ))}
            </div>
          )}

          {/* Actions */}
          <div className="flex gap-3">
            <Link href="/use/tasks" className="inline-flex h-9 items-center rounded-lg bg-[#1a1612] px-4 text-sm font-semibold text-white hover:bg-[#2a2521]">
              查看任务历史
            </Link>
            <Link href="/use/tasks/new" className="inline-flex h-9 items-center rounded-lg border border-[#e5e5e5] px-4 text-sm font-semibold text-[#1a1612] hover:border-[#d4d4d4]">
              新建任务
            </Link>
          </div>

          {error && <p className="rounded-lg border border-red-200 bg-red-50 p-4 text-sm text-red-700">{error}</p>}
        </>
      )}
    </div>
  );
}
