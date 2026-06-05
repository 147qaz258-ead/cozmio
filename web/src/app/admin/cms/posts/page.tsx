"use client";

import React, { useState, useEffect } from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { Plus, FileText, ChevronRight, Clock, Eye, Trash2, ArrowLeft } from "lucide-react";

const API_BASE = process.env.NEXT_PUBLIC_API_BASE_URL || "http://localhost:3001/api";

interface Post {
  id: string;
  slug: string;
  title: string;
  summary: string;
  status: "draft" | "published";
  category: string;
  updatedAt: string;
}

export default function AdminPostsPage() {
  const [posts, setPosts] = useState<Post[]>([]);
  const [loading, setLoading] = useState(true);
  const router = useRouter();

  const fetchPosts = async () => {
    try {
      const response = await fetch(`${API_BASE}/admin/cms/posts`, {
        credentials: "include",
      });
      const data = await response.json();
      if (data.ok && data.data) {
        setPosts(data.data);
      }
    } catch (err) {
      console.error("Failed to fetch admin posts:", err);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    fetchPosts();
  }, []);

  const handleCreatePost = async () => {
    try {
      const uniqueSlug = `post-${Date.now()}`;
      const response = await fetch(`${API_BASE}/admin/cms/posts`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        credentials: "include",
        body: JSON.stringify({
          title: "未命名博文",
          slug: uniqueSlug,
          content: "# 未命名博文\n开始撰写您的精彩文章...",
          summary: "文章摘要介绍...",
          category: "general",
          status: "draft"
        }),
      });
      const data = await response.json();
      if (data.ok && data.data?.id) {
        router.push(`/admin/cms/posts/${data.data.id}`);
      }
    } catch (err) {
      console.error("Failed to create post:", err);
    }
  };

  const handleDeletePost = async (id: string, e: React.MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
    if (!confirm("确定要删除这篇博文吗？")) return;
    try {
      const response = await fetch(`${API_BASE}/admin/cms/posts/${id}`, {
        method: "DELETE",
        credentials: "include",
      });
      const data = await response.json();
      if (data.ok) {
        setPosts(posts.filter(p => p.id !== id));
      }
    } catch (err) {
      console.error("Delete failed:", err);
    }
  };

  return (
    <div className="max-w-6xl mx-auto">
      <div className="flex items-center justify-between mb-6">
        <div className="flex items-center gap-4">
          <Link href="/admin" className="p-2 hover:bg-white rounded-lg border transition">
            <ArrowLeft size={16} />
          </Link>
          <div>
            <h1 className="text-2xl font-bold text-gray-900">内容管理</h1>
            <p className="text-gray-500 mt-1 text-sm">发布和管理独立博客文章与精选期刊合订本</p>
          </div>
        </div>
        <button 
          onClick={handleCreatePost}
          className="flex items-center gap-2 px-4 py-2 bg-[#1a1612] text-white rounded-lg text-sm font-medium hover:opacity-90 transition"
        >
          <Plus size={16} />
          新建文章
        </button>
      </div>

      {/* CMS Navigation Tabs */}
      <div className="flex border-b border-gray-200 mb-8 gap-6">
        <Link
          href="/admin/cms/posts"
          className="pb-3 text-sm font-semibold transition-all relative text-gray-900 border-b-2 border-[#1a1612]"
        >
          独立博客文章
        </Link>
        <Link
          href="/admin/cms"
          className="pb-3 text-sm font-semibold transition-all relative text-gray-400 hover:text-gray-600"
        >
          期刊合订精选
        </Link>
      </div>

      {loading ? (
        <div className="space-y-4">
          {[1, 2, 3].map((i) => (
            <div key={i} className="h-20 bg-gray-50 animate-pulse rounded-xl border" />
          ))}
        </div>
      ) : posts.length === 0 ? (
        <div className="text-center py-20 bg-white border rounded-2xl">
          <FileText size={48} className="mx-auto text-gray-300 mb-4" />
          <p className="text-gray-500 text-lg">还没有写过任何博客文章</p>
          <button 
            onClick={handleCreatePost}
            className="mt-4 px-4 py-2 bg-blue-600 text-white rounded-lg text-sm font-bold hover:bg-blue-700 transition"
          >
            立即写第一篇
          </button>
        </div>
      ) : (
        <div className="bg-white border rounded-2xl overflow-hidden shadow-sm">
          <div className="divide-y">
            {posts.map((post) => (
              <div
                key={post.id}
                className="flex items-center justify-between p-6 hover:bg-gray-50/50 transition-colors"
              >
                <div className="flex-1 min-w-0 pr-6">
                  <div className="flex items-center gap-3 mb-1.5">
                    <span className="text-[10px] uppercase tracking-wider font-bold bg-gray-100 text-gray-600 px-2 py-0.5 rounded">
                      {post.category}
                    </span>
                    <span
                      className={`text-[10px] uppercase tracking-wider font-bold px-2 py-0.5 rounded ${
                        post.status === "published"
                          ? "bg-green-50 text-green-600"
                          : "bg-orange-50 text-orange-600"
                      }`}
                    >
                      {post.status === "published" ? "已发布" : "草稿"}
                    </span>
                  </div>
                  <Link href={`/admin/cms/posts/${post.id}`}>
                    <h3 className="text-lg font-bold text-gray-900 hover:text-blue-600 transition-colors truncate">
                      {post.title}
                    </h3>
                  </Link>
                  <p className="text-xs text-gray-400 mt-1 flex items-center gap-1.5">
                    <Clock size={12} />
                    <span>更新于 {new Date(post.updatedAt).toLocaleString("zh-CN")}</span>
                    <span>•</span>
                    <span className="font-mono">slug: {post.slug}</span>
                  </p>
                </div>

                <div className="flex items-center gap-2">
                  {post.status === "published" && (
                    <Link
                      href={`/blog/posts/${post.slug}`}
                      target="_blank"
                      className="p-2 text-gray-400 hover:text-gray-600 hover:bg-gray-100 rounded-lg transition"
                      title="预览线上页面"
                    >
                      <Eye size={18} />
                    </Link>
                  )}
                  <Link
                    href={`/admin/cms/posts/${post.id}`}
                    className="px-4 py-2 bg-gray-50 hover:bg-gray-100 border text-gray-700 text-sm font-semibold rounded-lg transition"
                  >
                    编辑
                  </Link>
                  <button
                    onClick={(e) => handleDeletePost(post.id, e)}
                    className="p-2 text-red-400 hover:text-red-600 hover:bg-red-50 rounded-lg transition"
                    title="删除博文"
                  >
                    <Trash2 size={18} />
                  </button>
                </div>
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
