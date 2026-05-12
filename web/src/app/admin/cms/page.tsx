"use client";

import React, { useState, useEffect } from "react";
import Link from "next/link";
import { Plus, MoreVertical, Book, FileText, ChevronRight } from "lucide-react";

// Types from our new schema
interface Volume {
  id: string;
  volNumber: string;
  title: string;
  description: string;
  status: "draft" | "published";
  articleCount?: number;
}

export default function CMSPage() {
  const [volumes, setVolumes] = useState<Volume[]>([]);
  const [loading, setLoading] = useState(true);

  // Mock data for initial UI, will be replaced by API call
  const mockVolumes: Volume[] = [
    { id: "1", volNumber: "1", title: "Cozmio 第一期：重构语义边界", description: "关于 Agent 事实与意图的分离实践。", status: "published", articleCount: 12 },
    { id: "2", volNumber: "2", title: "Cozmio 第二期：闭环修复机制", description: "从报错到自动修复的完整飞轮实现。", status: "published", articleCount: 8 },
    { id: "3", volNumber: "3", title: "Cozmio 第三期：云端执行架构", description: "大规模分布式 Agent 集群的调度模型。", status: "draft", articleCount: 0 },
  ];

  useEffect(() => {
    async function fetchVolumes() {
      try {
        const response = await fetch("http://localhost:3001/api/admin/cms/volumes");
        const data = await response.json();
        if (data.ok) {
          setVolumes(data.data);
        }
      } catch (err) {
        console.error("Failed to fetch volumes:", err);
      } finally {
        setLoading(false);
      }
    }
    fetchVolumes();
  }, []);

  return (
    <div className="max-w-6xl mx-auto">
      <div className="flex items-center justify-between mb-8">
        <div>
          <h1 className="text-2xl font-bold text-gray-900">内容管理</h1>
          <p className="text-gray-500 mt-1 text-sm">管理期刊卷次与文章章节</p>
        </div>
        <button className="flex items-center gap-2 px-4 py-2 bg-[#1a1612] text-white rounded-lg text-sm font-medium hover:opacity-90 transition">
          <Plus size={16} />
          新建期刊
        </button>
      </div>

      {loading ? (
        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-6">
          {[1, 2, 3].map(i => (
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
                <span className={`text-[10px] uppercase tracking-wider font-bold px-2 py-1 rounded ${
                  vol.status === "published" ? "bg-green-50 text-green-600" : "bg-orange-50 text-orange-600"
                }`}>
                  {vol.status === "published" ? "已发布" : "草稿"}
                </span>
              </div>
              
              <div className="flex-1">
                <div className="text-xs font-bold text-gray-400 mb-1">VOL. {vol.volNumber}</div>
                <h3 className="text-lg font-bold text-gray-900 group-hover:text-blue-600 transition-colors mb-2">
                  {vol.title}
                </h3>
                <p className="text-sm text-gray-500 line-clamp-2 leading-relaxed">
                  {vol.description}
                </p>
              </div>

              <div className="mt-6 pt-4 border-t border-gray-50 flex items-center justify-between text-gray-400">
                <div className="flex items-center gap-2 text-xs font-medium">
                  <FileText size={14} />
                  <span>{vol.articleCount} 篇文章</span>
                </div>
                <ChevronRight size={16} className="transform group-hover:translate-x-1 transition-transform" />
              </div>
            </Link>
          ))}
        </div>
      )}
    </div>
  );
}
