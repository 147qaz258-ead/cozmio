import fs from "fs";
import path from "path";
import matter from "gray-matter";
import { remark } from "remark";
import remarkGfm from "remark-gfm";
import remarkHtml from "remark-html";

/* ──────────────────────────────────────────────────────────────
   Types
   ────────────────────────────────────────────────────────────── */

export interface BlogPostMeta {
  slug: string;
  title: string;
  summary: string;
  date: string;
  readingTime: string;
  category: string;
  tags: string[];
  volume: string;
  chapter: number | string;
  status: string;
  excerpt: string;
}

export interface BlogPost extends BlogPostMeta {
  html: string;
  headings: { id: string; text: string; level: number }[];
}

/* ──────────────────────────────────────────────────────────────
   Volume metadata
   ────────────────────────────────────────────────────────────── */

const VOLUME_META: Record<string, { label: string; category: string }> = {
  vol1: { label: "卷一 · Agent 设计", category: "Agent Design" },
  vol2: { label: "卷二 · 架构", category: "Architecture" },
  vol3: { label: "卷三 · 实践", category: "Practice" },
  vol4: { label: "卷四 · 平台", category: "Platform" },
  vol5: { label: "卷五 · 参考", category: "Reference" },
};

/* ──────────────────────────────────────────────────────────────
   Content directory
   ────────────────────────────────────────────────────────────── */

const BOOK_DIR = path.join(process.cwd(), "content", "book");

function getMarkdownFiles(): { filepath: string; volume: string; slug: string }[] {
  const results: { filepath: string; volume: string; slug: string }[] = [];
  const volumes = fs.readdirSync(BOOK_DIR).filter(d => fs.statSync(path.join(BOOK_DIR, d)).isDirectory());
  for (const vol of volumes) {
    const volDir = path.join(BOOK_DIR, vol);
    const files = fs.readdirSync(volDir).filter(f => f.endsWith(".md"));
    for (const file of files) {
      results.push({
        filepath: path.join(volDir, file),
        volume: vol,
        slug: file.replace(/\.md$/, ""),
      });
    }
  }
  return results;
}

/* ──────────────────────────────────────────────────────────────
   Reading time (Chinese: ~400 chars/min)
   ────────────────────────────────────────────────────────────── */

function estimateReadingTime(content: string): string {
  const chars = content.replace(/\s+/g, "").length;
  const minutes = Math.max(1, Math.round(chars / 400));
  return `${minutes} min`;
}

/* ──────────────────────────────────────────────────────────────
   Extract headings from markdown for TOC
   ────────────────────────────────────────────────────────────── */

function extractHeadings(content: string): { id: string; text: string; level: number }[] {
  const headings: { id: string; text: string; level: number }[] = [];
  const lines = content.split("\n");
  for (const line of lines) {
    const match = line.match(/^(#{2,3})\s+(.+)$/);
    if (match) {
      const level = match[1].length;
      const text = match[2].replace(/\*\*/g, "").trim();
      const id = text
        .toLowerCase()
        .replace(/[^\u4e00-\u9fa5a-z0-9\s-]/g, "")
        .replace(/\s+/g, "-")
        .replace(/-+/g, "-")
        .replace(/^-|-$/g, "");
      headings.push({ id, text, level });
    }
  }
  return headings;
}

/* ──────────────────────────────────────────────────────────────
   Extract first paragraph as excerpt
   ────────────────────────────────────────────────────────────── */

function extractExcerpt(content: string): string {
  const lines = content.split("\n");
  for (const line of lines) {
    const trimmed = line.trim();
    if (
      trimmed &&
      !trimmed.startsWith("#") &&
      !trimmed.startsWith(">") &&
      !trimmed.startsWith("```") &&
      !trimmed.startsWith("---") &&
      !trimmed.startsWith("-") &&
      !trimmed.startsWith("|")
    ) {
      return trimmed.length > 200 ? trimmed.slice(0, 200) + "…" : trimmed;
    }
  }
  return "";
}

/* ──────────────────────────────────────────────────────────────
   Sort key: chapters first (by number), then appendices
   ────────────────────────────────────────────────────────────── */

function sortKey(slug: string): number {
  const chMatch = slug.match(/^ch-(\d+)$/);
  if (chMatch) return parseInt(chMatch[1], 10);
  const appMatch = slug.match(/^appendix-([a-g])$/);
  if (appMatch) return 100 + (appMatch[1].charCodeAt(0) - 96);
  return 999;
}

/* ──────────────────────────────────────────────────────────────
   Public API
   ────────────────────────────────────────────────────────────── */

export function getAllPosts(): BlogPostMeta[] {
  const files = getMarkdownFiles();
  const posts: BlogPostMeta[] = [];

  for (const { filepath, volume, slug } of files) {
    const raw = fs.readFileSync(filepath, "utf-8");
    const { data, content } = matter(raw);
    const volMeta = VOLUME_META[volume] || { label: volume, category: "Other" };

    posts.push({
      slug,
      title: data.title || slug,
      summary: extractExcerpt(content),
      date: data.date || "2026-04-04",
      readingTime: estimateReadingTime(content),
      category: data.category || volMeta.category,
      tags: data.tags || [],
      volume,
      chapter: data.chapter || data.appendix || slug,
      status: data.status || "published",
      excerpt: extractExcerpt(content),
    });
  }

  return posts.sort((a, b) => sortKey(a.slug) - sortKey(b.slug));
}

export function getPostSlugs(): string[] {
  return getMarkdownFiles().map(f => f.slug);
}

export async function getPostBySlug(slug: string): Promise<BlogPost | null> {
  const files = getMarkdownFiles();
  const match = files.find(f => f.slug === slug);
  if (!match) return null;

  const raw = fs.readFileSync(match.filepath, "utf-8");
  const { data, content } = matter(raw);
  const volMeta = VOLUME_META[match.volume] || { label: match.volume, category: "Other" };

  // Add heading IDs to markdown before processing
  let processedContent = content;
  const headings = extractHeadings(content);

  // Process markdown to HTML
  const result = await remark()
    .use(remarkGfm)
    .use(remarkHtml, { sanitize: false })
    .process(processedContent);

  let html = result.toString();

  // Add IDs to h2/h3 tags for TOC anchor links
  for (const heading of headings) {
    const escapedText = heading.text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    const regex = new RegExp(`(<h${heading.level}>)(${escapedText})(</h${heading.level}>)`, "i");
    html = html.replace(regex, `<h${heading.level} id="${heading.id}">$2</h${heading.level}>`);
  }

  return {
    slug: match.slug,
    title: data.title || match.slug,
    summary: extractExcerpt(content),
    date: data.date || "2026-04-04",
    readingTime: estimateReadingTime(content),
    category: data.category || volMeta.category,
    tags: data.tags || [],
    volume: match.volume,
    chapter: data.chapter || data.appendix || match.slug,
    status: data.status || "published",
    excerpt: extractExcerpt(content),
    html,
    headings,
  };
}

/** Get all categories with counts */
export function getCategories(): { name: string; count: number }[] {
  const posts = getAllPosts();
  const map = new Map<string, number>();
  for (const p of posts) {
    map.set(p.category, (map.get(p.category) || 0) + 1);
  }
  return Array.from(map.entries())
    .map(([name, count]) => ({ name, count }))
    .sort((a, b) => b.count - a.count);
}
