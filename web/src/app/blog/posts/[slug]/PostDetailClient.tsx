"use client";

import React, { useState, useEffect } from "react";
import Link from "next/link";
import { CozPageShell } from "@/components/cozmio/Shell";
import { CozSection } from "@/components/cozmio/Primitives";
import { ArrowLeft, Calendar, Tag, User, Clock } from "lucide-react";
import ReactMarkdown from "react-markdown";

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

export default function PostDetailClient({ slug }: { slug: string }) {
  const [post, setPost] = useState<Post | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [scrollProgress, setScrollProgress] = useState(0);

  useEffect(() => {
    async function fetchPost() {
      try {
        const res = await fetch(`${API_BASE}/cms/posts/${slug}`, {
          signal: AbortSignal.timeout(5000),
        });
        const data = await res.json();
        if (data.ok && data.data) {
          setPost(data.data);
        } else {
          setError(data.error?.message || "文章未找到");
        }
      } catch (err: any) {
        console.error("Failed to fetch post:", err);
        setError("无法连接后端 API");
      } finally {
        setLoading(false);
      }
    }
    if (slug) fetchPost();
  }, [slug]);

  useEffect(() => {
    const handleScroll = () => {
      const totalScroll = document.documentElement.scrollHeight - window.innerHeight;
      if (totalScroll > 0) {
        setScrollProgress((window.scrollY / totalScroll) * 100);
      }
    };
    window.addEventListener("scroll", handleScroll);
    return () => window.removeEventListener("scroll", handleScroll);
  }, []);

  if (loading) {
    return (
      <CozPageShell>
        <CozSection className="pt-20 pb-32">
          <div className="max-w-3xl mx-auto space-y-6">
            <div className="h-6 w-24 bg-gray-100 animate-pulse rounded" />
            <div className="h-12 w-3/4 bg-gray-100 animate-pulse rounded" />
            <div className="h-6 w-48 bg-gray-100 animate-pulse rounded" />
            <div className="h-[400px] w-full bg-gray-50 animate-pulse rounded-3xl" />
            <div className="space-y-4 pt-8">
              <div className="h-4 w-full bg-gray-100 animate-pulse rounded" />
              <div className="h-4 w-5/6 bg-gray-100 animate-pulse rounded" />
              <div className="h-4 w-4/5 bg-gray-100 animate-pulse rounded" />
            </div>
          </div>
        </CozSection>
      </CozPageShell>
    );
  }

  if (error || !post) {
    return (
      <CozPageShell>
        <CozSection className="pt-20 pb-32 text-center">
          <div className="max-w-md mx-auto bg-red-50 border border-red-100 rounded-3xl p-8 shadow-sm">
            <p className="text-red-500 text-lg font-bold mb-4">{error || "加载失败"}</p>
            <Link href="/blog" className="inline-flex items-center gap-2 text-sm font-bold text-gray-700 hover:text-black transition">
              <ArrowLeft size={16} /> 返回文章列表
            </Link>
          </div>
        </CozSection>
      </CozPageShell>
    );
  }

  const tagList = Array.isArray(post.tags) 
    ? post.tags 
    : typeof post.tags === "string" 
      ? JSON.parse(post.tags) 
      : [];

  return (
    <CozPageShell>
      {/* Reading Progress Indicator */}
      <div 
        className="fixed top-0 left-0 h-1 bg-gradient-to-r from-blue-500 via-indigo-500 to-purple-600 z-50 transition-all duration-100" 
        style={{ width: `${scrollProgress}%` }}
      />

      <article className="pt-20 pb-32">
        <CozSection className="max-w-4xl mx-auto">
          {/* Back Navigation */}
          <Link
            href="/blog"
            className="inline-flex items-center gap-2 text-sm font-bold text-gray-500 hover:text-black transition-colors mb-12"
          >
            <ArrowLeft className="h-4 w-4" />
            返回博客首页
          </Link>

          {/* Article Header */}
          <div className="space-y-6 mb-12">
            <span className="inline-block px-3 py-1 bg-blue-50 text-blue-600 rounded-full text-xs font-bold uppercase tracking-wider">
              {post.category}
            </span>
            <h1 className="text-4xl md:text-6xl font-black tracking-tight leading-tight text-gray-900">
              {post.title}
            </h1>
            
            {/* Meta info */}
            <div className="flex flex-wrap items-center gap-6 pt-2 text-sm text-gray-500 border-b border-gray-100 pb-8">
              <div className="flex items-center gap-2">
                <User size={16} />
                <span>Cozmio Team</span>
              </div>
              <div className="flex items-center gap-2">
                <Calendar size={16} />
                <span>{post.publishedAt ? new Date(post.publishedAt).toLocaleDateString("zh-CN") : "未发布"}</span>
              </div>
              <div className="flex items-center gap-2">
                <Clock size={16} />
                <span>约 {Math.ceil(post.content.length / 500)} 分钟阅读</span>
              </div>
            </div>
          </div>

          {/* Cover Image */}
          {post.coverImage && (
            <div className="relative w-full h-[400px] md:h-[500px] mb-16 rounded-[32px] overflow-hidden shadow-xl border border-gray-100">
              <img
                src={post.coverImage}
                alt={post.title}
                className="w-full h-full object-cover"
              />
            </div>
          )}

          {/* Post Markdown Content */}
          <div className="prose prose-lg prose-slate max-w-none 
            prose-headings:text-black prose-headings:font-black prose-headings:tracking-tight 
            prose-p:text-gray-800 prose-p:leading-[1.8] 
            prose-blockquote:border-l-4 prose-blockquote:border-blue-600 prose-blockquote:bg-gray-50/50 prose-blockquote:p-6 prose-blockquote:rounded-r-xl prose-blockquote:italic
            prose-strong:text-black prose-code:text-blue-600 prose-code:font-mono">
            <ReactMarkdown>{post.content}</ReactMarkdown>
          </div>

          {/* Tags */}
          {tagList.length > 0 && (
            <div className="mt-16 pt-8 border-t border-gray-100 flex flex-wrap gap-2">
              {tagList.map((tag: string) => (
                <div key={tag} className="flex items-center gap-1.5 px-3.5 py-1.5 bg-gray-50 text-gray-600 rounded-xl text-xs font-semibold hover:bg-gray-100 transition cursor-pointer">
                  <Tag size={12} />
                  <span>{tag}</span>
                </div>
              ))}
            </div>
          )}
        </CozSection>
      </article>
    </CozPageShell>
  );
}
