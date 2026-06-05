"use client";

import React, { useState, useEffect } from "react";
import Link from "next/link";
import { Plus, Book, FileText, ChevronRight, Clock } from "lucide-react";
import { clsx } from "clsx";

const API_BASE = process.env.NEXT_PUBLIC_API_BASE_URL || "http://localhost:3001/api";

interface Volume {
  id: string;
  volNumber: string;
  title: string;
  description: string;
  status: "draft" | "published";
  updatedAt?: string;
  articleCount?: number;
}

const MOCK_VOLUMES: Volume[] = [
  { id: "vol-1", volNumber: "1", title: "Cozmio 核心指南：从本地节点到 Agent 网络", description: "底层架构与记忆系统构建逻辑", status: "published", updatedAt: "2026-05-10" },
  { id: "vol-2", volNumber: "2", title: "Agent 语义边界与执行环境安全", description: "定义事实与推断的边界", status: "published", updatedAt: "2026-05-11" },
  { id: "vol-3", volNumber: "3", title: "跨链协作：Agent 之间的信任协议", description: "分布式执行环境下的共识机制", status: "draft", updatedAt: "2026-05-12" },
  { id: "vol-4", volNumber: "4", title: "长期记忆：RAG 之外的第二大脑", description: "基于向量数据库的持久化感知层", status: "draft", updatedAt: "2026-05-12" },
  { id: "vol-5", volNumber: "5", title: "真实交付：将模型输出转化为生产力", description: "Action 层的高级封装与验证机制", status: "draft", updatedAt: "2026-05-12" },
];

export default function CMSPage() {
  const [volumes, setVolumes] = useState<Volume[]>([]);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    async function fetchVolumes() {
      try {
        const response = await fetch(`${API_BASE}/admin/cms/volumes`, {
          credentials: "include",
          signal: AbortSignal.timeout(3000),
        });
        const data = await response.json();
        if (data.ok && data.data && data.data.length > 0) {
          setVolumes(data.data);
        } else {
          setVolumes(MOCK_VOLUMES);
        }
      } catch (err) {
        console.error("Fetch failed, using mock data:", err);
        setVolumes(MOCK_VOLUMES);
      } finally {
        setLoading(false);
      }
    }
    fetchVolumes();
  }, []);

  return (
    <div className="max-w-6xl mx-auto">
      <div className="flex items-center justify-between mb-6">
        <div>
          <h1 className="text-2xl font-bold text-gray-900">内容管理</h1>
          <p className="text-gray-500 mt-1 text-sm">发布和管理独立博客文章与精选期刊合订本</p>
        </div>
        <button className="flex items-center gap-2 px-4 py-2 bg-[#1a1612] text-white rounded-lg text-sm font-medium hover:opacity-90 transition">
          <Plus size={16} />
          新建期刊
        </button>
      </div>

      {/* CMS Navigation Tabs */}
      <div className="flex border-b border-gray-200 mb-8 gap-6">
        <Link
          href="/admin/cms/posts"
          className="pb-3 text-sm font-semibold transition-all relative text-gray-400 hover:text-gray-600"
        >
          独立博客文章
        </Link>
        <Link
          href="/admin/cms"
          className="pb-3 text-sm font-semibold transition-all relative text-gray-900 border-b-2 border-[#1a1612]"
        >
          期刊合订精选
        </Link>
      </div>

      {loading ? (
        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-6">
          {[1, 2, 3].map((i) => (
            <div key={i} className="h-64 bg-gray-100 animate-pulse rounded-2xl border" />
          ))}
        </div>
      ) : (
        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-6">
          {volumes.map((vol) => (
            <Link
              key={vol.id}
              href={`/admin/cms/${vol.id}`}
              className="group bg-white border border-gray-200 rounded-2xl p-6 hover:shadow-xl hover:border-gray-300 transition-all duration-300 flex flex-col h-full"
            >
              <div className="flex items-start justify-between mb-4">
                <div className="p-2 bg-gray-50 rounded-lg text-gray-400 group-hover:text-blue-600 transition-colors">
                  <Book size={24} />
                </div>
                <span
                  className={`text-[10px] uppercase tracking-wider font-bold px-2 py-1 rounded ${
                    vol.status === "published"
                      ? "bg-green-50 text-green-600"
                      : "bg-orange-50 text-orange-600"
                  }`}
                >
                  {vol.status === "published" ? "已发布" : "草稿"}
                </span>
              </div>

              <div className="flex-1">
                <div className="text-xs font-bold text-gray-400 mb-1">
                  VOL. {vol.volNumber}
                </div>
                <h3 className="text-lg font-bold text-gray-900 group-hover:text-blue-600 transition-colors mb-2">
                  {vol.title}
                </h3>
                <p className="text-sm text-gray-500 line-clamp-2 leading-relaxed">
                  {vol.description}
                </p>
              </div>

              <div className="mt-6 pt-4 border-t border-gray-50 flex items-center justify-between text-gray-400">
                <div className="flex items-center gap-2 text-xs font-medium">
                  <Clock size={14} />
                  <span>{vol.updatedAt ? new Date(vol.updatedAt).toLocaleDateString("zh-CN") : "-"}</span>
                </div>
                <ChevronRight
                  size={16}
                  className="transform group-hover:translate-x-1 transition-transform"
                />
              </div>
            </Link>
          ))}
        </div>
      )}
    </div>
  );
}
