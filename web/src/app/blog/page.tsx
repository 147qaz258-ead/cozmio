"use client";

import React, { useState, useEffect } from "react";
import Link from "next/link";
import Image from "next/image";
import { CozPageShell } from "@/components/cozmio/Shell";
import { CozSection } from "@/components/cozmio/Primitives";
import { ArrowRight } from "lucide-react";

const API_BASE = process.env.NEXT_PUBLIC_API_BASE_URL || "http://localhost:3001/api";

interface Volume {
  id: string;
  volNumber: string;
  title: string;
  description: string;
  status: string;
  createdAt: string;
}

export default function BlogPage() {
  const [volumes, setVolumes] = useState<Volume[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    async function fetchVolumes() {
      try {
        const res = await fetch(`${API_BASE}/cms/volumes`, {
          signal: AbortSignal.timeout(5000),
        });
        if (!res.ok) {
          let errData;
          try { errData = await res.json(); } catch(e) {}
          throw new Error(`状态码 ${res.status} - ${errData?.message || '未知错误'}`);
        }
        const data = await res.json();
        if (data.ok && Array.isArray(data.data)) {
          setVolumes(data.data);
        } else {
          setError("API 返回了无法解析的异常数据格式");
        }
      } catch (err: any) {
        console.error("Failed to fetch volumes from API:", err);
        setError(`无法连接或获取后端内容: ${err.message}`);
      } finally {
        setLoading(false);
      }
    }
    fetchVolumes();
  }, []);

  return (
    <CozPageShell>
      {/* Magazine Cover Hero */}
      <CozSection className="pt-20 pb-24 border-bottom border-[#e9ecef]">
        <div className="flex flex-col lg:flex-row items-center gap-16">
          <div className="flex-1 order-2 lg:order-1">
            <div className="inline-flex items-center gap-2 px-3 py-1 bg-[#1a1612] text-white rounded-full text-[10px] font-bold uppercase tracking-widest mb-8">
              Current Issue
            </div>
            <h1 className="text-sm font-bold tracking-[0.2em] text-[#6c757d] uppercase mb-4">
              Volume 01-05 Collection
            </h1>
            <h2 className="text-6xl md:text-8xl font-black tracking-tighter leading-[0.9] text-[#1a1612] mb-8">
              Agent 协作网络与<br />执行安全
            </h2>
            <p className="text-2xl text-[#495057] leading-relaxed max-w-2xl mb-12">
              本期合刊涵盖了从 Cozmio 核心架构到 Agent
              语义边界、跨链协议、长期记忆以及真实交付的全部章节。
            </p>

            <Link
              href="/blog/1"
              className="inline-flex items-center gap-4 px-8 py-5 bg-[#1a1612] text-white rounded-2xl text-lg font-bold hover:gap-6 transition-all shadow-xl shadow-gray-200"
            >
              立即阅读整本期刊
              <ArrowRight size={20} />
            </Link>
          </div>

          <div className="w-full lg:w-[400px] order-1 lg:order-2">
            <div className="relative group">
              <div className="absolute inset-0 bg-blue-600 rounded-[40px] blur-3xl opacity-10 group-hover:opacity-20 transition-all" />
              <Image
                src="/blog_abstract_hero_1778506763385.png"
                alt="Issue 01 Cover Art"
                width={500}
                height={600}
                className="relative rounded-[40px] border border-white shadow-2xl transition-transform group-hover:-rotate-2"
              />
            </div>
          </div>
        </div>
      </CozSection>

      {/* Issue Contents — from database */}
      <CozSection className="py-24">
        <h3 className="text-xs font-bold tracking-widest text-[#6c757d] uppercase mb-16 border-bottom border-[#f1f3f5] pb-4">
          本期目录
        </h3>

        {loading ? (
          <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-8">
            {[1, 2, 3].map((i) => (
              <div key={i} className="h-40 bg-gray-100 animate-pulse rounded-2xl" />
            ))}
          </div>
        ) : error ? (
          <div className="text-center py-20">
            <p className="text-red-500 text-lg font-medium">{error}</p>
            <p className="text-gray-400 text-sm mt-2">
              请运行: cd cozmio-api &amp;&amp; npx tsx src/index.ts
            </p>
          </div>
        ) : volumes.length === 0 ? (
          <div className="text-center py-20">
            <p className="text-gray-400 text-lg">数据库中暂无已发布的期刊卷次</p>
          </div>
        ) : (
          <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-12">
            {volumes.map((vol) => (
              <Link
                key={vol.id}
                href={`/blog/${vol.volNumber}`}
                className="block group space-y-4"
              >
                <div className="h-10 w-10 bg-gray-50 rounded-xl flex items-center justify-center text-[#1a1612] group-hover:bg-[#1a1612] group-hover:text-white transition-colors">
                  <span className="text-xs font-black">
                    {vol.volNumber.padStart(2, "0")}
                  </span>
                </div>
                <h4 className="text-xl font-bold text-[#1a1612] group-hover:text-blue-600 transition-colors">
                  {vol.title}
                </h4>
                <p className="text-sm text-[#6c757d] leading-relaxed line-clamp-2">
                  {vol.description}
                </p>
              </Link>
            ))}
          </div>
        )}
      </CozSection>
    </CozPageShell>
  );
}
