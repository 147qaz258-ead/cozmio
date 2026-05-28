"use client";

import { useState, useEffect, useCallback } from "react";

const API_BASE = process.env.NEXT_PUBLIC_API_BASE_URL || "http://localhost:3000";
const PAGE_SIZE = 50;

interface InterestStats {
  readonly total: number;
  readonly with_email: number;
  readonly today_total: number;
  readonly today_email: number;
  readonly trend7d: readonly TrendDay[];
}

interface TrendDay {
  readonly date: string;
  readonly clicks: number;
  readonly emails: number;
}

interface InterestRow {
  readonly ts: string;
  readonly email: string | null;
  readonly ref: string | null;
}

interface StatsResponse {
  readonly data: InterestStats | null;
}

interface ListResponse {
  readonly data: {
    readonly rows: readonly InterestRow[];
  } | null;
}

function StatCard({ label, value }: { readonly label: string; readonly value: number | null | undefined }) {
  return (
    <div className="bg-white rounded-2xl shadow p-6">
      <div className="text-sm text-[#625b54]">{label}</div>
      <div className="text-4xl font-bold mt-2 text-[#151515]">{value ?? "—"}</div>
    </div>
  );
}

function Trend7d({ data }: { readonly data: readonly TrendDay[] }) {
  if (data.length === 0) {
    return <p className="text-sm text-[#625b54]">暂无趋势数据</p>;
  }
  const max = Math.max(1, ...data.map(d => d.clicks));
  return (
    <div className="space-y-2">
      {data.map(d => (
        <div key={d.date} className="flex items-center gap-3">
          <div className="w-24 text-sm text-[#625b54]">{d.date}</div>
          <div className="flex-1 h-6 bg-[#faf8f5] rounded">
            <div className="h-full bg-[#151515] rounded" style={{ width: `${(d.clicks / max) * 100}%` }} />
          </div>
          <div className="w-20 text-sm font-bold text-right text-[#151515]">{d.clicks} / {d.emails}</div>
        </div>
      ))}
    </div>
  );
}

export default function AdminInterestPage() {
  const [stats, setStats] = useState<InterestStats | null>(null);
  const [rows, setRows] = useState<readonly InterestRow[]>([]);
  const [loading, setLoading] = useState(true);
  const [page, setPage] = useState(1);

  const fetchData = useCallback(() => {
    setLoading(true);
    Promise.all([
      fetch(`${API_BASE}/api/admin/interest/stats`, { credentials: "include" })
        .then(r => r.json() as Promise<StatsResponse>)
        .catch((): StatsResponse => ({ data: null })),
      fetch(`${API_BASE}/api/admin/interest/list?limit=${PAGE_SIZE}&offset=${(page - 1) * PAGE_SIZE}`, { credentials: "include" })
        .then(r => r.json() as Promise<ListResponse>)
        .catch((): ListResponse => ({ data: null })),
    ]).then(([s, l]) => {
      setStats(s.data ?? null);
      setRows(l.data?.rows ?? []);
    }).finally(() => setLoading(false));
  }, [page]);

  useEffect(() => {
    fetchData();
  }, [fetchData]);

  const handlePrevPage = useCallback(() => {
    setPage(p => Math.max(1, p - 1));
  }, []);

  const handleNextPage = useCallback(() => {
    setPage(p => p + 1);
  }, []);

  const handleCopyEmail = useCallback((email: string) => {
    navigator.clipboard.writeText(email);
  }, []);

  return (
    <div>
      <div className="flex items-center justify-between mb-6">
        <h1 className="text-3xl font-bold text-[#151515]">Cozmio Interest</h1>
        <div className="flex items-center gap-3">
          <button
            onClick={() => location.reload()}
            className="rounded-lg border border-[#e9ecef] px-4 py-2 text-sm font-medium text-[#495057] hover:bg-[#f1f3f5]"
          >
            刷新
          </button>
          <a
            href={`${API_BASE}/api/admin/interest/export.csv`}
            download
            className="rounded-lg bg-[#1a1612] px-4 py-2 text-sm font-medium text-white hover:bg-[#2d2520]"
          >
            导出 CSV
          </a>
        </div>
      </div>

      {/* 4 stat cards */}
      <div className="grid grid-cols-4 gap-4 mb-6">
        <StatCard label="累计点击" value={stats?.total} />
        <StatCard label="累计邮箱" value={stats?.with_email} />
        <StatCard label="今日点击" value={stats?.today_total} />
        <StatCard label="今日新增邮箱" value={stats?.today_email} />
      </div>

      {/* 7-day trend */}
      <div className="bg-white rounded-2xl shadow p-6 mb-6">
        <h2 className="font-bold text-lg mb-4 text-[#151515]">最近 7 天趋势</h2>
        <Trend7d data={stats?.trend7d ?? []} />
      </div>

      {/* Email list table */}
      <div className="bg-white rounded-2xl shadow overflow-hidden">
        <table className="w-full">
          <thead className="bg-[#faf8f5]">
            <tr>
              <th className="px-6 py-3 text-left text-xs font-bold text-[#625b54]">时间</th>
              <th className="px-6 py-3 text-left text-xs font-bold text-[#625b54]">邮箱</th>
              <th className="px-6 py-3 text-left text-xs font-bold text-[#625b54]">来源</th>
              <th className="px-6 py-3 text-left text-xs font-bold text-[#625b54]">操作</th>
            </tr>
          </thead>
          <tbody>
            {loading ? (
              <tr><td colSpan={4} className="p-8 text-center text-[#625b54]">Loading...</td></tr>
            ) : rows.length === 0 ? (
              <tr><td colSpan={4} className="p-8 text-center text-[#625b54]">还没有人留邮箱，安心等</td></tr>
            ) : (
              rows.map((r, i) => {
                const email = r.email;
                return (
                  <tr key={`${r.ts}-${i}`} className="border-t border-black/5">
                    <td className="px-6 py-4 text-[#625b54]">{new Date(r.ts).toLocaleString()}</td>
                    <td className="px-6 py-4 font-medium text-[#151515]">{email ?? "—"}</td>
                    <td className="px-6 py-4 text-[#625b54]">{r.ref ?? "direct"}</td>
                    <td className="px-6 py-4">
                      {email && (
                        <button
                          onClick={() => handleCopyEmail(email)}
                          className="text-sm font-bold text-[#151515] hover:underline"
                        >
                          复制
                        </button>
                      )}
                    </td>
                  </tr>
                );
              })
            )}
          </tbody>
        </table>
      </div>

      {/* Pagination */}
      <div className="flex justify-center gap-2 mt-6">
        <button
          onClick={handlePrevPage}
          disabled={page === 1}
          className="rounded-lg bg-[#1a1612] px-4 py-2 text-sm font-medium text-white disabled:opacity-40 hover:bg-[#2d2520]"
        >
          上一页
        </button>
        <span className="px-4 py-2 text-[#625b54]">第 {page} 页</span>
        <button
          onClick={handleNextPage}
          disabled={rows.length < PAGE_SIZE}
          className="rounded-lg bg-[#1a1612] px-4 py-2 text-sm font-medium text-white disabled:opacity-40 hover:bg-[#2d2520]"
        >
          下一页
        </button>
      </div>
    </div>
  );
}
