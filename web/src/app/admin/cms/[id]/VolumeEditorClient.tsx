"use client";

import React, { useState, useEffect } from "react";
import { ChevronLeft, Plus, FileText, Settings, Rocket, ArrowUpRight } from "lucide-react";
import Link from "next/link";
import CozmioEditor from "@/components/admin/CozmioEditor";

const API_BASE = process.env.NEXT_PUBLIC_API_BASE_URL || "http://localhost:3001/api";

interface Article {
  id: string;
  title: string;
  order: string;
  status: string;
  content: string;
}

export default function VolumeEditorClient({ volumeId }: { volumeId: string }) {
  const [activeArticleId, setActiveArticleId] = useState<string | null>(null);
  const [articles, setArticles] = useState<Article[]>([]);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    async function fetchArticles() {
      try {
        const response = await fetch(`${API_BASE}/admin/cms/volumes/${volumeId}`, {
          credentials: "include",
        });
        const data = await response.json();
        if (data.ok && data.data?.articles) {
          setArticles(data.data.articles);
          if (data.data.articles.length > 0) setActiveArticleId(data.data.articles[0].id);
        }
      } catch (err) {
        console.error("Failed to fetch articles:", err);
      } finally {
        setLoading(false);
      }
    }
    fetchArticles();
  }, [volumeId]);

  const handleSave = async (content: string) => {
    if (!activeArticleId) return;
    try {
      await fetch(`${API_BASE}/admin/cms/articles/${activeArticleId}`, {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        credentials: "include",
        body: JSON.stringify({ content }),
      });
    } catch (err) {
      console.error("Save failed:", err);
    }
  };

  const activeArticle = articles.find(a => a.id === activeArticleId);

  return (
    <div className="flex h-[calc(100vh-140px)] -m-8">
      <div className="w-72 border-r bg-white flex flex-col">
        <div className="p-4 border-b flex items-center justify-between">
          <h3 className="text-sm font-bold text-gray-900">章节列表</h3>
          <button className="p-1 hover:bg-gray-100 rounded-md text-gray-500">
            <Plus size={16} />
          </button>
        </div>
        <div className="flex-1 overflow-y-auto p-2 space-y-1">
          {articles.map((art) => (
            <button
              key={art.id}
              onClick={() => setActiveArticleId(art.id)}
              className={`w-full flex items-center gap-3 px-3 py-2.5 rounded-lg text-sm transition-all ${
                activeArticleId === art.id
                  ? "bg-blue-50 text-blue-700 shadow-sm border-blue-100"
                  : "text-gray-600 hover:bg-gray-50 border-transparent"
              } border`}
            >
              <FileText size={16} className={activeArticleId === art.id ? "text-blue-600" : "text-gray-400"} />
              <div className="flex-1 text-left truncate font-medium">{art.title}</div>
              {art.status === "draft" && (
                <div className="w-1.5 h-1.5 rounded-full bg-orange-400" />
              )}
            </button>
          ))}
        </div>
        <div className="p-4 border-t bg-gray-50/50">
          <button className="w-full flex items-center justify-center gap-2 py-2 bg-white border border-gray-200 rounded-lg text-xs font-bold text-gray-600 hover:border-gray-300 transition-colors">
            <Rocket size={14} className="text-blue-500" />
            发布全卷
          </button>
        </div>
      </div>

      <div className="flex-1 flex flex-col bg-[#f8f9fa] p-6 overflow-hidden">
        <div className="mb-4 flex items-center justify-between">
          <div className="flex items-center gap-4">
            <Link href="/admin/cms" className="p-2 hover:bg-white rounded-lg transition-colors border border-transparent hover:border-gray-200">
              <ChevronLeft size={20} className="text-gray-500" />
            </Link>
            <div>
              <h2 className="text-lg font-bold text-gray-900 leading-tight">
                {activeArticle?.title || "选择章节开始编辑"}
              </h2>
              <div className="text-[10px] text-gray-400 font-mono uppercase tracking-widest mt-0.5">
                VOLUME ID: {volumeId} • ARTICLE ID: {activeArticleId}
              </div>
            </div>
          </div>
          <div className="flex items-center gap-2">
            <button className="p-2 text-gray-400 hover:text-gray-600 hover:bg-white rounded-lg transition-all border border-transparent hover:border-gray-200">
              <Settings size={20} />
            </button>
            <button className="flex items-center gap-2 px-4 py-2 bg-blue-600 text-white rounded-lg text-sm font-bold shadow-md shadow-blue-100 hover:bg-blue-700 transition-all">
              预览发布
              <ArrowUpRight size={16} />
            </button>
          </div>
        </div>

        <div className="flex-1 overflow-hidden">
          {activeArticle && (
            <CozmioEditor
              key={activeArticle.id}
              initialValue={activeArticle.content}
              title={activeArticle.title}
              onSave={handleSave}
            />
          )}
        </div>
      </div>
    </div>
  );
}
