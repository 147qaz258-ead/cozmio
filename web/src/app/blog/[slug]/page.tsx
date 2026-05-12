"use client";

import React, { useState, useEffect } from "react";
import Link from "next/link";
import { useParams } from "next/navigation";
import { CozPageShell } from "@/components/cozmio/Shell";
import { CozSection } from "@/components/cozmio/Primitives";
import { ArrowLeft, ChevronRight } from "lucide-react";
import ReactMarkdown from "react-markdown";

const API_BASE = process.env.NEXT_PUBLIC_API_BASE_URL || "http://localhost:3001/api";

interface Article {
  id: string;
  title: string;
  slug: string;
  content: string;
  order: string;
}

interface VolumeDetail {
  id: string;
  volNumber: string;
  title: string;
  description: string;
  articles: Article[];
}

export default function BlogVolumePage() {
  const params = useParams();
  const volNumber = params.slug as string;

  const [volume, setVolume] = useState<VolumeDetail | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [activeArticleIndex, setActiveArticleIndex] = useState(0);

  useEffect(() => {
    async function fetchVolume() {
      try {
        const res = await fetch(`${API_BASE}/cms/volumes/${volNumber}`, {
          signal: AbortSignal.timeout(5000),
        });
        const data = await res.json();
        if (data.ok && data.data) {
          setVolume(data.data);
        } else {
          setError(data.error?.message || "卷次未找到");
        }
      } catch (err: any) {
        console.error("Failed to fetch volume:", err);
        setError("无法连接后端 API");
      } finally {
        setLoading(false);
      }
    }
    if (volNumber) fetchVolume();
  }, [volNumber]);

  if (loading) {
    return (
      <CozPageShell>
        <CozSection className="pt-20 pb-32">
          <div className="max-w-4xl mx-auto space-y-6">
            <div className="h-8 w-48 bg-gray-100 animate-pulse rounded" />
            <div className="h-16 w-full bg-gray-100 animate-pulse rounded" />
            <div className="h-96 w-full bg-gray-50 animate-pulse rounded-2xl" />
          </div>
        </CozSection>
      </CozPageShell>
    );
  }

  if (error || !volume) {
    return (
      <CozPageShell>
        <CozSection className="pt-20 pb-32 text-center">
          <p className="text-red-500 text-xl font-bold mb-4">{error || "加载失败"}</p>
          <Link href="/blog" className="text-blue-600 underline">
            返回期刊首页
          </Link>
        </CozSection>
      </CozPageShell>
    );
  }

  const activeArticle = volume.articles[activeArticleIndex];

  return (
    <CozPageShell>
      <article className="pt-20">
        <CozSection className="max-w-5xl">
          {/* Navigation */}
          <Link
            href="/blog"
            className="inline-flex items-center gap-2 text-sm font-bold text-[#6c757d] hover:text-[#1a1612] transition-colors mb-12"
          >
            <ArrowLeft className="h-4 w-4" />
            返回期刊
          </Link>

          {/* Volume Header */}
          <div className="mb-12">
            <div className="text-xs font-bold text-[#6c757d] uppercase tracking-widest mb-2">
              Vol. {volume.volNumber.padStart(2, "0")}
            </div>
            <h1 className="text-5xl md:text-7xl font-black tracking-tighter leading-[1.1] text-[#1a1612]">
              {volume.title}
            </h1>
            {volume.description && (
              <p className="mt-6 text-xl text-[#495057] leading-relaxed max-w-3xl">
                {volume.description}
              </p>
            )}
          </div>

          {/* Chapter Navigation + Content */}
          <div className="flex flex-col lg:flex-row gap-12">
            {/* Sidebar: Chapter List */}
            {volume.articles.length > 1 && (
              <div className="lg:w-64 shrink-0">
                <h3 className="text-xs font-bold text-[#6c757d] uppercase tracking-widest mb-4">
                  章节目录
                </h3>
                <div className="space-y-1">
                  {volume.articles.map((art, idx) => (
                    <button
                      key={art.id}
                      onClick={() => setActiveArticleIndex(idx)}
                      className={`w-full flex items-center gap-3 px-3 py-2.5 rounded-lg text-sm text-left transition-all ${
                        idx === activeArticleIndex
                          ? "bg-[#1a1612] text-white font-bold"
                          : "text-[#495057] hover:bg-gray-50"
                      }`}
                    >
                      <span className="text-[10px] opacity-50">
                        {String(idx + 1).padStart(2, "0")}
                      </span>
                      <span className="truncate">{art.title}</span>
                    </button>
                  ))}
                </div>
              </div>
            )}

            {/* Main Content */}
            <div className="flex-1 min-w-0">
              {activeArticle && (
                <>
                  <div className="border-b border-[#f1f3f5] pb-6 mb-10">
                    <h2 className="text-3xl font-black text-[#1a1612]">
                      {activeArticle.title}
                    </h2>
                  </div>
                  <div className="prose prose-lg prose-slate max-w-none prose-headings:text-[#1a1612] prose-headings:font-black prose-headings:tracking-tight prose-p:text-[#1b1b1b] prose-p:leading-[1.8] prose-blockquote:border-l-4 prose-blockquote:border-[#1a1612] prose-blockquote:italic prose-strong:text-[#1a1612]">
                    <ReactMarkdown>{activeArticle.content}</ReactMarkdown>
                  </div>

                  {/* Next/Prev navigation */}
                  <div className="mt-16 pt-8 border-t border-[#f1f3f5] flex justify-between">
                    {activeArticleIndex > 0 ? (
                      <button
                        onClick={() => setActiveArticleIndex(activeArticleIndex - 1)}
                        className="text-sm font-bold text-[#6c757d] hover:text-[#1a1612] transition-colors"
                      >
                        ← 上一章
                      </button>
                    ) : (
                      <div />
                    )}
                    {activeArticleIndex < volume.articles.length - 1 ? (
                      <button
                        onClick={() => setActiveArticleIndex(activeArticleIndex + 1)}
                        className="inline-flex items-center gap-2 text-sm font-bold text-[#1a1612] hover:text-blue-600 transition-colors"
                      >
                        下一章
                        <ChevronRight size={16} />
                      </button>
                    ) : (
                      <Link
                        href="/blog"
                        className="text-sm font-bold text-blue-600 hover:underline"
                      >
                        返回期刊首页
                      </Link>
                    )}
                  </div>
                </>
              )}
            </div>
          </div>
        </CozSection>
      </article>
    </CozPageShell>
  );
}
