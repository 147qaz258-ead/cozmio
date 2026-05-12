"use client";

import React, { useState, useEffect } from "react";
import Link from "next/link";
import Image from "next/image";
import { CozPageShell } from "@/components/cozmio/Shell";
import { CozSection } from "@/components/cozmio/Primitives";

interface Volume {
  id: string;
  volNumber: string;
  title: string;
  description: string;
  status: string;
  createdAt: string;
  slug?: string;
}

// FALLBACK MOCK DATA
const MOCK_VOLUMES: Volume[] = [
  {
    id: "volume-1",
    volNumber: "1",
    title: "Cozmio 核心指南：从本地节点到 Agent 网络",
    description: "本卷深入探讨了 Cozmio 的底层架构，包括 Desktop Node 如何处理本地执行、长期记忆的构建逻辑。",
    status: "published",
    createdAt: new Date().toISOString(),
  },
  {
    id: "volume-2",
    volNumber: "2",
    title: "Agent 语义边界与执行环境安全",
    description: "探讨在 Agent 自动化时代，如何定义事实与推断的边界，确保数据主权与隐私保护。",
    status: "published",
    createdAt: new Date().toISOString(),
  }
];

export default function BlogPage() {
  const [volumes, setVolumes] = useState<Volume[]>([]);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    async function fetchVolumes() {
      try {
        const response = await fetch("http://localhost:3001/api/admin/cms/volumes", {
          signal: AbortSignal.timeout(2000) // Don't hang forever
        });
        const data = await response.json();
        if (data.ok && data.data && data.data.length > 0) {
          setVolumes(data.data);
        } else {
          setVolumes(MOCK_VOLUMES);
        }
      } catch (err) {
        console.error("Failed to fetch volumes, using mock fallback:", err);
        setVolumes(MOCK_VOLUMES);
      } finally {
        setLoading(false);
      }
    }
    fetchVolumes();
  }, []);

  return (
    <CozPageShell>
      {/* Header section inspired by Anthropic */}
      <CozSection className="pt-20 pb-16 border-bottom border-[#e9ecef]">
        <div className="flex flex-col md:flex-row items-center gap-12">
          <div className="flex-1 order-2 md:order-1">
            <h1 className="text-sm font-bold tracking-widest text-[#1a1612] uppercase mb-4">Engineering at Cozmio</h1>
            <h2 className="text-5xl md:text-7xl font-black tracking-tighter leading-[0.95] text-[#1a1612]">
              Inside the team building reliable AI systems
            </h2>
          </div>
          <div className="w-full md:w-[400px] order-1 md:order-2 flex justify-center">
            <Image 
              src="/blog_abstract_hero_1778506763385.png" 
              alt="Abstract Geometry" 
              width={400} 
              height={300} 
              className="object-contain"
            />
          </div>
        </div>
      </CozSection>

      {/* Main List */}
      <CozSection className="mt-16 max-w-5xl">
        <h3 className="text-xs font-bold tracking-widest text-[#6c757d] uppercase mb-10 border-bottom border-[#f1f3f5] pb-4">精选期刊</h3>
        
        {loading ? (
          <div className="space-y-12">
            {[1, 2].map(i => (
              <div key={i} className="h-32 bg-gray-100 animate-pulse rounded-2xl" />
            ))}
          </div>
        ) : (
          <div className="space-y-24">
            {volumes.map((vol) => (
              <article key={vol.id} className="group">
                <Link href={`/blog/${vol.volNumber}`} className="block">
                  <div className="flex flex-col md:flex-row gap-10">
                    <div className="w-20 hidden md:block">
                      <span className="text-5xl font-black text-[#e9ecef] group-hover:text-[#1a1612] transition-colors">
                        {vol.volNumber.padStart(2, '0')}
                      </span>
                    </div>
                    <div className="flex-1">
                      <div className="flex items-center gap-4 mb-4">
                        <span className="text-xs font-bold text-[#6c757d]">
                          {new Date(vol.createdAt).toLocaleDateString('zh-CN')}
                        </span>
                        <span className="h-1 w-1 bg-[#adb5bd] rounded-full" />
                        <span className="text-xs font-bold text-[#6c757d]">Cozmio Labs</span>
                      </div>
                      <h2 className="text-4xl md:text-5xl font-black tracking-tight text-[#1a1612] leading-tight group-hover:underline decoration-4 underline-offset-8 transition-all">
                        {vol.title}
                      </h2>
                      <p className="mt-6 text-xl leading-relaxed text-[#495057] max-w-3xl">
                        {vol.description}
                      </p>
                    </div>
                  </div>
                </Link>
              </article>
            ))}
          </div>
        )}

        <div className="mt-32 pb-20 border-top border-[#f1f3f5] pt-10 text-center">
          <p className="text-[#adb5bd] text-sm">关注我们的工程进展，探索 Agentic 时代的无限可能。</p>
        </div>
      </CozSection>
    </CozPageShell>
  );
}
