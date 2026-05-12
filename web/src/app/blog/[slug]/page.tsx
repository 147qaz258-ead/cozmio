import Link from "next/link";
import { CozPageShell } from "@/components/cozmio/Shell";
import { CozSection } from "@/components/cozmio/Primitives";
import { ArrowLeft } from "lucide-react";

// Mock data fetcher
async function getPost(slug: string) {
  return {
    title: "Cozmio 核心指南：从本地节点到 Agent 网络",
    subtitle: "深度剖析分布式 Agent 架构与本地执行安全协议",
    date: "Published May 10, 2026",
    author: "Written by Engineering at Cozmio",
    content: `
      <p>在 agentic coding 的前沿，如何构建一个既强大又安全的执行环境是性能的关键。本卷记录了我们如何将 Claude 的能力进一步推向前端设计以及长程自主软件工程领域。</p>
      
      <h2>1. 重新定义本地节点</h2>
      <p>Cozmio Desktop Node 不仅仅是一个应用程序，它是一个信任锚点。它在用户的物理设备上建立了一个受保护的执行沙箱，能够访问受限的本地工具，同时保持与云端 Agent 网络的隔离。</p>
      
      <h2>2. 长期记忆的沉淀逻辑</h2>
      <p>传统的 Agent 往往在对话结束后失去上下文。Cozmio 通过本地向量数据库沉淀用户的决策脉络、项目结构和编码偏好。这意味着 Agent 不是在真空中工作，而是在一个持续进化的知识背景中工作。</p>
      
      <blockquote>
        “语义边界不仅仅是代码的隔离，它是事实与意图的解耦。我们的目标是让 Agent 合成事实，而不是传递未经证实的意图。”
      </blockquote>
      
      <h2>3. 执行环境的安全协议</h2>
      <p>通过端到端加密和本地优先策略，我们确保所有敏感数据（如源码、API Key、本地文档）永远不会离开用户的节点。Agent 发送的只是指令，而执行结果则在本地经过验证后返回。</p>
    `
  };
}

export async function generateStaticParams() {
  // In a real app, this would be fetched from a CMS or file system
  return [
    { slug: "semantic-boundaries" },
    { slug: "cozmio-core-guide" },
    { slug: "cloud-executor-model" }
  ];
}

export default async function BlogPostPage({ params }: { params: Promise<{ slug: string }> }) {
  const { slug } = await params;
  const post = await getPost(slug);

  return (
    <CozPageShell>
      <article className="pt-20">
        {/* Post Header */}
        <CozSection className="max-w-4xl">
          <Link href="/blog" className="flex items-center gap-2 text-sm font-bold text-[#6c757d] hover:text-[#1a1612] transition-colors mb-12">
            <ArrowLeft className="h-4 w-4" />
            返回列表
          </Link>
          
          <h1 className="text-5xl md:text-7xl font-black tracking-tighter leading-[1.1] text-[#1a1612]">
            {post.title}
          </h1>
          <p className="mt-8 text-2xl text-[#495057] leading-relaxed">
            {post.subtitle}
          </p>
          
          <div className="mt-12 flex flex-col md:flex-row md:items-center justify-between border-y border-[#f1f3f5] py-8 gap-4">
            <div className="text-sm font-bold text-[#6c757d]">{post.date}</div>
            <div className="text-sm italic text-[#6c757d]">{post.author}</div>
          </div>
        </CozSection>

        {/* Content Body */}
        <CozSection className="max-w-3xl mt-16 pb-32">
          <div 
            className="prose prose-lg prose-slate max-w-none 
              prose-headings:text-[#1a1612] prose-headings:font-black prose-headings:tracking-tight
              prose-p:text-[#1b1b1b] prose-p:leading-[1.8] prose-p:text-xl
              prose-blockquote:border-l-4 prose-blockquote:border-[#1a1612] prose-blockquote:italic
              prose-strong:text-[#1a1612]
            "
            dangerouslySetInnerHTML={{ __html: post.content }}
          />
        </CozSection>
      </article>
    </CozPageShell>
  );
}
