"use client";

import { useEffect, useState, useCallback } from "react";
import Link from "next/link";
import type { Heading } from "@/lib/blog";

interface ArticleTOCProps {
  headings: Heading[];
  date: string;
  readingTime: string;
  tags: string[];
}

export function ArticleTOC({ headings, date, readingTime, tags }: ArticleTOCProps) {
  const [activeId, setActiveId] = useState<string>("");

  const handleClick = useCallback((e: React.MouseEvent<HTMLAnchorElement>, id: string) => {
    e.preventDefault();
    const el = document.getElementById(id);
    if (el) {
      el.scrollIntoView({ behavior: "smooth" });
      setActiveId(id);
    }
  }, []);

  useEffect(() => {
    if (headings.length === 0) return;

    const headingElements = headings
      .map((h) => document.getElementById(h.id))
      .filter((el): el is HTMLElement => el !== null);

    if (headingElements.length === 0) return;

    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting) {
            setActiveId(entry.target.id);
          }
        }
      },
      { rootMargin: "-80px 0px -60% 0px", threshold: 0.1 }
    );

    for (const el of headingElements) {
      observer.observe(el);
    }

    return () => observer.disconnect();
  }, [headings]);

  return (
    <aside className="article-sidebar">
      <Link href="/blog/" className="article-sidebar-back">
        ← 返回文章列表
      </Link>

      <nav className="toc" aria-label="文章目录">
        {headings.map((h) => (
          <a
            key={h.id}
            href={`#${h.id}`}
            className={`toc-item${h.level === 3 ? " indent" : ""}${activeId === h.id ? " active" : ""}`}
            onClick={(e) => handleClick(e, h.id)}
          >
            {h.text}
          </a>
        ))}
      </nav>

      <div className="article-sidebar-meta">
        <div className="label">信息</div>
        <div className="value">
          {readingTime}{date ? ` · ${date}` : ""}
        </div>
        {tags.length > 0 && (
          <div className="article-sidebar-tags">
            {tags.map((tag) => (
              <span key={tag}>{tag}</span>
            ))}
          </div>
        )}
      </div>
    </aside>
  );
}
