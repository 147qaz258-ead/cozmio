"use client";

import React, { useState, useEffect } from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { ChevronLeft, Settings, Save, Eye, Check, Loader2 } from "lucide-react";
import CozmioEditor from "@/components/admin/CozmioEditor";

const API_BASE = process.env.NEXT_PUBLIC_API_BASE_URL || "http://localhost:3001/api";

interface PostEditorClientProps {
  postId: string;
}

export default function PostEditorClient({ postId }: PostEditorClientProps) {
  const [title, setTitle] = useState("未命名博文");
  const [slug, setSlug] = useState("");
  const [summary, setSummary] = useState("");
  const [content, setContent] = useState("");
  const [coverImage, setCoverImage] = useState("");
  const [category, setCategory] = useState("general");
  const [tagsInput, setTagsInput] = useState("");
  const [status, setStatus] = useState<"draft" | "published">("draft");
  
  const [loading, setLoading] = useState(true);
  const [isSavingMeta, setIsSavingMeta] = useState(false);
  const [sidebarOpen, setSidebarOpen] = useState(true);
  const [saveStatus, setSaveStatus] = useState<"idle" | "saved" | "error">("idle");
  const router = useRouter();

  useEffect(() => {
    async function fetchPost() {
      if (postId === "placeholder") return;
      try {
        const response = await fetch(`${API_BASE}/admin/cms/posts/${postId}`, {
          credentials: "include",
        });
        const data = await response.json();
        if (data.ok && data.data) {
          const p = data.data;
          setTitle(p.title);
          setSlug(p.slug);
          setSummary(p.summary || "");
          setContent(p.content);
          setCoverImage(p.coverImage || "");
          setCategory(p.category || "general");
          setStatus(p.status || "draft");
          
          const parsedTags = Array.isArray(p.tags) 
            ? p.tags 
            : typeof p.tags === "string" 
              ? JSON.parse(p.tags) 
              : [];
          setTagsInput(parsedTags.join(", "));
        }
      } catch (err) {
        console.error("Failed to load post:", err);
      } finally {
        setLoading(false);
      }
    }
    fetchPost();
  }, [postId]);

  const handleSaveContent = async (newContent: string) => {
    setContent(newContent);
    await savePostData({ content: newContent });
  };

  const handleSaveMeta = async (e: React.FormEvent) => {
    e.preventDefault();
    setIsSavingMeta(true);
    const tags = tagsInput
      .split(",")
      .map(t => t.trim())
      .filter(t => t.length > 0);

    const success = await savePostData({
      title,
      slug,
      summary,
      coverImage,
      category,
      tags,
      status,
    });
    setIsSavingMeta(false);
    if (success) {
      setSaveStatus("saved");
      setTimeout(() => setSaveStatus("idle"), 2000);
    } else {
      setSaveStatus("error");
    }
  };

  const savePostData = async (fieldsToUpdate: any) => {
    try {
      const response = await fetch(`${API_BASE}/admin/cms/posts/${postId}`, {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        credentials: "include",
        body: JSON.stringify(fieldsToUpdate),
      });
      const data = await response.json();
      return data.ok;
    } catch (err) {
      console.error("Failed to save post data:", err);
      return false;
    }
  };

  if (loading) {
    return (
      <div className="flex items-center justify-center h-[60vh]">
        <Loader2 className="animate-spin text-gray-400" size={32} />
      </div>
    );
  }

  return (
    <div className="flex h-[calc(100vh-140px)] -m-8 relative overflow-hidden">
      {/* Sidebar for Metadata settings */}
      {sidebarOpen && (
        <div className="w-80 border-r bg-white flex flex-col shrink-0 z-10 shadow-sm">
          <div className="p-4 border-b flex items-center justify-between">
            <h3 className="text-sm font-bold text-gray-900 flex items-center gap-2">
              <Settings size={16} />
              博文设置
            </h3>
            {saveStatus === "saved" && (
              <span className="text-xs text-green-600 font-bold flex items-center gap-1">
                <Check size={12} /> 已保存
              </span>
            )}
          </div>
          
          <form onSubmit={handleSaveMeta} className="flex-1 overflow-y-auto p-4 space-y-4 text-xs font-semibold">
            <div className="space-y-1.5">
              <label className="text-gray-500 uppercase tracking-wider">文章标题</label>
              <input
                type="text"
                value={title}
                onChange={e => setTitle(e.target.value)}
                className="w-full px-3 py-2 border rounded-lg text-sm focus:outline-none focus:border-blue-500"
                required
              />
            </div>

            <div className="space-y-1.5">
              <label className="text-gray-500 uppercase tracking-wider">访问 Slug (URL路径)</label>
              <input
                type="text"
                value={slug}
                onChange={e => setSlug(e.target.value)}
                placeholder="e.g. why-openclaw"
                className="w-full px-3 py-2 border rounded-lg text-sm focus:outline-none focus:border-blue-500 font-mono"
                required
              />
            </div>

            <div className="space-y-1.5">
              <label className="text-gray-500 uppercase tracking-wider">文章类别</label>
              <select
                value={category}
                onChange={e => setCategory(e.target.value)}
                className="w-full px-3 py-2 border rounded-lg text-sm bg-white focus:outline-none focus:border-blue-500"
              >
                <option value="general">General (日常)</option>
                <option value="tech">Technology (技术)</option>
                <option value="hardware">Hardware (硬件)</option>
                <option value="guide">Guide (指南)</option>
              </select>
            </div>

            <div className="space-y-1.5">
              <label className="text-gray-500 uppercase tracking-wider">发布状态</label>
              <select
                value={status}
                onChange={e => setStatus(e.target.value as any)}
                className="w-full px-3 py-2 border rounded-lg text-sm bg-white focus:outline-none focus:border-blue-500"
              >
                <option value="draft">Draft (草稿)</option>
                <option value="published">Published (发布)</option>
              </select>
            </div>

            <div className="space-y-1.5">
              <label className="text-gray-500 uppercase tracking-wider">封面图链接</label>
              <input
                type="text"
                value={coverImage}
                onChange={e => setCoverImage(e.target.value)}
                placeholder="https://example.com/image.jpg"
                className="w-full px-3 py-2 border rounded-lg text-sm focus:outline-none focus:border-blue-500 font-mono"
              />
            </div>

            <div className="space-y-1.5">
              <label className="text-gray-500 uppercase tracking-wider">标签 (逗号分隔)</label>
              <input
                type="text"
                value={tagsInput}
                onChange={e => setTagsInput(e.target.value)}
                placeholder="Tauri, Rust, Web"
                className="w-full px-3 py-2 border rounded-lg text-sm focus:outline-none focus:border-blue-500"
              />
            </div>

            <div className="space-y-1.5">
              <label className="text-gray-500 uppercase tracking-wider">文章摘要</label>
              <textarea
                value={summary}
                onChange={e => setSummary(e.target.value)}
                rows={3}
                placeholder="简短的一两句话摘要..."
                className="w-full px-3 py-2 border rounded-lg text-sm focus:outline-none focus:border-blue-500 leading-normal"
              />
            </div>

            <button
              type="submit"
              disabled={isSavingMeta}
              className="w-full py-2 bg-blue-600 hover:bg-blue-700 text-white rounded-lg text-sm font-bold shadow-md shadow-blue-100 transition disabled:opacity-50 flex items-center justify-center gap-1.5"
            >
              {isSavingMeta ? "保存中..." : "保存设置"}
            </button>
          </form>
        </div>
      )}

      {/* Editor Canvas */}
      <div className="flex-1 flex flex-col bg-[#f8f9fa] p-6 overflow-hidden">
        <div className="mb-4 flex items-center justify-between">
          <div className="flex items-center gap-4">
            <Link href="/admin/cms/posts" className="p-2 hover:bg-white rounded-lg transition border hover:border-gray-200">
              <ChevronLeft size={20} className="text-gray-500" />
            </Link>
            <div>
              <h2 className="text-lg font-bold text-gray-900 leading-tight">
                {title || "编辑博文正文"}
              </h2>
              <div className="text-[10px] text-gray-400 font-mono uppercase tracking-widest mt-0.5">
                POST ID: {postId} • SLUG: {slug || "未设置"}
              </div>
            </div>
          </div>
          
          <button 
            onClick={() => setSidebarOpen(!sidebarOpen)}
            className={`px-4 py-2 border rounded-lg text-xs font-bold transition ${
              sidebarOpen ? "bg-gray-100 text-gray-700 hover:bg-gray-200" : "bg-white text-gray-600 hover:border-gray-300"
            }`}
          >
            {sidebarOpen ? "隐藏设置" : "展开设置"}
          </button>
        </div>

        <div className="flex-1 overflow-hidden">
          <CozmioEditor
            key={postId}
            initialValue={content}
            title={title}
            onSave={handleSaveContent}
          />
        </div>
      </div>
    </div>
  );
}
