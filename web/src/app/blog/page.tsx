"use client";

import React, { useState, useEffect } from "react";
import Link from "next/link";
import { CozPageShell } from "@/components/cozmio/Shell";
import { CozSection } from "@/components/cozmio/Primitives";
import { ArrowRight, BookOpen, Calendar, Tag, ChevronRight } from "lucide-react";

const API_BASE = process.env.NEXT_PUBLIC_API_BASE_URL || "http://localhost:3001/api";

interface Post {
  id: string;
  slug: string;
  title: string;
  summary: string;
  content: string;
  coverImage: string;
  category: string;
  tags: string[] | string;
  publishedAt: string;
}

interface Volume {
  id: string;
  volNumber: string;
  title: string;
  description: string;
  status: string;
}

export default function BlogPage() {
  const [posts, setPosts] = useState<Post[]>([]);
  const [volumes, setVolumes] = useState<Volume[]>([]);
  const [activeCategory, setActiveCategory] = useState("all");
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    async function fetchData() {
      try {
        const [postsRes, volsRes] = await Promise.all([
          fetch(`${API_BASE}/cms/posts`, { signal: AbortSignal.timeout(5000) }),
          fetch(`${API_BASE}/cms/volumes`, { signal: AbortSignal.timeout(5000) })
        ]);

        const [postsData, volsData] = await Promise.all([
          postsRes.json(),
          volsRes.json()
        ]);

        if (postsData.ok && Array.isArray(postsData.data)) {
          setPosts(postsData.data);
        }
        if (volsData.ok && Array.isArray(volsData.data)) {
          setVolumes(volsData.data);
        }
      } catch (err: any) {
        console.error("Failed to fetch blog data:", err);
        setError("无法连接或获取后端内容");
      } finally {
        setLoading(false);
      }
    }
    fetchData();
  }, []);

  const categories = ["all", ...Array.from(new Set(posts.map(p => p.category)))];

  const filteredPosts = activeCategory === "all" 
    ? posts 
    : posts.filter(p => p.category === activeCategory);

  const featuredPost = filteredPosts[0];
  const regularPosts = filteredPosts.slice(1);

  return (
    <CozPageShell>
      {/* Hero Header Section */}
      <CozSection className="pt-24 pb-16 border-bottom border-gray-100 relative overflow-hidden">
        {/* Decorative Blurred Gradient background */}
        <div className="absolute top-1/4 right-0 w-96 h-96 bg-blue-400 rounded-full blur-3xl opacity-10 pointer-events-none" />
        <div className="absolute bottom-0 left-1/4 w-80 h-80 bg-purple-400 rounded-full blur-3xl opacity-10 pointer-events-none" />
        
        <div className="max-w-4xl relative z-10 space-y-4">
          <span className="text-xs font-bold tracking-[0.25em] text-blue-600 uppercase">
            Cozmio Developer Hub
          </span>
          <h1 className="text-5xl md:text-8xl font-black tracking-tighter leading-[0.9] text-gray-900">
            思维、技术与<br />Agent 生态思考
          </h1>
          <p className="text-xl md:text-2xl text-gray-600 leading-relaxed max-w-2xl pt-2">
            这里沉淀了我们在 Agent 架构设计、安全隔离、长期记忆以及节点软硬件结合方向的深入探索与工程实践。
          </p>
        </div>
      </CozSection>

      {/* Category Tabs */}
      {posts.length > 0 && (
        <CozSection className="py-8 border-bottom border-gray-100">
          <div className="flex flex-wrap items-center gap-2">
            {categories.map((cat) => (
              <button
                key={cat}
                onClick={() => setActiveCategory(cat)}
                className={`px-5 py-2.5 rounded-full text-sm font-semibold capitalize tracking-wide transition-all duration-300 ${
                  activeCategory === cat
                    ? "bg-black text-white shadow-lg"
                    : "bg-gray-50 text-gray-500 hover:bg-gray-100 hover:text-black"
                }`}
              >
                {cat === "all" ? "全部文章" : cat}
              </button>
            ))}
          </div>
        </CozSection>
      )}

      {/* Posts Section */}
      <CozSection className="py-20">
        {loading ? (
          <div className="space-y-12">
            <div className="h-[450px] bg-gray-50 animate-pulse rounded-[32px]" />
            <div className="grid grid-cols-1 md:grid-cols-2 gap-8">
              <div className="h-96 bg-gray-50 animate-pulse rounded-[24px]" />
              <div className="h-96 bg-gray-50 animate-pulse rounded-[24px]" />
            </div>
          </div>
        ) : error ? (
          <div className="text-center py-20 bg-red-50/50 border border-red-100 rounded-3xl max-w-md mx-auto">
            <p className="text-red-500 text-lg font-bold">{error}</p>
            <p className="text-gray-400 text-sm mt-2">请确认后端 API 服务器已成功启动。</p>
          </div>
        ) : posts.length === 0 ? (
          <div className="text-center py-20 bg-gray-50/50 border border-gray-100 rounded-[32px] max-w-lg mx-auto">
            <p className="text-gray-600 text-lg font-semibold">暂无发布的常规文章</p>
            <p className="text-gray-400 text-sm mt-1">您可以通过管理后台创建并发布首篇文章。</p>
          </div>
        ) : (
          <div className="space-y-20">
            {/* Featured Post Card */}
            {featuredPost && (
              <Link 
                href={`/blog/posts/${featuredPost.slug}`}
                className="group block relative bg-white border border-gray-100 rounded-[32px] overflow-hidden hover:shadow-2xl hover:border-gray-200 transition-all duration-500 shadow-sm"
              >
                <div className="flex flex-col lg:flex-row min-h-[450px]">
                  {featuredPost.coverImage && (
                    <div className="lg:w-1/2 relative h-64 lg:h-auto overflow-hidden">
                      <img 
                        src={featuredPost.coverImage} 
                        alt={featuredPost.title}
                        className="w-full h-full object-cover group-hover:scale-105 transition-transform duration-700"
                      />
                    </div>
                  )}
                  <div className={`p-8 lg:p-12 flex flex-col justify-between flex-1 ${!featuredPost.coverImage ? "w-full" : ""}`}>
                    <div className="space-y-4">
                      <span className="inline-block px-3 py-1 bg-blue-50 text-blue-600 rounded-full text-xs font-bold uppercase tracking-wider">
                        {featuredPost.category}
                      </span>
                      <h2 className="text-3xl md:text-5xl font-black tracking-tight text-gray-900 group-hover:text-blue-600 transition-colors leading-tight">
                        {featuredPost.title}
                      </h2>
                      <p className="text-gray-500 leading-relaxed text-lg line-clamp-3">
                        {featuredPost.summary}
                      </p>
                    </div>
                    
                    <div className="mt-8 flex items-center justify-between pt-6 border-t border-gray-50">
                      <div className="flex items-center gap-2 text-sm text-gray-400">
                        <Calendar size={14} />
                        <span>{new Date(featuredPost.publishedAt).toLocaleDateString("zh-CN")}</span>
                      </div>
                      <span className="inline-flex items-center gap-2 text-sm font-bold text-black group-hover:gap-4 transition-all">
                        开始阅读
                        <ArrowRight size={16} className="text-blue-600" />
                      </span>
                    </div>
                  </div>
                </div>
              </Link>
            )}

            {/* Grid of Regular Posts */}
            {regularPosts.length > 0 && (
              <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-8">
                {regularPosts.map((post) => (
                  <Link
                    key={post.id}
                    href={`/blog/posts/${post.slug}`}
                    className="group bg-white border border-gray-100 rounded-3xl p-6 hover:shadow-xl hover:border-gray-200 transition-all duration-300 flex flex-col justify-between h-full shadow-sm"
                  >
                    <div className="space-y-4">
                      {post.coverImage && (
                        <div className="w-full h-48 rounded-2xl overflow-hidden mb-4">
                          <img 
                            src={post.coverImage} 
                            alt={post.title} 
                            className="w-full h-full object-cover group-hover:scale-105 transition-transform duration-500"
                          />
                        </div>
                      )}
                      <span className="inline-block px-2.5 py-0.5 bg-gray-50 text-gray-600 rounded-md text-xs font-bold">
                        {post.category}
                      </span>
                      <h3 className="text-xl font-bold text-gray-900 group-hover:text-blue-600 transition-colors leading-snug">
                        {post.title}
                      </h3>
                      <p className="text-sm text-gray-500 leading-relaxed line-clamp-2">
                        {post.summary}
                      </p>
                    </div>

                    <div className="mt-6 pt-4 border-t border-gray-50 flex items-center justify-between text-gray-400">
                      <span className="text-xs">{new Date(post.publishedAt).toLocaleDateString("zh-CN")}</span>
                      <ChevronRight size={16} className="group-hover:translate-x-1 transition-transform text-blue-600" />
                    </div>
                  </Link>
                ))}
              </div>
            )}
          </div>
        )}
      </CozSection>

      {/* Featured Volumes / Legacy Showcase Collection */}
      {volumes.length > 0 && (
        <CozSection className="py-24 bg-gray-50 rounded-[48px] mb-20 border border-gray-100">
          <div className="max-w-6xl mx-auto px-4 md:px-8">
            <div className="flex flex-col md:flex-row md:items-end justify-between mb-16 gap-6">
              <div>
                <span className="text-xs font-black tracking-widest text-blue-600 uppercase">
                  Curated Collections
                </span>
                <h2 className="text-4xl md:text-6xl font-black tracking-tighter text-gray-900 mt-2">
                  Cozmio 精选合刊
                </h2>
              </div>
              <p className="text-gray-500 max-w-md leading-relaxed text-sm">
                涵盖了从 Cozmio 核心架构到 Agent 语义边界、长期记忆以及真实交付等全面章节的合订期刊。
              </p>
            </div>

            <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-8">
              {volumes.map((vol) => (
                <Link
                  key={vol.id}
                  href={`/blog/${vol.volNumber}`}
                  className="block group bg-white border border-gray-100 rounded-3xl p-8 hover:shadow-xl hover:border-gray-200 transition-all duration-300"
                >
                  <div className="flex items-center gap-4 mb-6">
                    <div className="h-10 w-10 bg-gray-50 rounded-xl flex items-center justify-center text-gray-700 group-hover:bg-black group-hover:text-white transition-colors">
                      <BookOpen size={18} />
                    </div>
                    <span className="text-xs font-bold text-gray-400">VOL. {vol.volNumber.padStart(2, "0")}</span>
                  </div>
                  <h3 className="text-xl font-bold text-gray-900 group-hover:text-blue-600 transition-colors mb-2 leading-snug">
                    {vol.title}
                  </h3>
                  <p className="text-sm text-gray-500 leading-relaxed line-clamp-2">
                    {vol.description}
                  </p>
                </Link>
              ))}
            </div>
          </div>
        </CozSection>
      )}
    </CozPageShell>
  );
}
