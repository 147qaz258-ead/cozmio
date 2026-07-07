"use client";

import { useEffect, useState } from "react";
import Link from "next/link";
import { ArrowRight, BookOpen, Calendar, ChevronRight } from "lucide-react";
import { CozPageShell } from "@/components/cozmio/Shell";
import { CozSection } from "@/components/cozmio/Primitives";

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

const STATIC_VOLUME_INDEX: Volume[] = [
  {
    id: "fallback-vol1",
    volNumber: "1",
    title: "第 1 章 · 为什么是 OpenClaw?",
    description: "3 个章节",
    status: "published",
  },
  {
    id: "fallback-vol2",
    volNumber: "2",
    title: "第 4 章 · 通道深度配置",
    description: "5 个章节",
    status: "published",
  },
  {
    id: "fallback-vol3",
    volNumber: "3",
    title: "第 9 章 · 多 Agent 路由架构",
    description: "6 个章节",
    status: "published",
  },
  {
    id: "fallback-vol4",
    volNumber: "4",
    title: "第 15 章 · 源码级架构解读",
    description: "4 个章节",
    status: "published",
  },
  {
    id: "fallback-vol5",
    volNumber: "5",
    title: "附录 A：openclaw.json 配置完整参考",
    description: "7 个章节",
    status: "published",
  },
];

function dateText(value: string) {
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return "";
  return date.toLocaleDateString("zh-CN");
}

export default function BlogPage() {
  const [posts, setPosts] = useState<Post[]>([]);
  const [volumes, setVolumes] = useState<Volume[]>([]);
  const [activeCategory, setActiveCategory] = useState("all");
  const [loading, setLoading] = useState(true);
  const [notice, setNotice] = useState<string | null>(null);

  useEffect(() => {
    async function fetchData() {
      let nextPosts: Post[] = [];
      let nextVolumes: Volume[] = STATIC_VOLUME_INDEX;
      const notices: string[] = [];

      const [postsResult, volumesResult] = await Promise.allSettled([
        fetch(`${API_BASE}/cms/posts`, { signal: AbortSignal.timeout(5000) }).then((res) => res.json()),
        fetch(`${API_BASE}/cms/volumes`, { signal: AbortSignal.timeout(5000) }).then((res) => res.json()),
      ]);

      if (postsResult.status === "fulfilled" && postsResult.value?.ok && Array.isArray(postsResult.value.data)) {
        nextPosts = postsResult.value.data;
      } else {
        notices.push("常规文章接口暂不可用");
      }

      if (volumesResult.status === "fulfilled" && volumesResult.value?.ok && Array.isArray(volumesResult.value.data)) {
        nextVolumes = volumesResult.value.data.length > 0 ? volumesResult.value.data : STATIC_VOLUME_INDEX;
      } else {
        notices.push("合刊使用静态备用索引");
      }

      setPosts(nextPosts);
      setVolumes(nextVolumes);
      setNotice(notices.length > 0 ? `${notices.join("，")}。` : null);
      setLoading(false);
    }
    fetchData();
  }, []);

  const categories = ["all", ...Array.from(new Set(posts.map((post) => post.category).filter(Boolean)))];
  const filteredPosts = activeCategory === "all" ? posts : posts.filter((post) => post.category === activeCategory);
  const featuredPost = filteredPosts[0];
  const regularPosts = filteredPosts.slice(1);

  return (
    <CozPageShell>
      <CozSection className="paper-section-tight pt-28">
        <div className="paper-label">Cozmio Blog</div>
        <h1 className="paper-hero-title max-w-4xl">思维、技术与 Agent 生态思考。</h1>
        <p className="mt-7 text-[17px] leading-8">
          这里保留 Cozmio 的研究文章、工程实践、合刊内容和 Agent 系统设计记录。它不是营销页附属物，而是产品可信度的一部分。
        </p>
      </CozSection>

      {posts.length > 0 && (
        <CozSection className="pb-8">
          <div className="flex flex-wrap items-center gap-2 border-y border-[var(--coz-border)] py-4">
            {categories.map((cat) => (
              <button
                key={cat}
                onClick={() => setActiveCategory(cat)}
                className={`border px-3 py-2 text-sm font-medium transition ${
                  activeCategory === cat
                    ? "border-[var(--coz-fg)] bg-[var(--coz-fg)] text-[var(--coz-bg)]"
                    : "border-[var(--coz-border)] text-[var(--coz-muted)] hover:border-[var(--coz-border-strong)] hover:text-[var(--coz-fg)]"
                }`}
              >
                {cat === "all" ? "全部文章" : cat}
              </button>
            ))}
          </div>
        </CozSection>
      )}

      <CozSection className="paper-section-tight pt-8">
        {loading ? (
          <div className="grid gap-4">
            <div className="h-72 animate-pulse border border-[var(--coz-border)] bg-[var(--coz-surface)]" />
            <div className="grid gap-4 md:grid-cols-3">
              <div className="h-48 animate-pulse border border-[var(--coz-border)] bg-[var(--coz-surface)]" />
              <div className="h-48 animate-pulse border border-[var(--coz-border)] bg-[var(--coz-surface)]" />
              <div className="h-48 animate-pulse border border-[var(--coz-border)] bg-[var(--coz-surface)]" />
            </div>
          </div>
        ) : posts.length === 0 ? (
          <div className="border-y border-[var(--coz-border)] py-6">
            {notice && <p className="mb-3 text-sm text-[var(--coz-muted)]">{notice}</p>}
            <p className="text-xl text-[var(--coz-fg)]">常规文章暂未显示</p>
            <p className="mt-2 max-w-2xl text-sm leading-7">下面仍保留 Cozmio 静态备用合刊索引，便于继续进入已有章节归档。</p>
          </div>
        ) : (
          <div className="space-y-14">
            {featuredPost && (
              <Link href={`/blog/posts/${featuredPost.slug}`} className="paper-card group grid overflow-hidden md:grid-cols-[0.82fr_1.18fr]">
                {featuredPost.coverImage ? (
                  <div className="min-h-72 border-b border-[var(--coz-border)] md:border-b-0 md:border-r">
                    <img src={featuredPost.coverImage} alt={featuredPost.title} className="h-full w-full object-cover transition duration-500 group-hover:scale-[1.02]" />
                  </div>
                ) : (
                  <div className="grid min-h-72 place-items-center border-b border-[var(--coz-border)] bg-[var(--coz-surface)] md:border-b-0 md:border-r">
                    <BookOpen className="h-12 w-12 text-[var(--coz-faint)]" />
                  </div>
                )}
                <div className="flex flex-col justify-between p-7 md:p-9">
                  <div>
                    <span className="paper-tag">{featuredPost.category || "article"}</span>
                    <h2 className="mt-8 text-4xl leading-tight text-[var(--coz-fg)] md:text-5xl">{featuredPost.title}</h2>
                    <p className="mt-5 text-base leading-8">{featuredPost.summary}</p>
                  </div>
                  <div className="mt-8 flex items-center justify-between border-t border-[var(--coz-border)] pt-5">
                    <span className="inline-flex items-center gap-2 text-sm text-[var(--coz-faint)]">
                      <Calendar className="h-4 w-4" />
                      {dateText(featuredPost.publishedAt)}
                    </span>
                    <span className="inline-flex items-center gap-2 text-sm font-semibold text-[var(--coz-blue)]">
                      开始阅读 <ArrowRight className="h-4 w-4" />
                    </span>
                  </div>
                </div>
              </Link>
            )}

            {regularPosts.length > 0 && (
              <div className="grid gap-4 md:grid-cols-2 lg:grid-cols-3">
                {regularPosts.map((post) => (
                  <Link key={post.id} href={`/blog/posts/${post.slug}`} className="paper-card group flex h-full flex-col overflow-hidden">
                    {post.coverImage && <img src={post.coverImage} alt={post.title} className="aspect-[16/9] w-full border-b border-[var(--coz-border)] object-cover transition duration-500 group-hover:scale-[1.02]" />}
                    <div className="flex flex-1 flex-col p-6">
                      <span className="paper-tag">{post.category || "article"}</span>
                      <h3 className="mt-7 text-2xl leading-tight text-[var(--coz-fg)]">{post.title}</h3>
                      <p className="mt-4 line-clamp-3 text-sm leading-7">{post.summary}</p>
                      <div className="mt-auto flex items-center justify-between border-t border-[var(--coz-border)] pt-5 text-sm">
                        <span className="text-[var(--coz-faint)]">{dateText(post.publishedAt)}</span>
                        <ChevronRight className="h-4 w-4 text-[var(--coz-blue)]" />
                      </div>
                    </div>
                  </Link>
                ))}
              </div>
            )}
          </div>
        )}
      </CozSection>

      {volumes.length > 0 && (
        <CozSection className="paper-section-tight">
          <div className="mb-10 flex flex-col justify-between gap-5 md:flex-row md:items-end">
            <div>
              <div className="paper-label">Curated Collections</div>
              <h2 className="paper-section-title">Cozmio 精选合刊</h2>
            </div>
            <p className="max-w-md text-sm leading-7 text-[var(--coz-muted)]">
              从核心架构到 Agent 语义边界、长期记忆和真实交付的章节归档。
            </p>
          </div>
          <div className="grid gap-4 md:grid-cols-2 lg:grid-cols-3">
            {volumes.map((volume) => (
              <Link key={volume.id} href={`/blog/${volume.volNumber}`} className="paper-card block p-6">
                <div className="flex items-center gap-3">
                  <BookOpen className="h-5 w-5 text-[var(--coz-blue)]" />
                  <span className="paper-label">VOL. {volume.volNumber.padStart(2, "0")}</span>
                </div>
                <h3 className="mt-8 text-2xl text-[var(--coz-fg)]">{volume.title}</h3>
                <p className="mt-4 line-clamp-3 text-sm leading-7">{volume.description}</p>
              </Link>
            ))}
          </div>
        </CozSection>
      )}
    </CozPageShell>
  );
}
