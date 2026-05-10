"use client";

import Link from "next/link";
import { ArrowRight, BookOpen, Clock, Sparkles, Monitor, FolderCheck } from "lucide-react";
import { cozmioAssets } from "@/lib/cozmio-assets";
import { CozBadge, CozButton, CozCard, CozSection } from "./Primitives";
import { CozPageShell } from "./Shell";
import { StageHero } from "./StageHero";
import type { BlogPostMeta } from "@/lib/blog";

export function BlogPage({ posts }: { posts: BlogPostMeta[] }) {
  return (
    <CozPageShell>
      <StageHero
        eyebrow={<CozBadge>BLOG</CozBadge>}
        title={<>记录 Agent 网络<br />怎样从真实工作里长出来。</>}
        body="Cozmio 的产品思考、Agent 网络设计、桌面节点实践与真实交付记录。不只是文档，而是我们共同构建未来的足迹。"
        visualSrc={cozmioAssets.agentsCore}
        visualAlt="Cozmio Blog Core"
        visualClassName="object-[70%_center]"
        overlay={
          <div className="grid grid-cols-3 gap-6 max-w-2xl">
            <CozCard className="p-6 text-center">
              <strong className="text-2xl font-black block">{posts.length}</strong>
              <span className="text-xs text-[#746d64] font-bold mt-1">篇文章</span>
            </CozCard>
            <CozCard className="p-6 text-center">
              <div className="flex justify-center mb-1"><Monitor className="w-5 h-5 text-[#f17623]" /></div>
              <span className="text-xs text-[#746d64] font-bold">Desktop 实践</span>
            </CozCard>
            <CozCard className="p-6 text-center">
              <div className="flex justify-center mb-1"><Sparkles className="w-5 h-5 text-[#d9961d]" /></div>
              <span className="text-xs text-[#746d64] font-bold">Agent 设计</span>
            </CozCard>
          </div>
        }
      />

      {/* Writing Index */}
      <CozSection className="py-24">
        <div className="flex justify-between items-end mb-12">
          <div>
            <h2 className="text-4xl font-bold tracking-tight text-[#111]">文章索引</h2>
            <p className="mt-4 text-xl text-[#625b54]">按时间顺序排列的深度思考与实践记录。</p>
          </div>
        </div>

        <div className="grid md:grid-cols-2 gap-8">
          {posts.map((post) => (
            <CozCard key={post.slug} className="p-8 flex flex-col min-h-[320px]">
              <div className="flex justify-between items-start mb-6">
                <CozBadge className="bg-[#f0ece6] text-[#6d665f]">{post.category}</CozBadge>
                <div className="flex items-center gap-4 text-xs font-bold text-[#8b8379]">
                  <span className="flex items-center gap-1"><Clock className="w-3.5 h-3.5" /> {post.readingTime}</span>
                  <span>{post.date}</span>
                </div>
              </div>
              
              <h3 className="text-2xl font-bold mb-4 leading-tight hover:text-[#111] transition-colors">
                <Link href={`/blog/${post.slug}`}>{post.title}</Link>
              </h3>
              
              <p className="text-[#625b54] leading-relaxed mb-8 flex-1">
                {post.excerpt || post.summary}
              </p>
              
              <div className="flex flex-wrap gap-2 mb-6">
                {post.tags.map(tag => (
                  <span key={tag} className="text-xs font-bold text-[#776f66] bg-white/50 px-3 py-1 rounded-full border border-[#1a161214]">
                    #{tag}
                  </span>
                ))}
              </div>

              <div className="mt-auto pt-6 border-t border-[#1a161214]">
                <Link href={`/blog/${post.slug}`} className="inline-flex items-center gap-2 text-sm font-bold text-[#111] hover:translate-x-1 transition-transform">
                  阅读摘要 <ArrowRight className="w-4 h-4" />
                </Link>
              </div>
            </CozCard>
          ))}
        </div>
      </CozSection>

      {/* Blog Bottom CTA */}
      <CozSection className="py-24">
        <div className="coz-soft-band p-10 flex flex-col md:flex-row items-center justify-between gap-8">
          <div className="max-w-2xl">
            <h2 className="text-3xl font-bold leading-tight">
              博客要接回 Cozmio，<br />而不是变成另一个旧项目的残影。
            </h2>
            <p className="mt-4 text-[#625b54]">
              如果您有任何想法或建议，欢迎提交任务与我们交流。
            </p>
            <CozButton href="/request" className="mt-8">提交任务 <ArrowRight className="ml-2 w-5 h-5" /></CozButton>
          </div>
          <div className="hidden md:grid grid-cols-2 gap-4">
             <div className="coz-card p-6 flex flex-col items-center justify-center gap-3">
                <BookOpen className="w-8 h-8 text-[#347be8]" />
                <span className="text-xs font-bold">阅读列表</span>
             </div>
             <div className="coz-card p-6 flex flex-col items-center justify-center gap-3">
                <FolderCheck className="w-8 h-8 text-[#20a944]" />
                <span className="text-xs font-bold">实践记录</span>
             </div>
          </div>
        </div>
      </CozSection>
    </CozPageShell>
  );
}
